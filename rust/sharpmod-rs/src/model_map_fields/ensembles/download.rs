use super::{
    parameters::{Product, Variable},
    projection, render,
    sources::Field,
    statistics::{Accumulator, Values},
    Model,
    Model::*,
    Selection,
};
use crate::{
    grib::{
        ensemble_grid::{self, Decoded, Record},
        PyEccodesGuard,
    },
    model_field_cache::{Cache, WaitError},
    model_http_bindings::{cancelled, field_error},
};
use futures_util::stream::{self, StreamExt, TryStreamExt};
use numpy::{IntoPyArray, PyArray2};
use pyo3::prelude::*;
use sharpmod_weather::model_http::{Error, ModelClient};
use std::collections::HashMap;
use std::{
    hash::Hash,
    path::Path,
    sync::{Arc, LazyLock},
};
use time::OffsetDateTime;

type Size = (usize, usize);
type MeshCache = Cache<(Model, Size), Vec<u32>>;
pub(super) type FieldCache = Cache<
    (
        Selection,
        Field,
        Variable,
        Option<super::pearp::batch::Revision>,
    ),
    Vec<(Variable, Values)>,
>;
pub(super) type FileCache = Cache<
    (
        Selection,
        Field,
        Option<(Variable, sharpmod_weather::model_http::ObjectIdentity)>,
    ),
    Vec<u8>,
>;
static FILES: LazyLock<Arc<FileCache>> = LazyLock::new(|| Cache::new(28 << 20, Pearp.members()));
static CANADIAN_FILES: LazyLock<Arc<Cache<String, Vec<u8>>>> =
    LazyLock::new(|| Cache::new(48 << 20, 4));
static MESH: LazyLock<Arc<MeshCache>> = LazyLock::new(|| Cache::new(24 << 20, 3));
static FIELDS: LazyLock<Arc<FieldCache>> = LazyLock::new(|| Cache::new(96 << 20, 20));

pub(in crate::model_map_fields) fn clear_cache() {
    super::profiles::clear_cache();
    super::pearp::index::clear();
    MESH.clear();
    FIELDS.clear();
    FILES.clear();
    CANADIAN_FILES.clear();
}

pub(super) type Cancel<'a> = dyn Fn() -> Result<bool, String> + Sync + 'a;

pub(super) fn cached<K, V>(
    cache: &Arc<Cache<K, V>>,
    key: K,
    stop: &Cancel<'_>,
    load: impl FnOnce(&Cancel<'_>) -> Result<(V, usize), Error>,
) -> Result<Arc<V>, Error>
where
    K: Eq + Hash + Clone + Send + Sync,
    V: Send + Sync,
{
    let ticket = cache.reserve(Some(key));
    if ticket.leader {
        let shared_stop = || Ok(stop()? && !ticket.shared());
        match load(&shared_stop) {
            Ok((value, size)) => ticket.complete(Ok(value), size),
            Err(error) => {
                if error != Error::Cancelled {
                    ticket.complete(Err(format!("{error:?}")), 0);
                }
                return Err(error);
            }
        }
    }
    ticket.wait(stop).map_err(wait_error)
}

pub(super) fn wait_error(e: WaitError) -> Error {
    match e {
        WaitError::Failed(reason) => Error::Invalid(reason),
        WaitError::Abandoned | WaitError::Cancelled => Error::Cancelled,
    }
}

pub(super) async fn status(s: Selection) -> (&'static str, &'static str) {
    let Ok(url) = s.url(Field::Mean) else {
        return ("unknown", "Cannot resolve the ensemble source.");
    };
    match ModelClient::shared()
        .fetch(&url, 6., 16, Some((0, 15)), || Ok(false))
        .await
    {
        Ok(header)
            if (matches!(s.model, Mogreps | MogrepsUk)
                && header.starts_with(b"\x89HDF\r\n\x1a\n"))
                || (!matches!(s.model, Mogreps | MogrepsUk)
                    && header.starts_with(b"GRIB")
                    && header.get(7) == Some(&2)) =>
        {
            if s.model.mesh().is_some() {
                (
                    "available",
                    "First member found. Remaining members are checked on download.",
                )
            } else {
                ("available", "Forecast file found for this cycle and hour.")
            }
        }
        Err(Error::Unavailable(_)) => (
            "unavailable",
            "The requested ensemble forecast is not published.",
        ),
        _ => ("unknown", "The ensemble file could not be confirmed."),
    }
}

pub(super) struct Download<'a> {
    pub(super) selection: Selection,
    pub(super) library: &'a Path,
    pub(super) timeout: f64,
    pub(super) stop: &'a Cancel<'a>,
}

