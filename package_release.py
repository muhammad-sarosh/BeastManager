"""Build a portable archive from a clean PyInstaller output only."""
import hashlib
from pathlib import Path
import zipfile
from version import APP_VERSION

def package():
    name = f'BeastManager-{APP_VERSION}'
    root = Path('dist') / name
    files = [name + '.exe', 'README.md', 'MODDING.md', 'loader.zip', 'loader.sha256',
             'assets/beastmanager.png', 'assets/library.png']
    archive = root.with_name(name + '-Windows.zip')
    temp = archive.with_suffix('.zip.tmp')
    with zipfile.ZipFile(temp, 'w', zipfile.ZIP_DEFLATED, compresslevel=1) as z:
        for path in [root/f for f in files] + sorted((root/'_internal').rglob('*')):
            if not path.is_dir():
                z.write(path, path.relative_to(root.parent))
    with zipfile.ZipFile(temp) as z:
        if z.testzip() or hashlib.sha256(z.read(name+'/loader.zip')).hexdigest()!=z.read(name+'/loader.sha256').decode().strip():
            raise ValueError('Archive or loader checksum failed')
        z.getinfo(name+'/_internal/assets/beastmanager.ico')
    temp.replace(archive)
    with archive.open('rb') as f:
        digest = hashlib.file_digest(f,'sha256').hexdigest()
    archive.with_suffix('.zip.sha256').write_text(f'{digest}  {archive.name}\n',encoding='ascii')
    print(archive, digest)

if __name__=='__main__':
    package()
