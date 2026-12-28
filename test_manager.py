from engine import *
from unittest.mock import patch
import tempfile,shutil

def sample(meta,name):
    buf=io.BytesIO()
    with zipfile.ZipFile(buf,'w') as z:
        if meta: z.writestr('mod.json',json.dumps(meta))
        z.writestr(name,b'placeholder')
    return buf.getvalue()

samples=[dict(format=1,gameBuild=27542405,id=k,name=k,version='1.0.0',scope='local',dll=k+'.dll') for k in ('test-a','test-b')]



with tempfile.TemporaryDirectory(dir=ROOT/'.build') as temp:
    m=Manager(Path(temp)/'data')
    game=Path(temp)/'game'
    game.mkdir()
    (game/'ChainedBeasts.exe').touch()
    m.game=game
    m.s['game']=str(game)
    m.save()
    for n in ['GameAssembly.dll','ChainedBeasts_Data/il2cpp_data/Metadata/global-metadata.dat']:
        m.path(n).parent.mkdir(parents=True,exist_ok=True)
        shutil.copyfile(Path(detect())/n,m.path(n))
    m.guard()
    print('Build verified')
    for v in samples[:2]:
        m.active.append(m.add(sample(v,PL+v['dll'])))
    m.apply(extra=m.framework())
    assert all(m.path(PL+v['dll']).exists() for v in samples[:2])
    print('Loader & plugins installed')
    m.path('doorstop_config.ini').write_bytes(b'enabled = false')
    m.apply()
    assert b'enabled = true' in m.path('doorstop_config.ini').read_bytes()
    m.apply(True)
    m.s['profiles']['Solo']=['test-b']
    m.s['current']='Solo'
    m.apply()
    p=m.path(PL+samples[0]['dll'])
    assert not p.exists()
    m.restore()
    assert p.exists() and m.s['current']=='Default'
    p.write_bytes(b'external')
    try: m.apply()
    except ValueError: pass
    else: raise AssertionError()
    assert p.read_bytes()==b'external'
    print('Mode, profiles, rollback, file conflict passed')
    for name in ['../evil.dll','x:/abc','foo/NUL.dll','bad\\bad']:
        try: safe(name)
        except ValueError: continue
        raise AssertionError(name)
    print('Path checks passed')


v=dict(samples[0],id='studio.mod',name='Sample')

assert unpack(sample(v,PL+'studio.mod/mod.dll'))[0]==v
for meta,name in [(None,PL+samples[0]['dll']),(v,PL+'../evil.dll'),(dict(v,format=2),PL+'bad.dll')]:
    try: unpack(sample(meta,name))
    except ValueError: continue
    raise AssertionError(name)
assert compare({'a':'1'}, {'a':'2'})
assert not compare({'a':'1'}, {'a':'1'})
print('Manifest, third-party imports and party comparison passed')
assert source(v)=={}
for provider in ['github','gitlab','custom','nexus']:
    src=dict(provider=provider,repository='studio/tools',asset='tool-{version}.zip',url='https://example.com/feed',game='example',modId=1)
    m=dict(v,updates=src)
    raw=sample(dict(m,version='2.0.0'),PL+'plugin.dll')
    url='https://example.com/file.zip'
    asset=dict(name='tool-2.0.0.zip',url=url)
    info=dict(tag_name='v2.0.0',version='2.0.0',assets=[asset] if provider=='github' else dict(links=[asset]),download=url,sha256=sha(raw))
    with patch.dict(os.environ,NEXUS_API_KEY='test'),patch('engine.download',side_effect=[json.dumps(info).encode(),raw]):
        release=latest(m)
        if provider=='nexus': assert release['url'] is None
        else: assert retrieve(release)==raw
print('All four mocked providers passed')
