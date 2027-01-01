"""Run both implementations against the same real loader and supported game build."""
from pathlib import Path
import shutil
import statistics
import subprocess
import tempfile
from time import perf_counter
import engine
from test_sharing import package


def baseline(root):
    m=engine.Manager(root/'data')
    installed=engine.detect()
    if not installed:
        raise RuntimeError('The supported Steam game must be installed and closed.')
    m.game=root/'game'
    m.s['game']=str(m.game)
    for n in ('GameAssembly.dll','ChainedBeasts_Data/il2cpp_data/Metadata/global-metadata.dat'):
        dst=m.game/n
        dst.parent.mkdir(parents=True,exist_ok=True)
        shutil.copyfile(Path(installed)/n,dst)
    (m.game/'ChainedBeasts.exe').touch()
    m.save()
    t=perf_counter()
    m.guard()
    print('Python first verification',round(1000*(perf_counter()-t),3),'ms')
    key=m.add(package('demo',scope='local'))
    m.active.append(key)
    m.apply(extra=m.framework())
    m.active.clear()
    m.apply()
    dll=m.game/engine.PL/'demo.dll'
    guards=[]
    toggles=[]
    for _ in range(101):
        t=perf_counter()
        m.guard()
        guards.append(1000*(perf_counter()-t))
        t=perf_counter()
        m.active.append(key)
        m.apply()
        assert dll.read_bytes()==b'plugin'
        m.active.clear()
        m.apply()
        assert not dll.exists()
        m.state.read_bytes()
        toggles.append(1000*(perf_counter()-t))
    for name,samples in [('verification',guards),('enable then disable',toggles)]:
        samples.sort()
        print(f'Python {name} median {statistics.median(samples):.3f}ms, p95 {samples[95]:.3f}ms, p99 {samples[99]:.3f}ms',flush=True)


if __name__=='__main__':
    with tempfile.TemporaryDirectory() as root:
        baseline(Path(root))
    subprocess.run(['cargo','test','--locked','--release','tests::deployment','--',
                    '--ignored','--exact','--nocapture'],check=True)
