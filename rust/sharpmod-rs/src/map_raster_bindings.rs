//! NumPy compatibility boundary for model raster rendering and browser encoding.

use crate::{
    map_raster::{self, Palette},
    numeric_grid::{self, NumericGrid},
};
use numpy::{
    ndarray::{ArrayD, ArrayViewD, ArrayViewMutD, Ix3, IxDyn},
    IntoPyArray, PyArray2, PyArrayDyn, PyReadonlyArray1, PyReadonlyArray2, PyReadonlyArrayDyn,
    PyReadwriteArrayDyn, PyUntypedArrayMethods,
};
use pyo3::{exceptions::PyValueError, prelude::*, types::PyBytes};

#[derive(FromPyObject)]
struct PaletteParameters {
    stops: Vec<(f64, String)>,
    stepped: bool,
    floor: Option<f64>,
    ceiling: Option<f64>,
}

impl PaletteParameters {
    fn palette(self) -> PyResult<Palette> {
        Palette::new(self.stops, self.stepped, self.floor, self.ceiling)
            .map_err(PyValueError::new_err)
    }
}

#[pyfunction(signature=(palette, size=1024))]
fn build_map_lut<'py>(
    py: Python<'py>,
    palette: PaletteParameters,
    size: usize,
) -> PyResult<(Bound<'py, PyArrayDyn<u8>>, f64, f64)> {
    let palette = palette.palette()?;
    let (low, high) = palette.limits();
    let table = py
        .detach(|| palette.lut(size))
        .map_err(PyValueError::new_err)?;
    Ok((
        ArrayD::from_shape_vec(IxDyn(&[size, 4]), table)
            .expect("validated lookup dimensions")
            .into_pyarray(py),
        low,
        high,
    ))
}

#[pyfunction(signature=(field,palette,size=1024))]
fn colorize_map_field<'py>(
    py: Python<'py>,
    field: NumericGrid<'py>,
    palette: PaletteParameters,
    size: usize,
) -> PyResult<Bound<'py, PyArrayDyn<u8>>> {
    let palette = palette.palette()?;
    let inputs = [field];
    let grids = numeric_grid::broadcast_views(&inputs)?;
    if grids.all_owned() {
        let mut owned = grids.into_owned();
        drop(inputs);
        let pixels = py
            .detach(|| palette.colorize_view(owned.buffers[0].as_view(), owned.cells, size))
            .map_err(PyValueError::new_err)?;
        owned.shape.push(4);
        return Ok(ArrayD::from_shape_vec(IxDyn(&owned.shape), pixels)
            .expect("preserved raster dimensions")
            .into_pyarray(py));
    }
    let pixels = palette
        .colorize_view(grids.buffers[0].as_view(), grids.cells, size)
        .map_err(PyValueError::new_err)?;
    let mut shape = grids.shape;
    drop(grids.buffers);
    drop(inputs);
    // Yield the GIL once borrowed NumPy slices are dropped so pending bridge
    // control or cancellation requests run before returning to Python.
    let array = py.detach(|| {
        shape.push(4);
        ArrayD::from_shape_vec(IxDyn(&shape), pixels).expect("preserved raster dimensions")
    });
    Ok(array.into_pyarray(py))
}

fn read_rgba(rgba: ArrayViewD<'_, u8>) -> Vec<u8> {
    if let Some(data) = rgba.as_slice() {
        return data.to_vec();
    }
    let mut pixels = Vec::with_capacity(rgba.len());
    // A crop or vertical flip can still have contiguous scanlines.
    let image = rgba
        .into_dimensionality::<Ix3>()
        .expect("validated RGBA dimensions");
    for row in image.outer_iter() {
        if let Some(bytes) = row.as_slice() {
            pixels.extend_from_slice(bytes);
        } else {
            pixels.extend(row.iter().copied());
        }
    }
    pixels
}

fn write_rgba(mut rgba: ArrayViewMutD<'_, u8>, pixels: Vec<u8>) {
    if let Some(data) = rgba.as_slice_mut() {
        data.copy_from_slice(&pixels);
    } else {
        let source = ArrayViewD::from_shape(rgba.raw_dim(), &pixels).expect("unchanged RGBA size");
        rgba.assign(&source);
    }
}

