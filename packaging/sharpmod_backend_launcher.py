"""Frozen Python backend and worker entry points for the v3 desktop app."""

from __future__ import annotations

import multiprocessing
import os
import sys
from pathlib import Path

_FROZEN_DLL_DIRECTORIES = []
_FROZEN_DLL_HANDLES = []


def _prepare_frozen_dll_search() -> None:
    """Make sibling PySide6/shiboken6 DLL directories visible on Windows."""
    if not getattr(sys, "frozen", False) or not sys.platform.startswith("win"):
        return
    meipass = Path(getattr(sys, "_MEIPASS", Path(sys.executable).parent))
    for directory in (meipass, meipass / "PySide6", meipass / "shiboken6"):
        if not directory.is_dir():
            continue
        os.environ["PATH"] = str(directory) + os.pathsep + os.environ.get("PATH", "")
        try:
            _FROZEN_DLL_DIRECTORIES.append(os.add_dll_directory(str(directory)))
        except (AttributeError, OSError):
            # Older Windows/Python combinations use PATH alone.
            pass
    # Load the ABI-bearing libraries from the bundle explicitly. This prevents
    # Windows from satisfying QtCore.pyd's imports with an unrelated Qt copy
    # that happens to be resident in the host process search path.
    try:
        import ctypes

        for library in (
            meipass / "shiboken6" / "shiboken6.abi3.dll",
            meipass / "PySide6" / "Qt6Core.dll",
            meipass / "PySide6" / "pyside6.abi3.dll",
        ):
            if library.is_file():
                _FROZEN_DLL_HANDLES.append(ctypes.WinDLL(str(library)))
    except (AttributeError, OSError):
        # The extension import below records the detailed loader error.
        pass


_prepare_frozen_dll_search()


def _run() -> int:
    if sys.argv[1:] == ["--desktop-bridge"]:
        from sharpmod.bridge.server import main as bridge_main

        return bridge_main()
    if sys.argv[1:] == ["--sounding-render-worker"]:
        from sharpmod.bridge.render_worker import main as render_main

        return render_main()
    if len(sys.argv) >= 2 and sys.argv[1] == "--model-batch-worker":
        # The frozen executable is its own Python child-process host. Route the
        # private worker command before importing Qt so a cancellable model
        # batch remains isolated from the bridge and pays no widget startup cost.
        from sharpmod.tools.batch_extract import main as batch_main

        return batch_main(sys.argv[2:])
    print("This backend is started by the SHARPpy Reimagined desktop app.",
          file=sys.stderr)
    return 2


if __name__ == "__main__":
    # Safe no-op when unfrozen; required so a bundled child process (some Qt /
    # scientific libs may spawn one) re-runs this launcher instead of the app.
    multiprocessing.freeze_support()
    raise SystemExit(_run())
