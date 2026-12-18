use pyo3::{
    intern,
    prelude::*,
    types::{PyDict, PyFloat, PyList},
};

struct Plot<'py> {
    widget: Bound<'py, PyAny>,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    root_width: f64,
    root_height: f64,
}
impl<'py> Plot<'py> {
    fn new(
        widget: Bound<'py, PyAny>,
        root: &Bound<'py, PyAny>,
        api: &Bound<'py, PyModule>,
        dimensions: bool,
    ) -> PyResult<Self> {
        let py = widget.py();
        let (x, y) = api
            .call_method1(intern!(py, "_origin"), (&widget, root))?
            .extract()?;
        let width_name = intern!(py, "width");
        let height_name = intern!(py, "height");
        Ok(Self {
            width: if dimensions {
                widget.call_method0(width_name)?.extract()?
            } else {
                0.
            },
            height: if dimensions {
                widget.call_method0(height_name)?.extract()?
            } else {
                0.
            },
            root_width: root.call_method0(width_name)?.extract()?,
            root_height: root.call_method0(height_name)?.extract()?,
            widget,
            x,
            y,
        })
    }
    fn position(&self, x: f64, y: f64) -> (f64, f64) {
        (
            (self.x + x) / self.root_width,
            (self.y + y) / self.root_height,
        )
    }
    fn contains(&self, x: f64, y: f64) -> bool {
        (0. ..=self.width).contains(&x) && (0. ..=self.height).contains(&y)
    }
    fn clip(&self, x: f64, y: f64) -> Option<(f64, f64)> {
        if !self.contains(x, y) {
            return None;
        }
        let (nx, ny) = self.position(x, y);
        ((0. ..=1.).contains(&nx) && (0. ..=1.).contains(&ny)).then_some((nx, ny))
    }
}

fn field_dict<'py>(
    py: Python<'py>,
    key: &str,
    label: &str,
    value: f64,
    unit: &str,
    min: i32,
    max: i32,
) -> PyResult<Bound<'py, PyDict>> {
    let dict = PyDict::new(py);
    dict.set_item(intern!(py, "key"), key)?;
    dict.set_item(intern!(py, "label"), label)?;
    dict.set_item(intern!(py, "value"), value)?;
    dict.set_item(intern!(py, "unit"), unit)?;
    dict.set_item(intern!(py, "min"), min)?;
    dict.set_item(intern!(py, "max"), max)?;
    Ok(dict)
}

pub(super) fn format_pressure_stamp(py: Python<'_>, p: f64) -> PyResult<String> {
    // IEEE-754 f64 within (-2^52, 2^52) rounds tie-to-even directly into i64,
    // matching CPython float.__format__(".0f") including signed "-0".
    if p.abs() < 4_503_599_627_370_496.0 {
        let rounded = p.round_ties_even();
        if rounded == 0.0 {
            return Ok(if rounded.is_sign_negative() {
                "-0".to_owned()
            } else {
                "0".to_owned()
            });
        }
        return Ok(format!("{}", rounded as i64));
    }
    py.get_type::<PyFloat>()
        .call1((p,))?
        .call_method1(intern!(py, "__format__"), (intern!(py, ".0f"),))?
        .extract()
}

fn push_target<'py>(
    py: Python<'py>,
    values: &Bound<'py, PyList>,
    id: String,
    label: String,
    x: f64,
    y: f64,
    data: Bound<'py, PyList>,
) -> PyResult<()> {
    let item = PyDict::new(py);
    item.set_item(intern!(py, "id"), id)?;
    item.set_item(intern!(py, "label"), label)?;
    item.set_item(intern!(py, "x"), x)?;
    item.set_item(intern!(py, "y"), y)?;
    item.set_item(intern!(py, "values"), data)?;
    values.append(item)
}