fn ranges_overlap(a: (*const u8, usize), b: (*const u8, usize)) -> bool {
    let a_start = a.0 as usize;
    let a_end = a_start.saturating_add(a.1);
    let b_start = b.0 as usize;
    let b_end = b_start.saturating_add(b.1);
    a_start < b_end && b_start < a_end
}

#[pyfunction(signature=(rgba,field,interval,colour,width=1.2))]
fn draw_map_contours(
    py: Python<'_>,
    mut rgba: PyReadwriteArrayDyn<'_, u8>,
    field: NumericGrid<'_>,
    interval: f64,
    colour: &str,
    width: f64,
) -> PyResult<()> {
    if !interval.is_finite() || interval <= 0.0 {
        return Ok(());
    }
    let inputs = [field];
    let grids = numeric_grid::broadcast_views(&inputs)?;
    if grids.shape.len() != 2
        || rgba.ndim() != 3
        || rgba.shape()[2] != 4
        || rgba.shape()[..2] != grids.shape
    {
        return Err(PyValueError::new_err(
            "contour field and RGBA image dimensions do not match",
        ));
    }
    let color = map_raster::rgb(colour).map_err(PyValueError::new_err)?;
    let (height, grid_width) = (grids.shape[0], grids.shape[1]);
    let field_view = grids.buffers[0].as_view();
    let field_range = field_view.byte_range();
    let mut rgba_view = rgba.as_array_mut();
    let can_in_place = rgba_view
        .as_slice()
        .is_some_and(|slice| !ranges_overlap((slice.as_ptr(), slice.len()), field_range));
    if can_in_place {
        if let Some(rgba_slice) = rgba_view.as_slice_mut() {
            map_raster::draw_contours_view(
                rgba_slice, field_view, height, grid_width, interval, color, width,
            );
            drop(rgba_view);
            drop(grids);
            drop(inputs);
            drop(rgba);
            py.detach(|| {});
            return Ok(());
        }
    }
    drop(rgba_view);
    let owned = grids.into_owned();
    drop(inputs);
    let mut pixels = read_rgba(rgba.as_array());
    py.detach(|| {
        map_raster::draw_contours(
            &mut pixels,
            &owned.buffers[0],
            height,
            grid_width,
            interval,
            color,
            width,
        )
    });
    write_rgba(rgba.as_array_mut(), pixels);
    Ok(())
}

#[pyfunction]
fn reproject_global_map_field<'py>(
    py: Python<'py>,
    field: PyReadonlyArray2<'py, f32>,
    size: (usize, usize),
    bounds: (f64, f64, f64, f64),
) -> PyResult<Bound<'py, PyArray2<f32>>> {
    let field = field.as_array();
    let values = py
        .detach(|| map_raster::reproject::regular_global(field, size, bounds))
        .map_err(PyValueError::new_err)?;
    Ok(values.into_pyarray(py))
}

#[pyfunction]
fn reproject_regional_map_field<'py>(
    py: Python<'py>,
    field: PyReadonlyArray2<'py, f32>,
    x: PyReadonlyArray1<'py, f64>,
    y: PyReadonlyArray1<'py, f64>,
    size: (usize, usize),
) -> PyResult<Bound<'py, PyArray2<f32>>> {
    let (field, x, y) = (field.as_array(), x.as_array(), y.as_array());
    let values = py
        .detach(|| map_raster::reproject::regional(field, x, y, size))
        .map_err(PyValueError::new_err)?;
    Ok(values.into_pyarray(py))
}

#[pyfunction]
fn reproject_global_ptype_map_field<'py>(
    py: Python<'py>,
    field: PyReadonlyArray2<'py, f32>,
    size: (usize, usize),
    bounds: (f64, f64, f64, f64),
    stride: f64,
    floor: f64,
    clamp: f64,
) -> PyResult<Bound<'py, PyArray2<f32>>> {
    let field = field.as_array();
    let scale = map_raster::reproject::PtypeScale {
        stride,
        floor,
        clamp,
    };
    let values = py
        .detach(|| map_raster::reproject::regular_global_ptype(field, size, bounds, scale))
        .map_err(PyValueError::new_err)?;
    Ok(values.into_pyarray(py))
}

