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
