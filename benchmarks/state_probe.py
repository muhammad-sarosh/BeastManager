import json
import sys
import time
from pathlib import Path

from engine import Manager

manager = Manager(Path(sys.argv[1]))
samples = []
for _ in range(10):
    start = time.perf_counter()
    manager.save()
    samples.append((time.perf_counter() - start) * 1000)
print(json.dumps(samples))