#[pyfunction]
#[allow(clippy::too_many_arguments)]
fn reproject_regional_ptype_map_field<'py>(
    py: Python<'py>,
    field: PyReadonlyArray2<'py, f32>,
    x: PyReadonlyArray1<'py, f64>,
    y: PyReadonlyArray1<'py, f64>,
    size: (usize, usize),
    stride: f64,
    floor: f64,
    clamp: f64,
) -> PyResult<Bound<'py, PyArray2<f32>>> {
    let (field, x, y) = (field.as_array(), x.as_array(), y.as_array());
    let scale = map_raster::reproject::PtypeScale {
        stride,
        floor,
        clamp,
    };
    let values = py
        .detach(|| map_raster::reproject::regional_ptype(field, x, y, size, scale))
        .map_err(PyValueError::new_err)?;
    Ok(values.into_pyarray(py))
}

#[pyfunction]
fn quantize_map_field<'py>(
    py: Python<'py>,
    values: NumericGrid<'py>,
) -> PyResult<(Bound<'py, PyBytes>, f64, f64, f64)> {
    let inputs = [values];
    let grids = numeric_grid::broadcast_views(&inputs)?;
    let (bytes, scale, low, high) = if grids.all_owned() {
        let owned = grids.into_owned();
        drop(inputs);
        py.detach(|| {
            crate::map_quantization::quantize_view(owned.buffers[0].as_view(), owned.cells)
        })
    } else {
        let out = crate::map_quantization::quantize_view(grids.buffers[0].as_view(), grids.cells);
        drop(grids);
        drop(inputs);
        // Yield the GIL before returning so any waiting bridge cancellation or
        // liveness request runs prior to the caller's post-quantize check.
        py.detach(|| {});
        out
    };
    Ok((PyBytes::new(py, &bytes), scale, low, high))
}

#[pyfunction]
fn encode_map_png<'py>(
    py: Python<'py>,
    rgba: PyReadonlyArrayDyn<'py, u8>,
    max_bytes: usize,
) -> PyResult<Bound<'py, PyBytes>> {
    let fail = |message: String| {
        crate::model_http_bindings::field_error(
            py,
            sharpmod_weather::model_http::Error::Invalid(message),
        )
    };
    if rgba.ndim() != 3 || rgba.shape()[2] != 4 {
        return Err(fail("field image must be an RGBA array".into()));
    }
    let (height, width) = (rgba.shape()[0], rgba.shape()[1]);
    let width = u32::try_from(width)
        .map_err(|_| fail("field image width exceeds PNG dimensions".into()))?;
    let height = u32::try_from(height)
        .map_err(|_| fail("field image height exceeds PNG dimensions".into()))?;
    let pixels = read_rgba(rgba.as_array());
    let encoded = py
        .detach(|| sharpmod_weather::raster_png::encode(width, height, &pixels, max_bytes))
        .map_err(fail)?;
    Ok(PyBytes::new(py, &encoded))
}

