"""Exercise Linux artifact selection, restart handoff and failed startup recovery."""
from pathlib import Path
import tempfile
from unittest.mock import patch, Mock
import engine
import self_update as updater


def test_image(root):
    image = root/'BeastManager.AppImage'
    image.write_bytes(b'original')
    lock = Mock()
    stage = root/('.beast-update-'+'1'*32)
    package = stage/'download'
    with patch.object(engine,'APPIMAGE',image), patch.object(updater,'APPIMAGE',image):
        assert engine.release_name('9.0.0') == 'BeastManager-9.0.0-Linux-x86_64.AppImage'
        stage.mkdir()
        package.write_bytes(b'broken')
        with patch.object(updater.subprocess,'Popen') as run:
            run.return_value.poll.return_value = 1
            lock.isLocked.return_value = False
            try:
                updater.install_image(package,lock)
            except RuntimeError:
                pass
            else:
                raise AssertionError('Accepted failed startup')
            lock.tryLock.assert_called_once()
            assert image.read_bytes() == b'original' and not stage.exists()

        stage.mkdir()
        package.write_bytes(b'new')
        def start(cmd,env):
            assert cmd == [str(image),'--appimage-extract-and-run','--image-updated',stage.name]
            assert image.read_bytes() == b'new'
            updater.image_ready(stage.name)
        with patch.object(updater.subprocess,'Popen',side_effect=start):
            updater.install_image(package,lock)
        assert image.read_bytes() == b'new' and not stage.exists()


if __name__ == '__main__':
    with tempfile.TemporaryDirectory(dir='.build') as folder:
        test_image(Path(folder).resolve())
    print('AppImage selection, restart handoff and rollback passed')
