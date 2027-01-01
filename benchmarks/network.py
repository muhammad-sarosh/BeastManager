import json
import time

from startup import base

import engine

out = {}
for key, fn in [
    (
        "download",
        lambda: engine.download(
            "https://raw.githubusercontent.com/muhammad-sarosh/BeastManager/v1.4.0/README.md",
            2000000,
        ),
    ),
    ("update", engine.latest_manager),
]:
    out[key] = []
    for i in range(3):
        t = time.perf_counter()
        try:
            r = fn()
        except Exception as e:
            print(key, e)
            break
        out[key].append((time.perf_counter() - t) * 1000)
        print(key, len(r or ""))
(base / "PythonNet.json").write_text(json.dumps(out))
