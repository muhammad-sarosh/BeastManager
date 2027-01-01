import json
import statistics
from pathlib import Path

base = Path(".build/perf")


def read(k):
    return json.loads((base / (k + ".json")).read_text())


data = {k: read(k) for k in ("Python", "Rust")}
for k, d in data.items():
    for key in ("state", "edit"):
        d[key] = read("paired")[key][k]
    for n in (0, 100):
        rows = [r for r in read("startup") if r[0] == k and r[1] == n and r[2] > 0]
        for i, key in enumerate(["ready", "rss", "cpu", "peak"], 3):
            d[key + str(n)] = [r[i] for r in rows]
        for p in ("Library", "Profiles", "Settings"):
            d[p + str(n)] = read("ui")[k + p + str(n)][1:]
    d["zip"] = [
        (Path(".build" if k == "Python" else "dist") / "BeastManager-1.4.0-Windows.zip")
        .stat()
        .st_size
        / 1048576
    ]
    if (base / (k + "Net.json")).exists():
        d.update(read(k + "Net"))
groups = {
    "Launch and resources": {
        "ready0": "Window ready · empty",
        "ready100": "Window ready · 100 mods",
        "cpu0": "CPU time · empty",
        "cpu100": "CPU time · 100 mods",
        "rss0": "Working set · empty",
        "rss100": "Working set · 100 mods",
        "peak0": "Peak memory · empty",
        "peak100": "Peak memory · 100 mods",
        "zip": "Windows ZIP size",
    },
    "Page redraws": {
        p + str(n): p + (" · 100 mods" if n else " · empty")
        for n in (0, 100)
        for p in ("Library", "Profiles", "Settings")
    },
    "Game and loader": {
        "first": "First verification",
        "guard": "Repeat verification",
        "loader": "Prepare loader files",
        "install": "Prepare and deploy loader",
        "toggle": "Enable then disable",
        "switch": "Switch profiles and back",
        "undo": "Undo previous switch",
        "rollback": "Roll back failed write",
    },
    "Mods and profiles": {
        "unpack": "Unpack 8 MiB ZIP",
        "add": "Add 1 MiB mod to library",
        "backup": "Create and verify backup",
        "export": "Build profile metadata",
        "bundle": "Write profile bundle",
        "import": "Open profile bundle",
        "load": "Load 100-mod state",
        "state": "Save unchanged state",
        "edit": "Save profile rename",
    },
    "Settings and network": {
        "config": "Read 200 settings",
        "save": "Commit one config edit",
        "update": "GitHub update check",
        "download": "Download release README",
    },
}
rows = []
for group, items in groups.items():
    for key, label in items.items():
        a, b = [d.get(key, []) for d in data.values()]
        rows.append(
            [
                group,
                label,
                "MiB" if key.startswith(("zip", "rss", "peak")) else "ms",
                a,
                b,
            ]
        )
        if a and b:
            print(
                key,
                *(round(statistics.median(x), 3) for x in (a, b)),
                round(statistics.median(a) / statistics.median(b), 2),
            )
Path("dist/comparison.json").write_text(json.dumps(rows, indent=2))
status = (
    ""
    if all(d.get("update") for d in data.values())
    else "The live GitHub update comparison was unavailable. See the network log for the HTTP response."
)
Path("dist/comparison.html").write_text(
    Path("benchmarks/template.html")
    .read_text(encoding="utf8")
    .replace("UPDATE_STATUS", status)
    .replace("DATASET", json.dumps(rows)),
    encoding="utf8",
)
