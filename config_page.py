"""Full-window configuration workspace. State is local until Save succeeds."""
from PySide6.QtCore import Qt, Signal
from PySide6.QtGui import QColor, QPainter, QKeySequence, QShortcut
from PySide6.QtWidgets import (
    QWidget, QPushButton, QVBoxLayout, QHBoxLayout, QFrame, QLabel, QLineEdit,
    QMenu, QScrollArea, QPlainTextEdit, QMessageBox, QSlider, QCheckBox, QDialog,
    QAbstractButton
)
from config_format import Config, INTS
from engine import sha


def text(value,size=14,color='#f6f2fa',bold=False,wrap=False):
    label=QLabel()
    label.setTextFormat(Qt.PlainText)
    label.setText(value)
    label.setWordWrap(wrap)
    label.setStyleSheet(f'font-size:{size}px;color:{color};font-weight:{700 if bold else 400}')
    return label


def button(title,action,style=''):
    b=QPushButton(title)
    b.setObjectName(style)
    b.setCursor(Qt.PointingHandCursor)
    b.clicked.connect(lambda:action())
    return b


def layout(parent,margin=0,gap=10,horizontal=False):
    l=(QHBoxLayout if horizontal else QVBoxLayout)(parent)
    l.setContentsMargins(margin,margin,margin,margin)
    l.setSpacing(gap)
    return l


def row(parent):
    h=QHBoxLayout()
    h.setSpacing(10)
    parent.addLayout(h)
    return h


def scroller(parent):
    scroll=QScrollArea()
    scroll.setWidgetResizable(True)
    body=QWidget()
    body.setObjectName('scrollBody')
    body.setStyleSheet('QWidget#scrollBody {background:transparent}')
    scroll.setWidget(body)
    parent.addWidget(scroll,1)
    contents=layout(body,0,10)
    from scrolling import space_scrollbar
    space_scrollbar(scroll,contents)
    contents.scroll=scroll
    return contents


class Switch(QAbstractButton):
    def __init__(self):
        super().__init__()
        self.setFixedSize(54,32)
        self.setCheckable(True)
        self.setCursor(Qt.PointingHandCursor)
        self.setFocusPolicy(Qt.StrongFocus)

    def paintEvent(self,event):
        on=self.isChecked()
        p=QPainter(self)
        p.setRenderHint(QPainter.Antialiasing)
        p.setPen(QColor('#ffcc82') if self.hasFocus() else Qt.NoPen)
        p.setBrush(QColor('#89e1bb' if on else '#514c60'))
        p.drawRoundedRect(2,2,50,28,14,14)
        p.setPen(Qt.NoPen)
        p.setBrush(QColor('#16372c' if on else '#e4dced'))
        p.drawEllipse(28 if on else 6,6,20,20)
        p.end()