#[pyfunction]
pub(super) fn sounding_interactive_geometry<'py>(
    py: Python<'py>,
    sw: &Bound<'py, PyAny>,
    inspection: bool,
) -> PyResult<Bound<'py, PyAny>> {
    let api = PyModule::import(py, intern!(py, "sharpmod.rendering.interactive"))?;
    let profile = sw.getattr(intern!(py, "default_prof"))?;
    let sound = Plot::new(sw.getattr(intern!(py, "sound"))?, sw, &api, !inspection)?;
    let hodo = Plot::new(sw.getattr(intern!(py, "hodo"))?, sw, &api, true)?;
    let hodo_style = crate::hodograph::style(&hodo.widget)?;
    let pmin: f64 = sound.widget.getattr(intern!(py, "pmin"))?.extract()?;
    let pmax: f64 = sound.widget.getattr(intern!(py, "pmax"))?.extract()?;
    let scale: f64 = sound.widget.getattr(intern!(py, "scale"))?.extract()?;
    let originx: f64 = if inspection {
        0.
    } else {
        sound.widget.getattr(intern!(py, "originx"))?.extract()?
    };
    let originy: f64 = sound.widget.getattr(intern!(py, "originy"))?.extract()?;
    let prepare = PyModule::import(py, intern!(py, "sharpmod.backends._common"))?
        .getattr(intern!(py, "prepare_1d"))?;
    let pressure =
        crate::profile_input::column(&prepare, &profile.getattr(intern!(py, "pres"))?, "pres")?;
    let hght =
        crate::profile_input::column(&prepare, &profile.getattr(intern!(py, "hght"))?, "hght")?;
    let tmpc =
        crate::profile_input::column(&prepare, &profile.getattr(intern!(py, "tmpc"))?, "tmpc")?;
    let dwpc =
        crate::profile_input::column(&prepare, &profile.getattr(intern!(py, "dwpc"))?, "dwpc")?;
    let wdir =
        crate::profile_input::column(&prepare, &profile.getattr(intern!(py, "wdir"))?, "wdir")?;
    let wspd =
        crate::profile_input::column(&prepare, &profile.getattr(intern!(py, "wspd"))?, "wspd")?;
    let u_col = crate::profile_input::column(&prepare, &profile.getattr(intern!(py, "u"))?, "u")?;
    let v_col = crate::profile_input::column(&prepare, &profile.getattr(intern!(py, "v"))?, "v")?;
    let len = pressure.len();
    if hght.len() != len
        || tmpc.len() != len
        || dwpc.len() != len
        || wdir.len() != len
        || wspd.len() != len
        || u_col.len() != len
        || v_col.len() != len
    {
        return Err(pyo3::exceptions::PyValueError::new_err(
            "interactive sounding column lengths disagree",
        ));
    }
    let surface: usize = if inspection {
        0
    } else {
        profile.getattr(intern!(py, "sfc"))?.extract()?
    };
    let (left, top) = sound.position(
        sound.widget.getattr(intern!(py, "lpad"))?.extract()?,
        sound.widget.getattr(intern!(py, "tpad"))?.extract()?,
    );
    let (right, bottom) = sound.position(
        sound.widget.getattr(intern!(py, "brx"))?.extract()?,
        sound.widget.getattr(intern!(py, "bry"))?.extract()?,
    );

    let mut pres_to_pix_fn: Option<Bound<'py, PyAny>> = None;
    let mut tmpc_to_pix_fn: Option<Bound<'py, PyAny>> = None;
    let mut uv_to_pix_fn: Option<Bound<'py, PyAny>> = None;
    let values = (!inspection).then(|| PyList::empty(py));
    let mut inspection_levels = inspection.then(|| Vec::with_capacity(len));

    let k_index = intern!(py, "index");
    let k_pressure = intern!(py, "pressure");
    let k_y = intern!(py, "y");
    let k_x = intern!(py, "x");
    let k_height = intern!(py, "height");
    let k_tmpc = intern!(py, "tmpc");
    let k_dwpc = intern!(py, "dwpc");
    let k_wind_dir = intern!(py, "windDirection");
    let k_wind_spd = intern!(py, "windSpeed");
    let k_hodograph = intern!(py, "hodograph");

    for index in 0..len {
        let p = pressure[index];
        if !p.is_finite() {
            continue;
        }
        let in_pressure = (pmin..=pmax).contains(&p);
        let y = if in_pressure {
            let f = match &pres_to_pix_fn {
                Some(f) => f,
                None => pres_to_pix_fn.insert(sound.widget.getattr(intern!(py, "pres_to_pix"))?),
            };
            originy + f.call1((p,))?.extract::<f64>()? / scale
        } else {
            f64::NAN
        };
        let h_val = hght[index];
        let t_val = tmpc[index];
        let d_val = dwpc[index];
        let wd_val = wdir[index];
        let ws_val = wspd[index];
        let u_val = u_col[index];
        let v_val = v_col[index];

        if let Some(levels) = inspection_levels.as_mut() {
            if !in_pressure {
                continue;
            }
            let norm_y = sound.position(0., y).1;
            if !(top..=bottom).contains(&norm_y) {
                continue;
            }
            let level = PyDict::new(py);
            level.set_item(k_index, index)?;
            level.set_item(k_pressure, p)?;
            level.set_item(k_y, norm_y)?;
            level.set_item(k_height, h_val.is_finite().then_some(h_val))?;
            level.set_item(k_tmpc, t_val.is_finite().then_some(t_val))?;
            level.set_item(k_dwpc, d_val.is_finite().then_some(d_val))?;
            level.set_item(k_wind_dir, wd_val.is_finite().then_some(wd_val))?;
            level.set_item(k_wind_spd, ws_val.is_finite().then_some(ws_val))?;
            if u_val.is_finite() && v_val.is_finite() {
                let f = match &uv_to_pix_fn {
                    Some(f) => f,
                    None => uv_to_pix_fn.insert(hodo.widget.getattr(intern!(py, "uv_to_pix"))?),
                };
                let (hx, hy) = f.call1((u_val, v_val))?.extract::<(f64, f64)>()?;
                if hodo.contains(hx, hy) {
                    let (nx, ny) = hodo.position(hx, hy);
                    let wind = PyDict::new(py);
                    wind.set_item(k_x, nx)?;
                    wind.set_item(k_y, ny)?;
                    level.set_item(k_hodograph, wind)?;
                } else {
                    level.set_item(k_hodograph, py.None())?;
                }
            } else {
                level.set_item(k_hodograph, py.None())?;
            }
            levels.push((norm_y, level));
        } else if let Some(values) = values.as_ref() {
            let mut stamp_cache: Option<String> = None;
            if in_pressure {
                for (val, key, label) in
                    [(t_val, "tmpc", "Temperature"), (d_val, "dwpc", "Dewpoint")]
                {
                    if !val.is_finite() {
                        continue;
                    }
                    let f = match &tmpc_to_pix_fn {
                        Some(f) => f,
                        None => {
                            tmpc_to_pix_fn.insert(sound.widget.getattr(intern!(py, "tmpc_to_pix"))?)
                        }
                    };
                    let x = originx + f.call1((val, p))?.extract::<f64>()? / scale;
                    if let Some((nx, ny)) = sound.clip(x, y) {
                        let stamp = match &stamp_cache {
                            Some(s) => s.as_str(),
                            None => stamp_cache.insert(format_pressure_stamp(py, p)?).as_str(),
                        };
                        let entry =
                            PyList::new(py, [field_dict(py, key, label, val, "°C", -150, 65)?])?;
                        push_target(
                            py,
                            values,
                            format!("{key}:{index}"),
                            format!("{label} · {stamp} hPa"),
                            nx,
                            ny,
                            entry,
                        )?;
                    }
                }
            }
            if h_val.is_finite()
                && u_val.is_finite()
                && v_val.is_finite()
                && index >= surface
                && p >= f64::from(hodo_style.top_pressure)
            {
                let f = match &uv_to_pix_fn {
                    Some(f) => f,
                    None => uv_to_pix_fn.insert(hodo.widget.getattr(intern!(py, "uv_to_pix"))?),
                };
                let (x, wy) = f.call1((u_val, v_val))?.extract::<(f64, f64)>()?;
                if let Some((nx, ny)) = hodo.clip(x, wy) {
                    let stamp = match &stamp_cache {
                        Some(s) => s.as_str(),
                        None => stamp_cache.insert(format_pressure_stamp(py, p)?).as_str(),
                    };
                    let entry = PyList::new(
                        py,
                        [
                            field_dict(py, "u", "U wind", u_val, "kt", -350, 350)?,
                            field_dict(py, "v", "V wind", v_val, "kt", -350, 350)?,
                        ],
                    )?;
                    push_target(
                        py,
                        values,
                        format!("wind:{index}"),
                        format!("Wind · {stamp} hPa"),
                        nx,
                        ny,
                        entry,
                    )?;
                }
            }
        }
    }

    if let Some(values) = values {
        let number = PyModule::import(py, intern!(py, "sharpmod.bridge.params"))?
            .getattr(intern!(py, "num"))?;
        let storm = hodo.widget.getattr(intern!(py, "srwind"))?;
        for (visible, index, label, offset) in [
            (hodo_style.right, -1, "Right mover", 0),
            (hodo_style.left, -2, "Left mover", 2),
        ] {
            if !visible {
                continue;
            }
            let u = number.call1((storm.get_item(offset)?,))?;
            let v = number.call1((storm.get_item(offset + 1)?,))?;
            if u.is_none() || v.is_none() {
                continue;
            }
            let f = match &uv_to_pix_fn {
                Some(f) => f,
                None => uv_to_pix_fn.insert(hodo.widget.getattr(intern!(py, "uv_to_pix"))?),
            };
            let (x, y) = f.call1((&u, &v))?.extract::<(f64, f64)>()?;
            if let Some((nx, ny)) = hodo.clip(x, y) {
                let u_val: f64 = u.extract()?;
                let v_val: f64 = v.extract()?;
                let entry = PyList::new(
                    py,
                    [
                        field_dict(py, "u", "U wind", u_val, "kt", -350, 350)?,
                        field_dict(py, "v", "V wind", v_val, "kt", -350, 350)?,
                    ],
                )?;
                push_target(
                    py,
                    &values,
                    format!("storm:{index}"),
                    label.into(),
                    nx,
                    ny,
                    entry,
                )?;
            }
        }
        return Ok(values.into_any());
    }

    let mut ordered = inspection_levels.unwrap_or_default();
    ordered.sort_by(|a, b| b.0.total_cmp(&a.0));
    let bounds = PyDict::new(py);
    for (key, value) in [
        ("left", left),
        ("top", top),
        ("right", right),
        ("bottom", bottom),
    ] {
        bounds.set_item(key, value)?;
    }
    let result = PyDict::new(py);
    result.set_item(intern!(py, "bounds"), bounds)?;
    result.set_item(
        intern!(py, "levels"),
        PyList::new(py, ordered.into_iter().map(|(_, value)| value))?,
    )?;
    Ok(result.into_any())
}
pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(sounding_interactive_geometry, module)?)
}
