from engine import *
import tempfile,shutil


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
    for v in REG[:2]:
        m.active.append(m.add((ROOT/(v['id']+'.zip')).read_bytes()))
    m.apply(extra=m.framework())
    assert all(m.path(PL+v['dll']).exists() for v in REG[:2])
    print('Loader & plugins installed')
    m.apply(False)
    assert b'enabled = false' in m.path('doorstop_config.ini').read_bytes()
    m.apply(True)
    m.s['profiles']['Solo']=['presets']
    m.s['current']='Solo'
    m.apply()
    p=m.path(PL+REG[0]['dll'])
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

def sample(meta,name):
    buf=io.BytesIO()
    with zipfile.ZipFile(buf,'w') as z:
        if meta: z.writestr('mod.json',json.dumps(meta))
        z.writestr(name,b'placeholder')
    return buf.getvalue()

v=dict(REG[0],id='studio.mod',name='Sample')
assert unpack(sample(v,PL+'studio.mod/mod.dll'))[0]==v
for meta,name in [(None,PL+REG[0]['dll']),(v,PL+'../evil.dll'),(dict(v,format=2),PL+'bad.dll')]:
    try: unpack(sample(meta,name))
    except ValueError: continue
    raise AssertionError(name)
assert compare({'a':'1'}, {'a':'2'})
assert not compare({'a':'1'}, {'a':'1'})
print('Manifest, third-party imports and party comparison passed')