class Setting(QFrame):
    changed=Signal()
    def __init__(self,f):
        super().__init__()
        self.field=f
        self.setObjectName('card')
        self.value=f.value
        self.error=''
        self.search=' '.join((f.section,f.key,f.title,f.description,*f.choices)).casefold()
        l=layout(self,18,9)
        h=row(l)
        title=text(f.title,16,bold=True,wrap=True)
        title.setToolTip(f.key)
        h.addWidget(title,1)
        self.reset=button('Reset',lambda:self.set_value(f.default),'subtle')
        if f.default is not None:
            self.reset.setToolTip('Default: '+(f.default or '(empty)'))
            h.addWidget(self.reset)
        self.slider=None
        if f.flags:
            self.checks=[]
            for start in range(0,len(f.choices),3):
                line=row(l)
                for option in f.choices[start:start+3]:
                    check=QCheckBox(option.replace('&','&&'))
                    check.toggled.connect(self.flags_changed)
                    self.checks.append(check)
                    line.addWidget(check,1)
            self.control=self.checks[0]
        elif f.choices:
            self.control=QPushButton()
            self.control.setFixedWidth(220)
            self.control.setCursor(Qt.PointingHandCursor)
            menu=QMenu(self.control)
            menu.setMinimumWidth(220)
            for option in f.choices:
                menu.addAction(option.replace('&','&&')).triggered.connect(
                    lambda checked=False,v=option:self.set_value(v))
            self.control.setMenu(menu)
            h.addWidget(self.control)
        elif f.kind=='Boolean':
            self.control=Switch()
            self.control.toggled.connect(lambda state:self.update_value('true' if state else 'false'))
            h.addWidget(self.control)
        else:
            self.control=QLineEdit()
            self.control.setMaxLength(max(32767,len(f.value),len(f.default or '')))
            self.control.textChanged.connect(self.update_value)
            if f.kind=='String':
                l.addWidget(self.control)
            else:
                if f.limits and f.kind in INTS and all(abs(int(n))<2**30 for n in f.limits):
                    self.slider=QSlider(Qt.Horizontal)
                    self.slider.setRange(*map(int,f.limits))
                    self.slider.setFixedWidth(155)
                    self.slider.valueChanged.connect(lambda n:self.control.setText(str(n)))
                    h.addWidget(self.slider)
                self.control.setFixedWidth(128)
                h.addWidget(self.control)
        if not f.flags: self.control.setAccessibleName(f.title)
        if f.description: l.addWidget(text(f.description,14,'#cec6dc',wrap=True))
        details=[]
        if f.limits: details.append('Range  '+f.limits[0]+' – '+f.limits[1])
        if f.default is not None: details.append('Default  '+(f.default or '(empty)'))
        if details: l.addWidget(text('     ·     '.join(details),13,'#afa1c4',wrap=True))
        self.warning=text('',13,'#ffac98',wrap=True)
        l.addWidget(self.warning)
        self.set_value(f.value)

    def flags_changed(self):
        sender=self.sender()
        if sender.isChecked():
            special={'None','All'}
            selected=self.field.choices[self.checks.index(sender)]
            for option,box in zip(self.field.choices,self.checks):
                if box is not sender and (selected in special or option in special):
                    box.blockSignals(True)
                    box.setChecked(False)
                    box.blockSignals(False)
        values=[v for v,c in zip(self.field.choices,self.checks) if c.isChecked()]
        self.update_value(', '.join(values))

    def set_value(self,value):
        f=self.field
        if f.flags:
            for option,c in zip(f.choices,self.checks):
                c.blockSignals(True)
                c.setChecked(option in [v.strip() for v in value.split(',')])
                c.blockSignals(False)
        elif f.choices:
            self.control.setText(self.control.fontMetrics().elidedText(value,Qt.ElideRight,166).replace('&','&&'))
            self.control.setToolTip(value)
        elif f.kind=='Boolean':
            self.control.setChecked(value.lower()=='true')
        else:
            self.control.setText(value)
        self.update_value(value)

    def update_value(self,value):
        self.value=value
        self.error=''
        try:
            self.field.validate(value)
            if self.slider is not None:
                self.slider.blockSignals(True)
                self.slider.setValue(int(value))
                self.slider.blockSignals(False)
        except ValueError as exc:
            self.error=str(exc)
        self.warning.setText(self.error)
        self.warning.setVisible(bool(self.error))
        self.reset.setEnabled(value!=self.field.default)
        self.changed.emit()


