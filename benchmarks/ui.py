import json
import os
import shutil
import subprocess
import time
from unittest.mock import patch

from startup import base, engine

os.environ["QT_QPA_PLATFORM"] = "offscreen"
from PySide6.QtCore import QEvent

import manager as ui

app = ui.QApplication([])
app.setStyle("Fusion")
app.setStyleSheet(ui.STYLE)
results = {}
for n in [0, 100]:
    root = base / f"ui{n}"
    runtime = root / "_internal"
    shutil.copytree(
        base / "Rust/BeastManager-1.4.0/_internal", runtime, dirs_exist_ok=True
    )
    exe = runtime / "BeastManager.exe"
    shutil.copyfile(base / "lab/target/release/BeastManager.exe", exe)
    subprocess.run([exe, "--preview"], check=True, timeout=100)
    for line in (root / "timings.txt").read_text().splitlines():
        key, t = line.split()
        results.setdefault("Rust" + key + str(n), []).append(int(t) / 1e6)
    with patch.object(ui, "Manager", side_effect=lambda: engine.Manager(root / "data")):
        w = ui.window = ui.Window()
        w.setAttribute(ui.Qt.WA_DontShowOnScreen)
        w.show()
        for _ in range(10):
            for key in ["Profiles", "Settings", "Library"]:
                t = time.perf_counter()
                w.draw(key)
                for j in range(4):
                    app.processEvents()
                pix = w.grab()
                results.setdefault("Python" + key + str(n), []).append(
                    (time.perf_counter() - t) * 1000
                )
                app.sendPostedEvents(None, QEvent.DeferredDelete)
        w.close()
    (base / "ui.json").write_text(json.dumps(results))
    print(n, flush=True)
