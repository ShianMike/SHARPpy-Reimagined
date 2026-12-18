use super::*;
#[test]
fn original_values_keep_masked_columns_and_heterogeneous_storm_missing_values() {
    let _guard = crate::lock_python_backend_test();
    Python::initialize();
    Python::attach(|py|->PyResult<()> {
        let scope=PyDict::new(py);
        py.run(&std::ffi::CString::new(r#"
import numpy as np
from types import SimpleNamespace
profile=SimpleNamespace(tmpc=np.ma.array([0.,1.],mask=[0,1]),dwpc=np.array([np.nan,np.inf]),u=np.array([-9999.,0.]),v=np.array([0.,np.nan]),srwind=(np.ma.masked,10.,20.,None))
"#).unwrap(),Some(&scope),Some(&scope))?;
        scope.set_item("values",sounding_original_values(py,&scope.get_item("profile")?.unwrap())?)?;
        py.run(&std::ffi::CString::new("assert values == dict(tmpc=[0.,None],dwpc=[None,None],u=[-9999.,0.],v=[0.,None],storm=[None,10.,20.,None])").unwrap(),Some(&scope),Some(&scope))?;Ok(())
    }).unwrap();
}
use pyo3::ffi::c_str;
#[test]
fn edits_copy_each_column_once_and_reject_a_partial_transaction() {
    let _guard = crate::lock_python_backend_test();
    Python::initialize();
    Python::attach(|py|->PyResult<()> {
        let fixture=PyModule::from_code(py,c_str!(r#"
from types import SimpleNamespace
import numpy as np
class Array(np.ndarray):
    copies=0
    def copy(self):
        Array.copies += 1
        return super().copy()
p=SimpleNamespace(pres=np.array([1000.,900.,800.]),tmpc=np.array([20.,10.,0.]).view(Array),dwpc=np.array([10.,0.,-10.]))
class Collection:
    def __init__(self): self.calls=0
    def getHighlightedProf(self): return p
    def modify(self,index,**values): self.calls+=1; p.__dict__.update(values)
    def modifyStormMotion(self,*args): self.calls+=1
c=Collection()
edits=[{'index':0,'values':{'tmpc':21.}}, {'index':1,'values':{'tmpc':11.}}]
bad=[{'index':0,'values':{'tmpc':30.}}, {'index':-1,'values':{'u':1.}}]
"#),c_str!("edit_fixture.py"),c_str!("edit_fixture"))?;
        apply_sounding_edits(py,&fixture.getattr("c")?,fixture.getattr("edits")?.cast()?)?;
        assert_eq!(fixture.getattr("Array")?.getattr("copies")?.extract::<usize>()?,1);
        assert!(apply_sounding_edits(py,&fixture.getattr("c")?,fixture.getattr("bad")?.cast()?).is_err());
        assert_eq!(fixture.getattr("c")?.getattr("calls")?.extract::<usize>()?,1);
        Ok(())
    }).unwrap();
}

#[test]
fn geometry_preserves_tie_to_even_stamps_bounds_and_inspection_sorting() {
    let _guard = crate::lock_python_backend_test();
    Python::initialize();
    Python::attach(|py| -> PyResult<()> {
        for p in [1012.5_f64, 1013.5, -0.5, -0.4, 0.4, 0.5, -0.0, 0.0, 1.0e20] {
            let py_stamp: String = py
                .get_type::<pyo3::types::PyFloat>()
                .call1((p,))?
                .call_method1("__format__", (".0f",))?
                .extract()?;
            assert_eq!(geometry::format_pressure_stamp(py, p)?, py_stamp, "p={p}");
        }

        let setup = PyModule::from_code(
            py,
            c_str!(
                r##"
import sys
import types
import numpy as np

def run_with_sw(fn):
    saved = {
        k: sys.modules.get(k)
        for k in ("qtpy", "qtpy.QtCore", "sharpmod.rendering.interactive")
    }
    mock_qpoint = None
    try:
        qtpy = types.ModuleType("qtpy")
        core = types.ModuleType("qtpy.QtCore")
        class QPoint:
            def __init__(self, x, y):
                self._x, self._y = x, y
            def x(self): return self._x
            def y(self): return self._y
        mock_qpoint = QPoint
        core.QPoint = QPoint
        qtpy.QtCore = core
        sys.modules["qtpy"] = qtpy
        sys.modules["qtpy.QtCore"] = core
        sys.modules.pop("sharpmod.rendering.interactive", None)

        class Sound:
            pmin, pmax, scale, originx, originy = 100.0, 1050.0, 2.0, 10.0, 20.0
            lpad, tpad, brx, bry = 10.0, 10.0, 390.0, 390.0
            _ox, _oy = 50.0, 40.0
            def width(self): return 400.0
            def height(self): return 400.0
            def mapTo(self, _root, _pt): return QPoint(int(self._ox), int(self._oy))
            def pres_to_pix(self, p): return (1050.0 - p) * 0.5
            def tmpc_to_pix(self, t, p): return 100.0 + t * 2.0 + (1050.0 - p) * 0.1

        class Hodo:
            _ox, _oy = 500.0, 40.0
            _sharpmod_hodo_style = (500, True, False, True, False)
            srwind = [12.0, -4.0, -9999.0, 5.0]
            def width(self): return 300.0
            def height(self): return 300.0
            def mapTo(self, _root, _pt): return QPoint(int(self._ox), int(self._oy))
            def uv_to_pix(self, u, v): return (150.0 + float(u) * 2.0, 150.0 - float(v) * 2.0)

        prof = types.SimpleNamespace(
            sfc=1,
            pres=np.array([1013.5, 1012.5, 700.0, 400.0, 50.0]),
            hght=np.array([50.0, 120.0, 3000.0, 7000.0, 20000.0]),
            tmpc=np.array([25.0, 24.0, 5.0, -25.0, -55.0]),
            dwpc=np.array([20.0, 19.0, -5.0, np.nan, -65.0]),
            wdir=np.array([180.0, 200.0, 250.0, 270.0, 280.0]),
            wspd=np.array([10.0, 15.0, 30.0, 50.0, 60.0]),
            u=np.array([0.0, 5.0, 15.0, 45.0, 55.0]),
            v=np.array([10.0, 14.0, 10.0, -10.0, 12.0]),
        )
        sw = types.SimpleNamespace(
            default_prof=prof,
            sound=Sound(),
            hodo=Hodo(),
        )
        sw.width = lambda: 1000.0
        sw.height = lambda: 600.0
        return fn(sw), mock_qpoint
    finally:
        for k, v in saved.items():
            if v is None:
                sys.modules.pop(k, None)
            else:
                sys.modules[k] = v
"##
            ),
            c_str!("interactive_geom_fixture.py"),
            c_str!("interactive_geom_fixture"),
        )?;

        let checker = pyo3::types::PyCFunction::new_closure(
            py,
            Some(c"check_geom"),
            None,
            |args: &Bound<'_, pyo3::types::PyTuple>, _| -> PyResult<Py<PyAny>> {
                let py = args.py();
                let sw = args.get_item(0)?;
                let targets = geometry::sounding_interactive_geometry(py, &sw, false)?;
                let ids: Vec<String> = targets
                    .try_iter()?
                    .map(|item| item?.get_item("id")?.extract::<String>())
                    .collect::<PyResult<_>>()?;
                // Level 0 (1013.5, below sfc=1): only tmpc & dwpc, no wind:0.
                // Level 1 (1012.5, >= sfc): tmpc:1, dwpc:1, wind:1.
                // Level 2 (700.0, >= 500 topPressure): tmpc:2, dwpc:2, wind:2.
                // Level 3 (400.0 < 500): tmpc:3, dwpc is NaN, no wind:3.
                // Level 4 (50.0 < pmin=100): excluded completely.
                // Storm: right mover only (storm:-1).
                assert_eq!(
                    ids,
                    vec![
                        "tmpc:0", "dwpc:0", "tmpc:1", "dwpc:1", "wind:1", "tmpc:2", "dwpc:2",
                        "wind:2", "tmpc:3", "storm:-1",
                    ]
                );
                let labels: Vec<String> = targets
                    .try_iter()?
                    .map(|item| item?.get_item("label")?.extract::<String>())
                    .collect::<PyResult<_>>()?;
                assert_eq!(labels[0], "Temperature · 1014 hPa");
                assert_eq!(labels[2], "Temperature · 1012 hPa");
                assert_eq!(labels[4], "Wind · 1012 hPa");

                let insp = geometry::sounding_interactive_geometry(py, &sw, true)?;
                let levels = insp.get_item("levels")?;
                let pressures: Vec<f64> = levels
                    .try_iter()?
                    .map(|item| item?.get_item("pressure")?.extract::<f64>())
                    .collect::<PyResult<_>>()?;
                // pres_to_pix(p) = (1050.0 - p) * 0.5 grows as p decreases, so sorting descending by y puts 400.0 first.
                assert_eq!(pressures, vec![400.0, 700.0, 1012.5, 1013.5]);
                let ys: Vec<f64> = levels
                    .try_iter()?
                    .map(|item| item?.get_item("y")?.extract::<f64>())
                    .collect::<PyResult<_>>()?;
                assert!(ys.windows(2).all(|w| w[0] >= w[1]));
                Ok(py.None())
            },
        )?;
        let pair = setup.getattr("run_with_sw")?.call1((checker,))?;
        let mock_qpoint = pair.get_item(1)?;
        let sys_modules = PyModule::import(py, "sys")?.getattr("modules")?;
        if let Ok(interactive_mod) = sys_modules.get_item("sharpmod.rendering.interactive") {
            assert!(!interactive_mod.getattr("QPoint")?.is(&mock_qpoint));
        }
        Ok(())
    })
    .unwrap();
}
