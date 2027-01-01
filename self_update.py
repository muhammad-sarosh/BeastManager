"""Portable Windows and AppImage updates. Run the verified new build from staging while replacing locked files."""
import hashlib
import json
import os
import ntpath
from pathlib import Path
import re
import shutil
import subprocess
import sys
import time
import uuid
import zipfile

from engine import APPIMAGE, native_env, release_name, ROOT, APP_VERSION, VER, check, download, version, build_opener, Redirect

FILES = ('_internal', 'assets/beastmanager.png', 'assets/library.png', 'README.md',
         'MODDING.md', 'loader.zip', 'loader.sha256')
STAGE = r'\.beast-update-[0-9a-f]{32}'


# Path.is_reserved was removed in Python 3.15. Archives target Windows.
def _reserved(part):
    if hasattr(ntpath, 'isreserved'):
        return ntpath.isreserved(part)
    from pathlib import PureWindowsPath
    return PureWindowsPath(part).is_reserved()


def unpack(archive, folder, v):
    exe = folder.name + '.exe'
    with zipfile.ZipFile(archive) as z:
        check(sum(i.file_size for i in z.infolist()) < 800_000_000, 'Oversized update')
        for item in z.infolist():
            parts = item.filename.split('/')
            check(parts[0] == folder.name and len(parts)>1 and
                  all(p and not p.endswith((' ','.')) and not any(c in p for c in '\\:')
                      and not _reserved(p) for p in parts), 'Invalid update path')
            check(parts[1]=='_internal' or '/'.join(parts[1:]) in (*FILES, exe),
                  'Unexpected update file')
            target = folder.joinpath(*parts[1:])
            target.parent.mkdir(parents=True, exist_ok=True)
            with z.open(item) as src, target.open('xb') as dst:
                shutil.copyfileobj(src, dst)
    check(all((folder/f).is_file() for f in (*FILES[1:], exe, '_internal/assets/beastmanager.ico')),
          'Incomplete update')
    return folder/exe


def prepare(v, report):
    check((sys.platform=='win32' or APPIMAGE) and getattr(sys,'frozen',False),
          'In-app updates require the Windows build or Linux AppImage. Update source builds with Git.')
    check(version(v)>version(APP_VERSION), 'Already up to date')
    info = json.loads(download('https://api.github.com/repos/muhammad-sarosh/BeastManager/releases/latest', 2_000_000))
    check(info['tag_name']=='v'+v and not info.get('draft') and not info.get('prerelease'),
          'The release changed. Check for updates again.')
    name = release_name(v)
    asset = next((a for a in info['assets'] if a['name']==name), {})
    digest = asset.get('digest') or ''
    check(re.fullmatch('sha256:[0-9a-f]{64}', digest), 'Missing GitHub checksum')
    size = asset['size']
    check(0<size<=300_000_000, 'Unexpected download size')
    stage = (APPIMAGE.parent if APPIMAGE else ROOT)/('.beast-update-'+uuid.uuid4().hex)
    stage.mkdir()
    try:
        archive = stage/'update.zip'
        url = f'https://github.com/muhammad-sarosh/BeastManager/releases/download/v{v}/{name}'
        h = hashlib.sha256()
        with build_opener(Redirect).open(url,timeout=30) as src, archive.open('xb') as dst:
            while chunk := src.read(512*1024):
                h.update(chunk)
                dst.write(chunk)
                check(dst.tell()<=size, 'Oversized download')
                report(f'Downloading {dst.tell()*100//size}%')
        check(archive.stat().st_size==size and 'sha256:'+h.hexdigest()==digest, 'Update checksum failed')
        report('Preparing restart…')
        if APPIMAGE:
            archive.chmod(0o755)
            return archive
        exe = unpack(archive, stage/f'BeastManager-{v}', v)
        archive.unlink()
        return exe
    except Exception:
        shutil.rmtree(stage, ignore_errors=True)
        raise


