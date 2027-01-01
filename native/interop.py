"""Test-only exchange with the existing Python manager, in a Rust-created sandbox."""
from pathlib import Path
import sys

sys.path.insert(0,str(Path(__file__).resolve().parent.parent))
import engine
import sharing
from test_sharing import package

root=Path(sys.argv[1])
m=engine.Manager(root/'data')
if sys.argv[2]=='send':
    m.game=root/'game'
    m.s['game']=str(m.game)
    engine.atomic(m.game/'doorstop_config.ini',b'enabled = true')
    engine.atomic(m.game/'BepInEx/config/Å.cfg',b'\xef\xbb\xbf[X]\r\nA = 123\r\n')
    for key in ['z-demo','a-demo']:
        m.active.append(m.add(package(key,configs=['Å.cfg'] if key=='z-demo' else [])))
    m.save()
    doc=sharing.export(m,True)
    sharing.bundle(m,m.active,root/'reference.zip',doc)
else:
    doc,embedded=sharing.open_profile(root/'standalone.zip')
    assert doc==sharing.export(m,True)
    assert list(doc['mods'])==m.active==['z-demo','a-demo']
    staged,errors=sharing.import_sources(m,doc,m.active,root/'standalone.zip',embedded)
    assert not errors and list(staged)==m.active
    assert doc['settings']['z-demo']['Å.cfg']=='\ufeff[X]\r\nA = 123\r\n'
