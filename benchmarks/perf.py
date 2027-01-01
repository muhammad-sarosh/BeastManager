import json
import shutil
import sys
import tempfile
import time
from pathlib import Path

base = Path(".build/perf").resolve()
sys.path.insert(0, str(base / "lab"))
import config_format
import engine as e
import sharing as s

e.RESOURCES = Path.cwd()
out = {}


def bench(name, n, fn):
    samples = []
    for _ in range(n):
        t = time.perf_counter()
        fn()
        samples.append((time.perf_counter() - t) * 1000)
    out[name] = samples
    (base / "Python.json").write_text(json.dumps(out))
    print(name, flush=True)


with tempfile.TemporaryDirectory(dir=base) as tmp:
    root = Path(tmp)
    m = e.Manager(root / "data")
    m.game = root / "game"
    m.s["game"] = str(m.game)
    m.save()
    for f in [
        "GameAssembly.dll",
        "ChainedBeasts_Data/il2cpp_data/Metadata/global-metadata.dat",
        "ChainedBeasts.exe",
        "BepInEx/config/demo.cfg",
    ]:
        (m.game / f).parent.mkdir(exist_ok=True, parents=True)
        shutil.copyfile(base / "fixture" / f, m.game / f)
    bench("first", 1, m.guard)
    bench("guard", 21, m.guard)

    def loader():
        assert len(m.framework()) > 300

    bench("loader", 3, loader)
    out["install"] = []
    for i in range(3):
        if i:
            m.restore()
        assert not (m.game / "doorstop_config.ini").exists()
        t = time.perf_counter()
        files = m.framework()
        assert len(files) > 300
        m.apply(extra=files)
        out["install"].append((time.perf_counter() - t) * 1000)
    raw = (base / "1.zip").read_bytes()
    big = (base / "8.zip").read_bytes()
    bench("unpack", 15, lambda: e.unpack(big))
    bench("add", 15, lambda: m.add(raw))
    m.s["profiles"]["Solo"] = []
    m.save()
    dll = m.game / "BepInEx/plugins/demo.dll"

    def toggle():
        m.active.append("demo")
        m.apply()
        assert dll.is_file()
        m.active.clear()
        m.apply()
        assert not dll.exists()

    bench("toggle", 15, toggle)
    m.active.append("demo")
    m.apply()

    def switch():
        m.s["current"] = "Solo"
        m.apply()
        m.s["current"] = "Default"
        m.apply()
        assert dll.is_file()

    bench("switch", 11, switch)
    bench("undo", 12, m.restore)
    approved = m.snapshot(["BepInEx/plugins/demo.dll"])
    bench("backup", 9, lambda: m.backup_import(approved))

    def rollback():
        try:
            m.commit({n: m.blob(b"test") for n in ["blocking", "blocking/child"]})
        except OSError:
            pass
        else:
            raise AssertionError
        assert not (m.game / "blocking").exists()

    bench("rollback", 9, rollback)
    key = "BepInEx/config/demo.cfg"

    def config():
        data = (m.game / key).read_bytes()
        e.sha(data)
        assert len(config_format.Config(data).fields) == 200

    bench("config", 21, config)

    def save():
        data = (m.game / key).read_bytes()
        a, b = b"Option0 = true", b"Option0 = false"
        m.commit({key: m.blob(data.replace(a, b) if a in data else data.replace(b, a))})

    bench("save", 10, save)
    path = root / "profile.zip"
    bench("export", 21, lambda: s.export(m, False))
    doc = s.export(m, False)
    bench("bundle", 9, lambda: s.bundle(m, m.active, path, doc))
    bench("import", 9, lambda: s.open_profile(path))
    bench("load", 31, lambda: e.Manager(base / "ui100/data"))
