"""Run the profile dialogs against two isolated installations."""
import os
os.environ['QT_QPA_PLATFORM']='offscreen'
from unittest.mock import patch,Mock
from PySide6.QtTest import QTest
from PySide6.QtCore import QTimer
import manager as ui
from test_sharing import Sharing
from engine import Manager

app=ui.QApplication([])
app.setStyle('Fusion')
app.setStyleSheet(ui.STYLE)
case=Sharing()
case.setUp()
case.sender.save()
bundle=case.root/'bundle.zip'
actions=[]
failures=[]
original=ui.QDialog.exec

def interact(dialog):
    def answer():
        try:
            action=actions.pop(0)
            toggle=dialog.findChild(ui.QCheckBox)
            if toggle:
                if action=='Save profile':
                    toggle.setChecked(True)
                else:
                    assert toggle.isChecked()
            if action=='Add matching ZIPs':
                assert dialog.findChild(ui.QComboBox).currentText().startswith('Pending')
            next(b for b in dialog.findChildren(ui.QPushButton) if b.text()==action).click()
        except Exception as exc:
            failures.append(exc)
            dialog.reject()
    QTimer.singleShot(20,answer)
    return original(dialog)


def wait(w):
    for _ in range(500):
        if not w.busy: break
        QTest.qWait(10)
    assert not w.busy and not actions and not failures,(actions,failures)


try:
    with patch.object(ui,'Manager',side_effect=lambda:Manager(base)), \
         patch.object(ui.QDialog,'exec',interact), \
         patch.object(ui.QMessageBox,'warning',side_effect=lambda *a:failures.append(a[2])), \
         patch.object(ui.QFileDialog,'getSaveFileName',return_value=(str(bundle),'')) as save, \
         patch.object(ui.QFileDialog,'getOpenFileName',return_value=(str(bundle),'')), \
         patch.object(ui.sharing,'exact',return_value=case.remote) as download:
        base=case.sender.base
        w=ui.window=ui.Window()
        w.draw('Profiles')
        actions.extend(['Check downloads','Save profile'])
        w.export()
        wait(w)
        assert save.call_count==1 and bundle.exists()
        with ui.zipfile.ZipFile(bundle) as z:
            assert set(z.namelist())=={'profile.json','mod-offline-1.0.0.zip'}
        for mode in ('picker','zip','drop','broken'):
            base=case.manager(mode).base
            w.draw()
            actions.append('Start import')
            download.reset_mock()
            if mode=='broken':
                download.side_effect=OSError('No longer available')
            if mode=='picker':
                w.loadprofile(False)
            elif mode=='drop':
                event=Mock()
                event.mimeData.return_value.urls.return_value=[ui.QUrl.fromLocalFile(str(bundle))]
                w.dragEnterEvent(event)
                event.acceptProposedAction.assert_called_once()
                w.dropEvent(event)
            else:
                w.import_paths([bundle])
            wait(w)
            assert download.call_count==1 and download.call_args.args[1]=='demo'
            if mode=='broken':
                job=next(ui.sharing.pending(w.m))
                assert w.m.active==[] and ui.sharing.missing(w.m,job)==['demo']
                single=case.root/'demo.zip'
                single.write_bytes(case.remote)
                actions.extend(['Add matching ZIPs','Import & activate'])
                w.import_paths([single])
                wait(w)
            assert w.m.active==['demo','offline'] and not list(ui.sharing.pending(w.m))
            assert (w.m.game/case.cfg).read_bytes()==(case.sender.game/case.cfg).read_bytes()
        print('Single-file export, picker, ZIP import, drop, broken link recovery and settings passed')
finally:
    case.doCleanups()