impl Download<'_> {
    pub(super) fn grib(&self, bytes: &[u8], record: Record) -> Result<Decoded, Error> {
        let _guard = PyEccodesGuard::try_acquire_cancellable(&|| (self.stop)().unwrap_or(true))
            .map_err(|e| e.map_or(Error::Cancelled, |err| Error::Invalid(err.to_string())))?;
        ensemble_grid::decode(self.library, bytes, self.selection, record)
            .map_err(|e| Error::Invalid(e.to_string()))
    }

    pub(super) async fn axes(&self) -> Result<[Vec<f32>; 2], Error> {
        let s = self.selection;
        let mut axes = [Vec::new(), Vec::new()];
        for (axis, (name, record)) in axes
            .iter_mut()
            .zip([("CLAT", Record::Latitude), ("CLON", Record::Longitude)])
        {
            let url = s.coordinate_url(name)?;
            let data = ModelClient::shared()
                .fetch(&url, self.timeout, 8 << 20, None, self.stop)
                .await?;
            let decoded = self.grib(&data, record)?;
            *axis = decoded.members.into_iter().next().unwrap().1;
        }
        Ok(axes)
    }

    async fn mesh(&self, size: Size) -> Result<(Vec<u32>, usize), Error> {
        let s = self.selection;
        let axes = self.axes().await?;
        let max_km = s.model.mesh_radius_km();
        let indices = crate::icon_mesh::ensemble_indices(
            &axes[0],
            &axes[1],
            size,
            s.model.domain().1,
            max_km,
        )
        .map_err(Error::Invalid)?;
        let size = indices.len() * size_of::<u32>();
        Ok((indices, size))
    }

    pub(super) async fn file(&self, field: Field, var: Variable) -> Result<Vec<u8>, Error> {
        let s = self.selection;
        let url = s.variable_url(field, var)?;
        if var.indexed(s) {
            return self.indexed(&url, var).await;
        }
        let limit = match s.model {
            // A REPS object may include 21 high-precision accumulated flux planes.
            Reps | Mogreps => 64,
            MogrepsUk | Naefs | Gefs => 24,
            _ => 12,
        } << 20;
        ModelClient::shared()
            .fetch(&url, self.timeout, limit, None, self.stop)
            .await
    }

    async fn field(
        &self,
        field: Field,
        var: Variable,
        file: Option<Arc<Vec<u8>>>,
    ) -> Result<(Vec<(Variable, Values)>, usize), Error> {
        let s = self.selection;
        let result = if s.model.met_office() {
            self.met_office(field, var).await?
        } else {
            let local_mean = field == Field::Mean && var.computed_gefs_mean(s);
            let mut stats = Accumulator::new(s.model, field, var);
            let files = if local_mean {
                stats.gefs_perturbations();
                (1..=30).map(Field::Member).collect()
            } else if s.model.mesh().is_some() && !matches!(field, Field::Member(_)) {
                s.model.member_range().map(Field::Member).collect()
            } else {
                vec![field]
            };
            // Decode in provider order for repeatable statistics. Buffer only four downloads.
            let mut pending = stream::iter(files)
                .map(|f| {
                    let file = file.clone();
                    async move {
                        match file {
                            Some(data) => Ok::<_, Error>((f, data)),
                            None => self.file(f, var).await.map(|data| (f, Arc::new(data))),
                        }
                    }
                })
                .buffered(4);
            while let Some((f, bytes)) = pending.try_next().await? {
                let decoded = self.grib(&bytes, Record::Data(var, f))?;
                for (id, values) in decoded.members {
                    stats.push(decoded.grid, id, &values)?;
                }
            }
            vec![(var, stats.finish()?)]
        };
        let size = result
            .iter()
            .map(|(_, v)| v.values.len() + v.spread.as_ref().map_or(0, Vec::len))
            .sum::<usize>()
            * size_of::<f32>();
        Ok((result, size))
    }
    fn data(
        &self,
        runtime: &tokio::runtime::Runtime,
        source: Field,
        var: Variable,
    ) -> Result<Arc<Vec<(Variable, Values)>>, Error> {
        let selection = self.selection;
        let m = selection.model;
        cached(&FIELDS, (selection, source, var, None), self.stop, |stop| {
            let load = |stop: &Cancel<'_>| {
                let bytes = runtime.block_on(Download { stop, ..*self }.file(source, var))?;
                let size = bytes.len();
                Ok((bytes, size))
            };
            // For Canadian members and thresholds a single GRIB holds many
            // planes. Its URL distinguishes the variable, run and interval.
            let file = if m == Reps {
                Some(cached(
                    &CANADIAN_FILES,
                    selection.variable_url(source, var)?,
                    stop,
                    load,
                )?)
            } else if m.published_stats() && !var.indexed(selection) {
                Some(cached(&FILES, (selection, source, None), stop, load)?)
            } else {
                None
            };
            runtime.block_on(Download { stop, ..*self }.field(source, var, file))
        })
    }
}

type FieldResponse<'py> = (Bound<'py, PyArray2<f32>>, String, String, Option<Py<PyAny>>);

