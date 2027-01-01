"""Compare the standalone Qt client with the original on identical disposable libraries."""
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path
from unittest.mock import patch

os.environ.setdefault('QT_QPA_PLATFORM', 'offscreen')
import manager as ui
from PySide6.QtGui import QImage
from test_sharing import package


def compare(app, root, manager, populated, small):
    binary = root / ('BeastManager.exe' if os.name=='nt' else 'BeastManager')
    if (root / '_internal' / 'BeastManager.exe').is_file():
        binary = root / '_internal' / 'BeastManager.exe'
    env = dict(os.environ)
    env.pop('APPIMAGE',None)
    subprocess.run([binary, '--preview','--config-preview']+(['--minimum'] if small else []),env=env,check=True,timeout=30)
    with patch.object(ui,'Manager',return_value=manager):
        w=ui.window=ui.Window()
        w.setAttribute(ui.Qt.WA_DontShowOnScreen)
        if small: w.resize(970,650)
        w.show()
        for page in ['Library','Profiles','Settings']+(['Config0','Config1'] if populated else []):
            if page.startswith('Config'):
                files=[manager.game/'BepInEx/config'/n for n in ['example.cfg','other.cfg']]
                w.edit(files[int(page[-1])],files,'demo')
            else:
                w.draw(page)
            for _ in range(4):
                app.processEvents()
            expected=w.grab().toImage().convertToFormat(QImage.Format_RGB32)
            actual=QImage(str(root/'.build'/(page+'.png'))).convertToFormat(QImage.Format_RGB32)
            if expected!=actual:
                expected.save(f'.build/ref-{page}.png')
                actual.save(f'.build/rust-{page}.png')
                print(page, 'differs',populated,flush=True)
                yield page
        w.close()


def main():
    app=ui.QApplication([])
    app.setStyle('Fusion')
    app.setStyleSheet(ui.STYLE)
    Path('.build').mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir='.build') as folder:
        root=Path(folder).resolve()
        name = 'BeastManager.exe' if os.name == 'nt' else 'BeastManager'
        binary = Path(sys.argv[1]) if len(sys.argv)>1 else Path('target/release') / name
        if os.name == 'nt' and binary.parent.name == '_internal':
            shutil.copytree(binary.parent, root / '_internal')
        else:
            shutil.copy2(binary, root / name)
        m=ui.Manager(root/'data')
        m.game=root/'game'
        m.game.mkdir()
        (m.game/'ChainedBeasts.exe').touch()
        m.s['game']=str(m.game)
        m.save()
        failed=[p for small in (False,True) for p in compare(app,root,m,False,small)]
        m.active.append(m.add(package('demo',configs=['example.cfg','other.cfg'])))
        m.add(package('offline',scope='host',description='A local package.'))
        m.s['profiles']['Solo']=['offline']
        m.save()
        cfg=Path('MODDING.md').read_text().split('```ini\n')[1].split('```')[0]
        for name,data in [('example.cfg',cfg),('other.cfg','[General]\nA=2\n'),('BepInEx.cfg','')]:
            ui.atomic(m.game/'BepInEx/config'/name,data.encode())
        failed.extend(p for small in (False,True) for p in compare(app,root,m,True,small))
        assert not failed,failed
    print('16 identical renders across Python and the standalone binary')


if __name__=='__main__':
    main()
