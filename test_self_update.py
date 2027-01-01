"""Exercise portable replacement without touching a live install."""
import hashlib
import json
from pathlib import Path
import tempfile
from unittest.mock import patch, Mock
import zipfile
import self_update as u


def test(root):
    v='9.0.0'
    folder=root/'stage'/('BeastManager-'+v)
    exe=folder.name+'.exe'
    archive=root/'test.zip'
    with zipfile.ZipFile(archive,'w') as z:
        for f in (*u.FILES[1:],exe,'_internal/assets/beastmanager.ico'):
            z.writestr(folder.name+'/'+f,b'new')
    payload=archive.read_bytes()
    asset=dict(name=folder.name+'-Windows.zip',digest='sha256:'+'0'*64,size=len(payload))
    opener=Mock()
    with patch.object(u.sys,'platform','win32'), patch.object(u,'ROOT',root),patch.object(u.sys,'frozen',True,create=True), \
         patch.object(u,'build_opener',return_value=opener), \
         patch.object(u,'download',return_value=json.dumps(dict(tag_name='v'+v,assets=[asset]))):
        opener.open.return_value=archive.open('rb')
        try: u.prepare(v,print)
        except ValueError as ex: assert 'checksum' in str(ex)
        else: raise AssertionError('Accepted damaged package')
    assert not list(root.glob('.beast-update-*'))
    u.unpack(archive,folder,v)
    target=root/'app'
    filename='BeastManager-1.0.0.exe'
    for name in (filename,'data/profile','_internal/old','assets/library.png','notes.txt'):
        p=target/name
        p.parent.mkdir(parents=True,exist_ok=True)
        p.write_bytes(b'old')
    def reject(path): raise RuntimeError('startup failed')
    try: u.replace(folder,target,filename,reject)
    except RuntimeError: pass
    else: raise AssertionError('No rollback')
    assert (target/filename).read_bytes()==(target/'_internal/old').read_bytes()==b'old'
    assert not (target/'loader.zip').exists()
    u.shutil.rmtree(folder.parent/'backup')
    u.replace(folder,target,filename,lambda path:None)
    assert (target/filename).read_bytes()==b'new'
    assert (target/'notes.txt').read_bytes()==(target/'data/profile').read_bytes()==b'old'
    with zipfile.ZipFile(archive,'w') as z:
        z.writestr(folder.name+'/_internal/../../data/profile',b'bad')
    try: u.unpack(archive,folder,v)
    except ValueError: pass
    else: raise AssertionError('Accepted unsafe path')


if __name__=='__main__':
    with tempfile.TemporaryDirectory(dir='.build') as tmp:
        test(Path(tmp))
    print('Update validation, rollback and preservation passed')
