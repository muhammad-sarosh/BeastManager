"""Offline release checks. All writes stay below .build."""
import json
import tempfile
import time
from pathlib import Path
from threading import Event
from unittest.mock import patch

import manager as ui
import engine as e


def check_release():
    for tag,preview,expected in [('v1.0.1',False,'1.0.1'),('v2.0.0',True,None),
                                 ('v1.0.0',False,None),('v0.9.9',False,None)]:
        payload=dict(tag_name=tag,prerelease=preview,assets=[dict(name=f'BeastManager-{tag[1:]}-Windows.zip')])
        with patch.object(e,'APP_VERSION','1.0.0'), patch.object(e,'download',return_value=json.dumps(payload)):
            assert e.latest_manager()==expected
    with patch.object(e,'download',return_value='{"tag_name":"v99.0.0","assets":[]}'):
        try: e.latest_manager()
        except ValueError: pass
        else: raise AssertionError('Advertised a release without an installer')


def check_rollback(root):
    m=e.Manager(root/'sandbox')
    m.game=root/'game'
    m.s['game']=str(m.game)
    m.save()
    first,second='BepInEx/plugins/a.dll','BepInEx/plugins/b.dll'
    old=m.blob(b'old')
    new=m.blob(b'new')
    with patch.object(m,'guard'):
        m.commit({first:old,second:old})
        undo=m.base/'undo.json'
        prior=undo.read_bytes()
        write=m.write

        def simulate_lock(changes):
            if second in changes: raise PermissionError('Locked file')
            write(changes)

        with patch.object(m,'write',side_effect=simulate_lock):
            try: m.commit({first:new,second:new})
            except PermissionError: pass
            else: raise AssertionError('Lock not detected')
        assert m.snapshot([first,second])=={first:old,second:old}
        assert undo.read_bytes()==prior
        with patch.object(m,'save',side_effect=OSError('Write failed')):
            try: m.commit({first:new})
            except OSError: pass
            else: raise AssertionError('State save failure not detected')
        assert m.path(first).read_bytes()==b'old' and undo.read_bytes()==prior
        try: m.commit({first:new},observed={first:new})
        except ValueError: pass
        else: raise AssertionError('Overwrote a concurrent edit')
        m.restore()
        assert not m.path(first).exists() and not m.path(second).exists()


def check_updates(root):
    app=ui.QApplication([])
    m=e.Manager(root/'offline')
    with patch.object(ui,'Manager',return_value=m):
        w=ui.window=ui.Window()
        w.setAttribute(ui.Qt.WA_DontShowOnScreen)
        w.show()
        with patch.object(ui,'latest_manager',return_value='9.0.0'):
            w.updates(True)
            deadline=time.monotonic()+5
            while w.busy and time.monotonic()<deadline:
                app.processEvents()
                time.sleep(.01)
            assert not w.busy and w.manager_update=='9.0.0'
            action=next(b for b in w.centralWidget().findChildren(ui.QPushButton) if 'Update to v9' in b.text())
            with patch.object(ui.QMessageBox,'question',return_value=ui.QMessageBox.Yes), patch.object(w,'background') as bg, patch.object(ui.self_update,'prepare') as prepare:
                action.click()
                bg.call_args.args[0]()
                assert prepare.call_args.args[0]=='9.0.0'
                w.progress=None
        gate=Event()
        w.background(lambda:gate.wait(5),lambda _:None,True)
        assert w.close()
        gate.set()
        w.worker.join(2)
        assert w.callback is None


if __name__=='__main__':
    with tempfile.TemporaryDirectory(dir=e.ROOT/'.build') as tmp:
        check_release()
        check_rollback(Path(tmp))
        check_updates(Path(tmp))
    print('Release selection, rollback, concurrent edits, update notice and close passed')