pub fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(build_map_lut, module)?)?;
    module.add_function(wrap_pyfunction!(colorize_map_field, module)?)?;
    module.add_function(wrap_pyfunction!(draw_map_contours, module)?)?;
    module.add_function(wrap_pyfunction!(reproject_global_map_field, module)?)?;
    module.add_function(wrap_pyfunction!(reproject_regional_map_field, module)?)?;
    module.add_function(wrap_pyfunction!(reproject_global_ptype_map_field, module)?)?;
    module.add_function(wrap_pyfunction!(
        reproject_regional_ptype_map_field,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(quantize_map_field, module)?)?;
    module.add_function(wrap_pyfunction!(encode_map_png, module)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use numpy::ndarray::{s, Array3};

    #[test]
    fn rgba_copies_preserve_strided_order_and_leave_padding_untouched() {
        for layout in [
            s![.., .., ..],
            s![..;-1, 1..5, ..],
            s![.., ..;2, ..;-1],
            s![1..1, .., ..],
        ] {
            let mut image =
                Array3::from_shape_fn((3, 6, 4), |(y, x, c)| (y * 24 + x * 4 + c) as u8);
            let mut expected = image.clone();
            let mut view = image.slice_mut(layout);
            let mut pixels = read_rgba(view.view().into_dyn());
            assert!(pixels.iter().eq(view.iter()));
            for pixel in &mut pixels {
                *pixel ^= 0xa5;
            }
            write_rgba(view.view_mut().into_dyn(), pixels);
            for byte in expected.slice_mut(layout) {
                *byte ^= 0xa5;
            }
            assert_eq!(image, expected);
        }
    }

    #[test]
    fn bindings_preserve_contiguous_and_strided_field_and_rgba_views() {
        use numpy::{
            ndarray::{Array2, ShapeBuilder},
            PyArrayMethods,
        };

        let _guard = crate::lock_python_backend_test();
        Python::initialize();
        Python::attach(|py| {
            let c_field = Array2::from_shape_vec((2, 3), vec![0.0f32, 0.0, 2.0, 0.0, 1.0, 2.0])
                .unwrap()
                .into_dyn()
                .into_pyarray(py);
            let f_field = Array2::from_shape_vec((2, 3).f(), vec![0.0f32, 0.0, 0.0, 1.0, 2.0, 2.0])
                .unwrap()
                .into_dyn()
                .into_pyarray(py);

            let make_params = || PaletteParameters {
                stops: vec![(0.0, "#102030".into()), (2.0, "#f0e0d0".into())],
                stepped: false,
                floor: None,
                ceiling: None,
            };
            let rgba_c = colorize_map_field(
                py,
                c_field.extract::<NumericGrid<'_>>().unwrap(),
                make_params(),
                16,
            )
            .unwrap();
            let rgba_f = colorize_map_field(
                py,
                f_field.extract::<NumericGrid<'_>>().unwrap(),
                make_params(),
                16,
            )
            .unwrap();
            assert_eq!(rgba_c.readonly().as_array(), rgba_f.readonly().as_array());

            let (q_c, scale_c, low_c, high_c) =
                quantize_map_field(py, c_field.extract::<NumericGrid<'_>>().unwrap()).unwrap();
            let (q_f, scale_f, low_f, high_f) =
                quantize_map_field(py, f_field.extract::<NumericGrid<'_>>().unwrap()).unwrap();
            assert_eq!(q_c.as_bytes(), q_f.as_bytes());
            assert_eq!((scale_c, low_c, high_c), (scale_f, low_f, high_f));

            // 1. C-contiguous in-place contour path.
            let canvas_c = Array3::<u8>::from_elem((2, 3, 4), 42)
                .into_dyn()
                .into_pyarray(py);
            draw_map_contours(
                py,
                canvas_c.readwrite(),
                c_field.extract::<NumericGrid<'_>>().unwrap(),
                1.0,
                "#010203",
                1.2,
            )
            .unwrap();

            // 2. Strided RGBA + Fortran field (reuses already-materialized owned field on detached fallback).
            let mut padded = Array3::<u8>::from_elem((4, 6, 4), 99);
            padded.slice_mut(s![1..3, 1..4, ..]).fill(42);
            let padded_py = padded.into_pyarray(py);
            let subview = padded_py
                .as_any()
                .get_item((
                    pyo3::types::PySlice::new(py, 1, 3, 1),
                    pyo3::types::PySlice::new(py, 1, 4, 1),
                    pyo3::types::PySlice::full(py),
                ))
                .unwrap()
                .cast_into::<PyArrayDyn<u8>>()
                .unwrap();
            draw_map_contours(
                py,
                subview.readwrite(),
                f_field.extract::<NumericGrid<'_>>().unwrap(),
                1.0,
                "#010203",
                1.2,
            )
            .unwrap();
            assert_eq!(
                canvas_c.readonly().as_array(),
                subview.readonly().as_array()
            );

            // 3. Strided RGBA + C-contiguous field (snapshots still-borrowed field on detached fallback).
            let mut padded2 = Array3::<u8>::from_elem((4, 6, 4), 99);
            padded2.slice_mut(s![1..3, 1..4, ..]).fill(42);
            let padded2_py = padded2.into_pyarray(py);
            let subview2 = padded2_py
                .as_any()
                .get_item((
                    pyo3::types::PySlice::new(py, 1, 3, 1),
                    pyo3::types::PySlice::new(py, 1, 4, 1),
                    pyo3::types::PySlice::full(py),
                ))
                .unwrap()
                .cast_into::<PyArrayDyn<u8>>()
                .unwrap();
            draw_map_contours(
                py,
                subview2.readwrite(),
                c_field.extract::<NumericGrid<'_>>().unwrap(),
                1.0,
                "#010203",
                1.2,
            )
            .unwrap();
            assert_eq!(
                canvas_c.readonly().as_array(),
                subview2.readonly().as_array()
            );
        });
    }
}
