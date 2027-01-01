import hashlib
import random
import shutil
from pathlib import Path

from startup import base, engine, package, setup

lab = base / "lab"
lab.mkdir(exist_ok=True)
shutil.copytree("native", lab / "native", dirs_exist_ok=True)
for f in ["Cargo.toml", "Cargo.lock", *Path().glob("*.py")]:
    shutil.copy2(f, lab)


def edit(path, a, b):
    p = lab / path
    s = p.read_text(encoding="utf8")
    assert a in s, a
    p.write_text(s.replace(a, b), encoding="utf8")


for name, rel, pin in [
    (
        "assembly",
        "GameAssembly.dll",
        "aaf09f7000da65742bf7f26cccbb64d77dfdfcf829e373ce1f238598d111b1b3",
    ),
    (
        "metadata",
        "ChainedBeasts_Data/il2cpp_data/Metadata/global-metadata.dat",
        "2eb1233fc429842679c84c427a8e64a2da27ab8ccd289af41f5ac58c96ff35bf",
    ),
]:
    idx = lab / "native/src" / (name + ".b3")
    size = int.from_bytes(idx.read_bytes()[:8], "little")
    data = random.Random(size).randbytes(size)
    engine.atomic(base / "fixture" / rel, data)
    edit("engine.py", pin, hashlib.sha256(data).hexdigest())
    import blake3

    idx.write_bytes(
        size.to_bytes(8, "little")
        + b"".join(
            blake3.blake3(data[i : i + 131072]).digest() for i in range(0, size, 131072)
        )
    )
    print(name, size)
engine.atomic(base / "fixture/ChainedBeasts.exe", b"")
engine.atomic(base / "fixture/BepInEx/core/BepInEx.Core.dll", b"installed")
engine.atomic(base / "fixture/doorstop_config.ini", b"enabled = true")
engine.atomic(
    base / "fixture/BepInEx/config/demo.cfg",
    (
        "[General]\n"
        + "".join(f"# Setting type: Boolean\nOption{i} = true\n" for i in range(200))
    ).encode(),
)
for n in [0, 100]:
    setup(base / f"ui{n}", n)
    m = engine.Manager(base / f"ui{n}" / "data")
    m.s["game"] = str(base / "fixture")
    m.save()
for n in [1, 8]:
    (base / f"{n}.zip").write_bytes(
        package("demo", data=random.Random(n).randbytes(n * 1048576), scope="local")
    )
edit("native/src/engine.rs", "fn backup(&self", "pub fn backup(&self")
for f in ["export", "read_profile", "bundle"]:
    edit("native/src/sharing.rs", "fn " + f + "(", "pub fn " + f + "(")
edit(
    "native/ui.cpp",
    'for (Str page : {"Library", "Profiles", "Settings"}) {',
    """QFile log(root+"/timings.txt"); log.open(QIODevice::WriteOnly);
            for(int k=0;k<10;k++) for (Str page : {"Profiles","Settings","Library"}) {
                QElapsedTimer timer; timer.start();""",
)
edit(
    "native/ui.cpp",
    'w.grab().save(root + "/.build/" + page + ".png");',
    """auto pix=w.grab(); log.write(page.toUtf8()+" "+QByteArray::number(timer.nsecsElapsed())+"\\n"); QCoreApplication::sendPostedEvents(nullptr,QEvent::DeferredDelete);""",
)
# Exercise the normal workflow test against the same disposable files.
edit(
    "native/src/tests.rs",
    "let source = detect();",
    'let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixture");',
)