class ConfigPage(QWidget):
    def __init__(self,window,paths,title,index=0,raw_only=False):
        super().__init__()
        self.window=window
        self.paths=paths
        self.index=index
        self.title=title
        self.path=paths[index]
        checked=window.m.path(self.path.relative_to(window.m.game).as_posix())
        self.original=checked.read_bytes()
        self.config=Config(self.original,raw_only=raw_only)
        self.dirty=False
        self.section=None
        self.cards=[]
        self.groups={}
        self.raw=None
        self.setStyleSheet("""
            QPushButton#subtle {color:#d7bce8;background:transparent;border:none;padding:6px 9px}
            QPushButton#subtle:hover {background:#392e49}
            QPushButton#subtle:disabled {color:#9389a1}
            QPushButton#primary:disabled {background:#3a3444;color:#bab2c8}
            QCheckBox {background:transparent;spacing:8px}
            QCheckBox::indicator {width:17px;height:17px;border:1px solid #807491;border-radius:4px}
            QCheckBox::indicator:checked {background:#94e4bf;border:3px solid #436f61;width:13px;height:13px}
            QLineEdit:focus,QPlainTextEdit:focus {border:1px solid #ffc171}
            QPlainTextEdit {font:14px Consolas}
            QSlider {background:transparent}
            QSlider::groove:horizontal {height:5px;background:#554c64}
            QSlider::sub-page:horizontal {background:#f7bd77}
            QSlider::handle:horizontal {background:#ffcd91;width:15px;margin:-5px 0;border-radius:7px}
        """)
        outer=layout(self,0,0,True)
        rail=QFrame()
        rail.setObjectName('rail')
        rail.setFixedWidth(224)
        outer.addWidget(rail)
        left=layout(rail,18,14)
        left.addWidget(button('←  '+window.page,self.back,'nav'))
        left.addSpacing(10)
        left.addWidget(text('CONFIGURATION',11,'#ffc781',True))
        if len(paths)>1:
            files=QPushButton()
            files.setText(files.fontMetrics().elidedText(self.path.name,Qt.ElideMiddle,140))
            files.setToolTip(self.path.name)
            menu=QMenu(files)
            for i,path in enumerate(paths):
                menu.addAction(path.name).triggered.connect(lambda checked=False,i=i:self.open_file(i))
            files.setMenu(menu)
            left.addWidget(files)
        self.navigation=scroller(left)
        self.navigation.scroll.viewport().setObjectName("railViewport")
        self.navigation.scroll.setStyleSheet("QScrollArea, QWidget#railViewport, QWidget#scrollBody {background:#1b1924}")
        left.addWidget(text('Shared by all profiles',13,'#bcb1cb'))
        main=QWidget()
        outer.addWidget(main,1)
        l=layout(main,28,14)
        header=row(l)
        header.addWidget(text(title,26,bold=True,wrap=True),1)
        if self.config.fields:
            header.addWidget(button('Edit as text',self.edit_text))
        l.addWidget(text(self.path.name,13,'#c2b5ce',wrap=True))
        if self.config.fields:
            self.search=QLineEdit()
            self.search.setPlaceholderText('Search settings and descriptions…')
            self.search.setClearButtonEnabled(True)
            l.addWidget(self.search)
            if self.config.skipped:
                l.addWidget(text('Some entries need text mode. They will be preserved when you save.',13,'#ffd296',wrap=True))
            self.body=scroller(l)
            for f in self.config.fields:
                if f.section not in self.groups:
                    heading=text(f.section,16,'#ffcc8a',True)
                    self.groups[f.section]=heading
                    self.body.addWidget(heading)
                card=Setting(f)
                card.changed.connect(self.refresh)
                self.body.addWidget(card)
                self.cards.append(card)
            self.empty=text('No matching settings. Try another search or section.',14,'#bfafcf')
            self.body.addWidget(self.empty)
            self.body.addStretch()
            self.links={}
            for section in [None,*self.groups]:
                name=section or 'All settings'
                b=button('',lambda s=section:self.filter(s),'nav')
                b.setText(b.fontMetrics().elidedText(name,Qt.ElideRight,150).replace('&','&&'))
                b.setToolTip(name)
                self.links[section]=b
                self.navigation.addWidget(b)
            self.search.textChanged.connect(lambda:self.filter(self.section))
            self.filter(None)
            QShortcut(QKeySequence.Find,self,activated=self.search.setFocus)
        else:
            self.navigation.addWidget(text('Text editor',15,bold=True))
            l.addWidget(text('This file opened in text mode. Review changes before saving.',14,'#ffcf96',wrap=True))
            self.raw=QPlainTextEdit(self.config.text)
            self.raw.textChanged.connect(self.refresh)
            l.addWidget(self.raw,1)
        self.navigation.addStretch()
        footer=row(l)
        self.status=text('',13,'#c6bcd5',wrap=True)
        footer.addWidget(self.status,1)
        footer.addWidget(button('Cancel',self.back))
        self.save_button=button('Save changes',self.save,'primary')
        footer.addWidget(self.save_button)
        QShortcut(QKeySequence.Save,self,activated=self.save)
        self.refresh()

    def filter(self,section):
        self.section=section
        query=self.search.text().casefold().strip()
        shown=set()
        for c in self.cards:
            show=(not section or section==c.field.section) and query in c.search
            c.setVisible(show)
            if show: shown.add(c.field.section)
        for name,heading in self.groups.items(): heading.setVisible(name in shown)
        for name,b in self.links.items():
            b.setObjectName('selected' if name==section else 'nav')
            b.style().unpolish(b)
            b.style().polish(b)
        self.empty.setVisible(not shown)
        self.body.scroll.verticalScrollBar().setValue(0)

    def changes(self):
        return {c.field.index:c.value for c in self.cards if c.field.value!=c.value}

    def refresh(self):
        invalid=next((c for c in self.cards if c.error),None)
        n=len(self.changes())
        self.dirty=bool(n) if self.raw is None else self.raw.document().isModified()
        self.save_button.setEnabled(self.dirty and not invalid)
        if invalid: message='Check '+invalid.field.section+' / '+invalid.field.key
        elif self.dirty: message='Unsaved changes' if self.raw else f'{n} unsaved change'+('s' if n!=1 else '')
        else: message='Close Chained Beasts before saving.'
        self.status.setText(message)

    def can_leave(self):
        return not self.dirty or QMessageBox.question(self,'Unsaved changes','Discard your unsaved changes?',
            QMessageBox.Discard|QMessageBox.Cancel,QMessageBox.Cancel)==QMessageBox.Discard

    def back(self):
        if self.can_leave(): self.window.draw()

    def open_file(self,index):
        if index!=self.index and self.can_leave():
            self.window.edit(self.paths[index],self.paths,self.title)

    def commit(self,raw):
        try:
            m=self.window.m
            name=self.path.relative_to(m.game).as_posix()
            m.commit({name:m.blob(raw)},observed={name:sha(self.original)})
        except Exception as exc:
            QMessageBox.warning(self,'Could not save settings',str(exc))
            return False
        return True

    def save(self):
        if not self.save_button.isEnabled(): return
        raw=self.config.raw_edit(self.raw.toPlainText()) if self.raw else self.config.render(self.changes())
        if self.commit(raw): self.window.draw()

    def edit_text(self):
        if any(c.error for c in self.cards):
            QMessageBox.warning(self,'Check settings','Correct invalid values before switching to text mode.')
            return
        draft=self.config.render(self.changes())
        dialog=QDialog(self)
        dialog.setWindowTitle(self.path.name)
        dialog.resize(780,540)
        l=layout(dialog,18)
        l.addWidget(text('Raw text edits bypass field validation. Cancel to return to your draft.',13,'#ffcf96'))
        editor=QPlainTextEdit(draft.decode('utf-8-sig'))
        l.addWidget(editor)
        def save():
            raw=self.config.raw_edit(editor.toPlainText())
            if raw==self.original or self.commit(raw): dialog.accept()
        bar=row(l)
        bar.addStretch()
        bar.addWidget(button('Cancel',dialog.reject))
        bar.addWidget(button('Save changes',save,'primary'))
        if dialog.exec(): self.window.draw()
