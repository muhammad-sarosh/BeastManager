"""Exercise the actual settings UI against disposable configuration files."""
from pathlib import Path
import tempfile
from unittest.mock import patch
import codecs

import manager as ui
from config_format import Config
from config_page import ConfigPage, Switch
from PySide6.QtCore import QTimer
from PySide6.QtWidgets import QPlainTextEdit


def main():
    app=ui.QApplication([])
    app.setStyle('Fusion')
    app.setStyleSheet(ui.STYLE)
    example=Path('MODDING.md').read_text(encoding='utf8').split('```ini\n')[1].split('```')[0]
    unknown='\n# Setting type: CustomVector\nPoint = 1:2\n'
    original=codecs.BOM_UTF8+(example+unknown).replace('\n','\r\n').encode()
    cfg=Config(original)
    assert len(cfg.fields)==5 and cfg.skipped==1 and cfg.render({})==original
    assert not Config(original+b'Point = 3:4').fields
    assert not Config(b'[A]\nPlain = 1\n').fields
    assert not Config(b'[A]\n# Setting type: Int32\nBad = nope\n').fields
    for kind,bad in [('UInt16','-1'),('Int32','2147483648'),('Double','nan'),('Single','1,5')]:
        parsed=Config(f'[A]\n# Setting type: {kind}\nK = 2'.encode())
        try: parsed.render({2:bad})
        except ValueError: pass
        else: raise AssertionError(kind)
    with tempfile.TemporaryDirectory(dir=ui.ROOT/'.build') as temp:
        root=Path(temp)
        m=ui.Manager(root/'state')
        m.game=root/'game'
        m.s['game']=str(m.game)
        folder=m.game/'BepInEx/config'
        folder.mkdir(parents=True)
        p=folder/'example.cfg'
        p.write_bytes(original)
        q=folder/'plain.cfg'
        q.write_bytes(b'[Custom]\r\nsetting = text\r\n')
        m.s['mods']['demo']=dict(name='Lobby Tools',version='1.0.0',scope='local',configs=[p.name,q.name],files={})
        m.save()
        with patch.object(ui,'Manager',return_value=m),patch.object(m,'guard'):
            w=ui.window=ui.Window()
            w.setAttribute(ui.Qt.WA_DontShowOnScreen)
            w.show()
            def click(widget,name):
                next(b for b in widget.findChildren(ui.QPushButton) if b.text()==name).click()
            click(w.centralWidget(),'Configure')
            app.processEvents()
            page=w.centralWidget()
            assert isinstance(page,ConfigPage) and len(page.paths)==2
            toggle,choice,num,entry,flags=page.cards
            assert isinstance(toggle.control,Switch) and toggle.control.isChecked()
            toggle.control.click()
            assert page.dirty and page.save_button.isEnabled()
            toggle.reset.click()
            assert not page.dirty
            toggle.control.click()
            choice.control.menu().actions()[1].trigger()
            num.control.setText('101')
            assert num.error and not page.save_button.isEnabled()
            num.slider.setValue(43)
            assert not num.error and num.value=='43'
            entry.control.setText('A=B')
            flags.checks[2].click()
            page.search.setText('party list')
            assert not choice.isHidden() and num.isHidden()
            page.links['Labels'].click()
            assert choice.isHidden()
            page.search.clear()
            assert not entry.isHidden()
            with patch.object(ui.QMessageBox,'question',return_value=ui.QMessageBox.Cancel):
                page.back()
                assert w.centralWidget() is page
                assert not w.close()
            def cancel_raw():
                dialog=app.activeModalWidget()
                assert 'Opacity = 43' in dialog.findChild(QPlainTextEdit).toPlainText()
                dialog.reject()
            QTimer.singleShot(20,cancel_raw)
            page.edit_text()
            assert p.read_bytes()==original
            page.save_button.click()
            expected=original.replace(b'ShowParty = true',b'ShowParty = false').replace(
                b'Anchor = Left',b'Anchor = Right').replace(b'Opacity = 80',b'Opacity = 43').replace(
                b'Heading = Party',b'Heading = A=B').replace(b'Details = Name, Level',b'Details = Name, Level, Score')
            assert p.read_bytes()==expected
            m.restore()
            assert p.read_bytes()==original
            click(w.centralWidget(),'Configure')
            w.centralWidget().open_file(1)
            page=w.centralWidget()
            assert page.raw
            page.raw.selectAll()
            page.raw.insertPlainText('[Custom]\nsetting = new\n')
            page.save_button.click()
            assert q.read_bytes()==b'[Custom]\r\nsetting = new\r\n'
            w.draw('Settings')
            click(w.centralWidget(),'Edit')
            page=w.centralWidget()
            page.cards[0].control.click()
            p.write_bytes(original+b'# other edit')
            with patch.object(ui.QMessageBox,'warning') as warning:
                page.save()
                assert warning.called and w.centralWidget() is page and page.dirty
            assert p.read_bytes()==original+b'# other edit'
            with patch.object(ui.QMessageBox,'question',return_value=ui.QMessageBox.Discard):
                w.close()
    print('Config controls, validation, preservation, fallback, navigation, undo and conflicts passed')


if __name__=='__main__':
    main()