#[pyfunction(signature=(model,key,run,hour,size,timeout,should_cancel=None))]
#[allow(clippy::too_many_arguments)]
fn ensemble_map_field<'py>(
    py: Python<'py>,
    model: &str,
    key: &str,
    run: OffsetDateTime,
    hour: u32,
    size: Size,
    timeout: f64,
    should_cancel: Option<Py<PyAny>>,
) -> PyResult<FieldResponse<'py>> {
    let selection =
        Selection::new(model, run, hour).ok_or_else(|| field_error(py, Error::Unavailable(404)))?;
    let m = selection.model;
    if size.0 == 0 || size.1 == 0 || size.0 > 4096 || size.1 > 2048 {
        return Err(field_error(
            py,
            Error::Invalid("Invalid ensemble frame dimensions".into()),
        ));
    }
    let (mut product, field) = Product::lookup(m, key).map_err(|e| field_error(py, e))?;
    // GEPS includes grid components but no speed diagnostic in its
    // bias-corrected file. Leave the provider's published mean intact.
    if m == Naefs && matches!(field, Field::Member(31..)) && product.key == "wind-10m" {
        product.inputs = &[Variable::U(0), Variable::V(0)];
    }
    if !product.available_at(m, run.hour(), hour) {
        return Err(field_error(py, Error::Unavailable(404)));
    }
    if m == Mogreps && hour > 132 && product.inputs == [Variable::Precipitation] {
        product.inputs = &[Variable::ThreeHourRain];
    }
    let (selection, field) = selection.constituent(field);
    let m = selection.model;
    let url = selection
        .variable_url(
            if field == Field::Mean && product.inputs[0].computed_gefs_mean(selection) {
                Field::Member(1)
            } else {
                field
            },
            product.inputs[0],
        )
        .map_err(|e| field_error(py, e))?;
    let library: String = if matches!(m, Mogreps | MogrepsUk) {
        String::new()
    } else {
        PyModule::import(py, "sharpmod.backends.rust_backend")?
            .call_method0("_eccodes_library_path")?
            .extract()?
    };
    let runtime = crate::weather::runtime()?;
    let stop = || cancelled(should_cancel.as_ref());
    let output = py
        .detach(|| {
            let indices = if m.mesh().is_some() {
                Some(cached(&MESH, (m, size), &stop, |stop| {
                    runtime.block_on(
                        Download {
                            selection,
                            library: Path::new(&library),
                            timeout,
                            stop,
                        }
                        .mesh(size),
                    )
                })?)
            } else {
                None
            };
            let source = if !m.published_stats() && field == Field::Spread {
                Field::Mean
            } else {
                field
            };
            let mut frames = HashMap::new();
            let download = Download {
                selection,
                library: Path::new(&library),
                timeout,
                stop: &stop,
            };
            if m == Pearp {
                let maps =
                    runtime.block_on(download.pearp_map(&FIELDS, &FILES, product, field, size))?;
                return render::draw(selection, product, maps);
            }
            let project = |var: Variable, data: &Values| {
                let values = if field == Field::Spread {
                    data.spread.as_ref().unwrap_or(&data.values)
                } else {
                    &data.values
                };
                let sampling = match &indices {
                    Some(idx) => projection::Sampling::Mesh(idx),
                    None if matches!(var,Variable::Native(q) if q.nearest()) => {
                        projection::Sampling::Nearest
                    }
                    None => projection::Sampling::Linear,
                };
                projection::reproject(data.grid, values, sampling, size, m.domain().1)
            };
            for var in product.components(m) {
                if frames.contains_key(&var) {
                    continue;
                }
                let data = download.data(runtime, source, var)?;
                for (component, d) in data.iter() {
                    let mut grid = project(*component, d)?;
                    product.combine_interval(
                        m,
                        hour,
                        *component,
                        &mut grid,
                        |previous, input| {
                            let prior = Download {
                                selection: Selection {
                                    hour: previous,
                                    ..selection
                                },
                                ..download
                            };
                            let planes = prior.data(runtime, source, input)?;
                            project(input, &planes[0].1)
                        },
                    )?;
                    frames.insert(*component, grid);
                }
            }
            render::draw(selection, product, frames)
        })
        .map_err(|e| field_error(py, e))?;
    let lines = output.contours(py, key, selection)?;
    Ok((
        output.values.into_pyarray(py),
        url,
        if model == "hgefs" && m != Hgefs {
            format!("HGEFS · {} constituent · {}", m.label(), m.provider())
        } else if m == Naefs && product.inputs[0].computed_gefs_mean(selection) {
            format!(
                "{} · NAEFS · bias-corrected GEFS {}",
                m.provider(),
                if field == Field::Mean {
                    "mean of members 01–30"
                } else {
                    "contributor"
                }
            )
        } else if m == Gefs
            && field == Field::Mean
            && product
                .components(m)
                .iter()
                .any(|v| v.computed_gefs_mean(selection))
        {
            format!("{} · GEFS mean of members 01–30", m.provider())
        } else {
            format!("{} · {}", m.provider(), m.label())
        },
        lines,
    ))
}

pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(ensemble_map_field, module)?)?;
    Ok(())
}
