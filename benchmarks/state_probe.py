import json
import sys
import time
from pathlib import Path

from engine import Manager

manager = Manager(Path(sys.argv[1]))
samples = []
for j in range(10):
    if sys.argv[2] == "edit":
        profiles = manager.s["profiles"]
        src, dst = ("Solo", "Test") if j % 2 == 0 else ("Test", "Solo")
        profiles[dst] = profiles.pop(src)
    start = time.perf_counter()
    manager.save()
    samples.append((time.perf_counter() - start) * 1000)
    assert Manager(manager.base).s == manager.s
print(json.dumps(samples))