def launch(exe, *args):
    env = dict(os.environ, PYINSTALLER_RESET_ENVIRONMENT='1')
    return subprocess.Popen([str(exe), *args], cwd=exe.parent, env=env)


def replace(folder, target, filename, start):
    backup = folder.parent/'backup'
    backup.mkdir()
    saved, installed = [], []
    try:
        for name in (*FILES, filename):
            dest = target/name
            old = backup/name
            if dest.exists():
                old.parent.mkdir(exist_ok=True, parents=True)
                dest.rename(old)
                saved.append((old,dest))
            installed.append(dest)
            src = folder/(folder.name+'.exe' if name==filename else name)
            if name=='_internal':
                shutil.copytree(src,dest)
            else:
                dest.parent.mkdir(exist_ok=True, parents=True)
                shutil.copy2(src,dest)
        start(target/filename)
    except Exception:
        for path in reversed(installed):
            if path.is_dir():
                shutil.rmtree(path)
            else:
                path.unlink(missing_ok=True)
        for old,dest in reversed(saved):
            old.rename(dest)
        raise


def finish(filename):
    from PySide6.QtCore import QLockFile
    stage = ROOT.parent
    target = stage.parent
    check(re.fullmatch(STAGE, stage.name) and ROOT.name=='BeastManager-'+APP_VERSION and
          re.fullmatch(r'BeastManager(?:-'+VER+r')?\.exe',filename) and (target/filename).is_file(),
          'Invalid installation location')
    lock = QLockFile(str(target/'manager.lock'))
    check(lock.tryLock(30000), 'Close BeastManager and try again.')
    def start(exe):
        lock.unlock()
        child = launch(exe, '--updated', stage.name)
        for _ in range(300):
            if (stage/'ready').exists():
                return
            if child.poll() is not None:
                break
            time.sleep(.1)
        if child.poll() is None:
            child.kill()
            child.wait()
        raise RuntimeError('New version failed to start. Restoring previous files.')
    try:
        time.sleep(.5)
        replace(ROOT,target,filename,start)
    finally:
        if lock.isLocked():
            lock.unlock()


def ready(name):
    from PySide6.QtCore import QTimer
    check(re.fullmatch(STAGE,name), 'Invalid update folder')
    stage = ROOT/name
    check(stage.resolve()==stage and (stage/'backup').is_dir(), 'Invalid backup')
    (stage/'ready').touch()
    QTimer.singleShot(2500,lambda:shutil.rmtree(stage,ignore_errors=True))


def install_image(downloaded, lock):
    """Exchange files on the same volume. Keep the old inode until startup succeeds."""
    stage=downloaded.parent
    backup=stage/'previous.AppImage'
    try:
        try:
            os.link(APPIMAGE,backup)
        except OSError:
            shutil.copy2(APPIMAGE,stage/'copy')
            (stage/'copy').rename(backup)
        downloaded.replace(APPIMAGE)
        lock.unlock()
        # The original launch may have used the no-FUSE fallback.
        child=subprocess.Popen([str(APPIMAGE),'--appimage-extract-and-run','--image-updated',stage.name],
                               env=native_env())
        for _ in range(450):
            if (stage/'ready').exists():
                shutil.rmtree(stage,ignore_errors=True)
                return
            if child.poll() is not None:
                break
            time.sleep(.1)
        if child.poll() is None:
            child.kill()
            child.wait()
        raise RuntimeError('AppImage could not start. Restoring the previous version.')
    except Exception:
        if backup.exists():
            backup.replace(APPIMAGE)
        if not lock.isLocked():
            lock.tryLock(5000)
        shutil.rmtree(stage,ignore_errors=True)
        raise


def image_ready(name):
    check(re.fullmatch(STAGE,name),'Invalid update directory')
    stage=APPIMAGE.parent/name
    check(stage.resolve()==stage and (stage/'previous.AppImage').is_file(),'Invalid update backup')
    (stage/'ready').touch()
