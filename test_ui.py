import manager as ui
from unittest.mock import patch,Mock
from pathlib import Path
import tempfile

app=ui.QApplication([])
app.setStyle('Fusion')
app.setStyleSheet(ui.STYLE)
w=ui.window=ui.Window()
w.setAttribute(ui.Qt.WA_DontShowOnScreen)
w.show()
app.processEvents()
button=w.findChild(ui.ProfileButton)
assert button.menu().actions()
assert button.menu().width()==button.width()
assert w.findChild(ui.QFrame,'rail').height()==w.centralWidget().height()
sizes=[b.size() for b in w.findChildren(ui.QPushButton) if b.text() in ('Launch modded','Play vanilla')]
assert len(sizes)==2 and sizes[0]==sizes[1]
ui.window=w
for platform in ('win32','linux'):
    with patch.object(ui.sys,'platform',platform):
        w.draw('Settings')
    fields=[f for f in w.centralWidget().findChildren(ui.QLineEdit) if f.accessibleName()=='Proton launch options']
    assert len(fields)==int(platform=='linux')
    if fields:
        assert fields[0].isReadOnly()
        copy=next(b for b in w.centralWidget().findChildren(ui.QPushButton) if b.text()=='Copy')
        with patch.object(ui,'QApplication') as qt:
            copy.click()
            qt.clipboard().setText.assert_called_once_with('WINEDLLOVERRIDES="winhttp.dll=n,b" %command%')
with tempfile.TemporaryDirectory(dir=ui.ROOT/'.build') as temp:
    p=Path(temp)
    (p/'doorstop_config.ini').touch()
    (p/'ChainedBeasts.exe').touch()
    w.m=Mock(game=p)
    with patch.object(ui,'ask',return_value=True), patch.object(ui,'QDesktopServices') as desktop, patch.object(ui.subprocess,'Popen') as run:
        for mode in [True,False]:
            w.launch(mode)
            w.m.apply.assert_called_with(True)
            assert desktop.openUrl.call_args.args[0].toString()=='steam://rungameid/3569420'
        assert run.call_args.args[0][-4:]==['-applaunch','3569420','--doorstop-enabled','false']
        desktop.openUrl.assert_called_once()
    w.m.reset_mock()
    w.m.game=ui.ROOT
    w.m.s={'owned':{'a':'b'},'profiles':{'Default':['a']},'current':'Default'}
    with patch.object(ui.QFileDialog,'getExistingDirectory',return_value=str(p)),patch.object(ui,'ask',side_effect=[False,True]),patch.object(w,'draw'):
        w.choose()
        w.m.apply.assert_not_called()
        w.choose()
        w.m.apply.assert_called_once()
        assert w.m.s['profiles']['Default']==['a'] and not w.m.s['profiles'][w.m.s['current']]
