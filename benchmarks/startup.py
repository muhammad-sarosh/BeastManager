import json
import os
import sys
import time
import uuid
import zipfile
from pathlib import Path

import psutil

sys.path.insert(0, str(Path.cwd()))
import engine
from test_sharing import package

base = Path(".build/perf").resolve()
base.mkdir(exist_ok=True, parents=True)


def setup(root, n):
    m = engine.Manager(root / "data")
    m.s["mods"] = {}
    m.game = root / "game"
    m.game.mkdir(exist_ok=True, parents=True)
    (m.game / "ChainedBeasts.exe").touch()
    m.s["game"] = str(m.game)
    engine.atomic(root / "data/no-startup-check", b"")
    for i in range(n):
        m.add(package(f"mod-{i:03}", scope="local"))
    m.save()


if __name__ == "__main__":
    roots = {}
    for name, path in [("Python", ".build"), ("Rust", "dist")]:
        z = Path(path) / "BeastManager-1.4.0-Windows.zip"
        with zipfile.ZipFile(z) as f:
            f.extractall(base / name)
        roots[name] = base / name / "BeastManager-1.4.0"
        setup(roots[name], 0)
    results = []
    for n in [0, 100]:
        if n:
            for root in roots.values():
                setup(root, n)
        for i in range(8):
            for name in list(roots)[:: 1 if i % 2 else -1]:
                root = roots[name]
                stage = root / (".beast-update-" + uuid.uuid4().hex)
                (stage / "backup").mkdir(parents=True)
                t = time.perf_counter()
                p = psutil.Popen(
                    [root / (root.name + ".exe"), "--updated", stage.name],
                    cwd=root,
                    env=dict(os.environ, QT_QPA_PLATFORM="offscreen"),
                )
                child = p
                try:
                    while not (stage / "ready").exists():
                        if time.perf_counter() - t > 30:
                            raise TimeoutError(name)
                        time.sleep(0.002)
                    ms = (time.perf_counter() - t) * 1000
                    if name == "Rust":
                        child = next(
                            q
                            for q in psutil.process_iter(["exe"])
                            if q.info["exe"]
                            and Path(q.info["exe"])
                            == root / "_internal/BeastManager.exe"
                        )
                    time.sleep(0.35)
                    c = child.cpu_times()
                    row = [
                        name,
                        n,
                        i,
                        ms,
                        child.memory_info().rss / 1048576,
                        (c.user + c.system) * 1000,
                        child.memory_info().peak_wset / 1048576,
                    ]
                    print(row, flush=True)
                    results.append(row)
                    (base / "startup.json").write_text(json.dumps(results))
                finally:
                    if child.is_running():
                        child.kill()
                    child.wait(5)