print('UI geometry, Steam URLs, folder change and config checks passed')
# Exercise real deployment in a disposable folder, bypassing only the game build check.
with tempfile.TemporaryDirectory(dir=ui.ROOT/'.build') as temp:
    root=Path(temp)
    state=root/'data'
    create=ui.Manager
    m=create(state)
    m.s['game']=str(root)
    m.save()
    for file in ('BepInEx/core/BepInEx.Core.dll','doorstop_config.ini'):
        ui.atomic(root/file,b'enabled = true')
    package=root/'mod.zip'
    plugin='BepInEx/plugins/demo.dll'
    def write_package(ver,updates=None):
        meta=dict(format=1,id='demo',name='Demo',gameBuild=27542405,scope='local',version=ver)
        if updates: meta['updates']=updates
        with ui.zipfile.ZipFile(package,'w') as z:
            z.writestr('mod.json',ui.json.dumps(meta))
            z.writestr(plugin,ver)
    with patch.object(create,'guard'),patch.object(ui,'Manager',side_effect=lambda:create(state)),patch.object(ui,'ask',return_value=True) as ask:
        w.draw('Profiles')
        write_package('1.0.0')
        w.import_zip(package)
        with patch.object(ui.QInputDialog,'getText',return_value=('Solo',True)):
            w.duplicate()
        assert w.m.s['current']=='Solo'
        w.draw('Library')
        toggle=next(b for b in w.centralWidget().findChildren(ui.QPushButton) if 'Enabled' in b.text())
        toggle.click()
        assert w.deploying and toggle.text()=='Disabled' and w.count.text()=='0 enabled'
        from PySide6.QtTest import QTest
        while w.deploying: QTest.qWait(10)
        with patch.object(w.m,'apply',side_effect=ValueError('Game open')), patch.object(ui.QMessageBox,'warning') as warning:
            toggle.click()
            assert 'Enabled' in toggle.text() and w.count.text()=='1 enabled'
            assert not w.close()
            while w.deploying: QTest.qWait(10)
            assert warning.called and toggle.text()=='Disabled' and w.count.text()=='0 enabled'
        w.draw('Profiles')
        assert not (root/plugin).exists()
        assert all(b.text()!='Active' for b in w.centralWidget().findChildren(ui.QPushButton))
        next(b for b in w.centralWidget().findChildren(ui.QPushButton) if b.text()=='Activate').click()
        assert w.m.s['current']=='Default' and (root/plugin).exists()
        with patch.object(ui.QInputDialog,'getText',return_value=('Party',True)):
            w.rename()
        assert w.m.s['current']=='Party'
        write_package('1.1.0')
        w.import_zip(package)
        assert (root/plugin).read_bytes()==b'1.1.0'
        nexus=dict(provider='nexus',game='example',modId=12)
        write_package('1.2.0',nexus)
        w.import_zip(package)
        assert 'source will change' in ask.call_args.args[0]
        assert (root/plugin).read_bytes()==b'1.2.0'
        assert ui.source(w.m.s['mods']['demo'])==nexus
        assert w.m.s['profiles']=={'Solo':[],'Party':['demo']}
        profile=root/'party.json'
        profile.write_text(ui.json.dumps(dict(name='Shared',mods=w.profile())))
        with patch.object(ui.QFileDialog,'getOpenFileName',return_value=(str(profile),'')),patch.object(ui.QInputDialog,'getText',return_value=('Shared',True)):
            w.loadprofile(False)
        assert w.m.s['current']=='Shared'
print('Profile actions, local updates and Nexus source adoption passed')
from PySide6.QtCore import QTimer
with tempfile.TemporaryDirectory(dir=ui.ROOT/'.build') as temp:
    root=Path(temp)
    state=root/'data'
    m=create(state)
    m.s['game']=str(root)
    m.save()
    for file in ('BepInEx/core/BepInEx.Core.dll','doorstop_config.ini'):
        ui.atomic(root/file,b'enabled = true')
    package=root/'mod.zip'
    write_package('2.0.0')
    ui.atomic(root/plugin,b'original')
    with patch.object(create,'guard'),patch.object(ui,'Manager',side_effect=lambda:create(state)):
        w.draw('Library')
        def choose(replace):
            dialog=app.activeModalWidget()
            cancel=dialog.button(ui.QMessageBox.Cancel)
            assert dialog.defaultButton()==cancel
            assert plugin in dialog.informativeText()
            if replace:
                next(b for b in dialog.buttons() if b.text()=='Back up and replace').click()
            else: cancel.click()
        QTimer.singleShot(50,lambda:choose(False))
        w.import_zip(package)
        assert (root/plugin).read_bytes()==b'original' and not w.m.active
        assert not (state/'backups').exists()
        QTimer.singleShot(50,lambda:choose(True))
        w.import_zip(package)
        assert (root/plugin).read_bytes()==b'2.0.0' and w.m.active==['demo']
        with ui.zipfile.ZipFile(next((state/'backups').glob('*.zip'))) as z:
            assert z.read(plugin)==b'original'
        w.m.restore()
        assert (root/plugin).read_bytes()==b'original' and not w.m.active
        w.draw()
        def changed(*args):
            (root/plugin).write_bytes(b'changed')
            return True
        with patch.object(w,'confirm_replace',side_effect=changed):
            try: w.import_zip(package)
            except ValueError as e: assert 'changed since confirmation' in str(e)
            else: raise AssertionError('Replaced changed file')
        assert (root/plugin).read_bytes()==b'changed'
print('Cancel, approved replacement, ZIP backup, undo and file change protection passed')
