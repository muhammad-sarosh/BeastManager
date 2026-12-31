from engine import *
import self_update
from scrolling import AutoScroll, space_scrollbar
from config_page import ConfigPage
from PySide6.QtWidgets import (QApplication,QMainWindow,QWidget,QLabel,QPushButton,QVBoxLayout,QHBoxLayout,QFrame,QComboBox,QLineEdit,QScrollArea,QMessageBox,QInputDialog,QFileDialog,QDialog,QPlainTextEdit)
from PySide6.QtGui import QPainter,QColor,QPolygon,QLinearGradient,QIcon,QPixmap,QDesktopServices,QPen
from PySide6.QtCore import Qt,QPoint,QUrl,QTimer
from threading import Thread
import random

from PySide6.QtWidgets import QMenu
from PySide6.QtCore import QSize
from PySide6.QtSvg import QSvgRenderer

def brand_icon():
    return QIcon(str(Path(__file__).resolve().parent/'assets'/'beastmanager.ico'))

def glyph(key,color='#decde9',size=20):
    paths={
        'Library':'<path d="M3 4h4v16H3z M10 4v16 M14 5l4-1 4 15-4 1z"/>',
        'Profiles':'<circle cx="9" cy="8" r="3.5"/><path d="M2 20v-1q0-5 7-5t7 5v1 M16 5q6 3 0 6 M18 14q4 1 4 6"/>',
        'Settings':'<path d="M3 6h6m4 0h8M3 12h11m4 0h3M3 18h3m4 0h11"/><circle cx="11" cy="6" r="2"/><circle cx="16" cy="12" r="2"/><circle cx="8" cy="18" r="2"/>',
        'down':'<path d="M6 9l6 6 6-6"/>',
        'layers':'<path d="M3 7l9-5 9 5-9 5z M3 12l9 5 9-5 M3 17l9 5 9-5"/>',
        'mod':'<path d="M3 7l9-5 9 5v10l-9 5-9-5z M3 7l9 5 9-5 M12 12v10"/>'
    }
    svg=f'<svg viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg" fill="none" stroke="{color}" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">{paths.get(key,paths["mod"])}</svg>'
    pix=QPixmap(size*2,size*2)
    pix.fill(Qt.transparent)
    painter=QPainter(pix)
    QSvgRenderer(svg.encode()).render(painter)
    painter.end()
    pix.setDevicePixelRatio(2)
    return pix

class ProfileButton(QPushButton):
    def paintEvent(self,event):
        super().paintEvent(event)
        painter=QPainter(self)
        painter.setPen(QColor('#f6f2fa'))
        painter.drawText(self.rect().adjusted(14,0,-36,0),Qt.AlignLeft|Qt.AlignVCenter,self.fontMetrics().elidedText(self.accessibleName(),Qt.ElideRight,134))
        painter.drawPixmap(self.width()-30,(self.height()-16)//2,glyph('down',size=16))
        painter.end()

STYLE="""
QPushButton#profile {text-align:left;padding:9px 36px 9px 14px}
QPushButton#profile::menu-indicator {image:none;width:0px}
QMenu {background:#282533;border:1px solid #514661;padding:5px}
QMenu::item {padding:9px 12px;border-radius:5px}
QMenu::item:selected {background:#493958;color:#ffdcac}

QWidget {background:#131219;color:#f6f2fa;font: 14px 'Segoe UI';}
QFrame#rail {background:#1b1924;border-right:1px solid #302d3c}
QLabel {background:transparent}
QPushButton,QComboBox,QLineEdit,QPlainTextEdit {background:#282533;padding:9px 14px;border:1px solid #3b3649;border-radius:7px}
QPushButton:hover,QComboBox:hover {background:#393348;border-color:#89769e}
QPushButton#nav {text-align:left;background:transparent;border:none;color:#bbb4c9;padding:12px}
QPushButton#nav:hover,QPushButton#selected {text-align:left;background:#393047;color:#f3ceff;border:none;padding:12px}
QPushButton#primary {background:#ffc171;color:#291925;font-weight:700;border:none;padding:12px 19px}
QPushButton#primary:hover {background:#ffda97}
QPushButton#on {background:#233731;color:#86e5bd;border:1px solid #355548}
QPushButton:disabled {color:#888295}
QFrame#card {background:#201e29;border:1px solid #34303f;border-radius:12px}
QFrame#card:hover {border-color:#554964}
QScrollArea {border:none}
QScrollBar:vertical {width:8px;background:transparent}
QScrollBar::handle:vertical {background:#494356;border-radius:4px;min-height:26px}
QScrollBar::add-line:vertical,QScrollBar::sub-line:vertical {height:0}
"""
def label(t,size=14,color='#f6f2fa',bold=False):
    w=QLabel()
    w.setTextFormat(Qt.PlainText)
    w.setText(str(t))
    w.setStyleSheet(f'color:{color};font-size:{size}px;font-weight:{700 if bold else 400}')
    return w
def btn(t,f,style=''):
    w=QPushButton(t)
    w.setObjectName(style)
    w.setCursor(Qt.PointingHandCursor)
    w.clicked.connect(lambda: window.run(f))
    return w
def row(layout,*widgets):
    h=QHBoxLayout()
    h.setSpacing(10)
    for w in widgets:
        if w is None: h.addStretch()
        else: h.addWidget(w)
    layout.addLayout(h)
    return h
def box(w,x,y,gap=12):
    l=QVBoxLayout(w)
    l.setContentsMargins(x,y,x,y)
    l.setSpacing(gap)
    return l
def ask(t):
    return QMessageBox.question(window,'Chained Beasts',t)==QMessageBox.Yes

class Banner(QFrame):
    def paintEvent(self,e):
        p=QPainter(self)
        p.setRenderHint(QPainter.Antialiasing)
        w,h=self.width(),self.height()
        c=QColor
        g=QLinearGradient(0,0,w,h)
        for a,b in [(0,'#342642'),(.53,'#673859'),(.8,'#ca6472'),(1,'#754064')]: g.setColorAt(a,c(b))
        p.setPen(Qt.NoPen)
        p.setBrush(g)
        from PySide6.QtGui import QPainterPath
        clip=QPainterPath()
        clip.addRoundedRect(self.rect().toRectF(),14,14)
        p.setClipPath(clip)
        p.drawRect(self.rect())
        rng=random.Random(25)
        p.setBrush(c('#ffdbac'))
        for _ in range(65): p.drawEllipse(QPoint(rng.randrange(18,w-16),rng.randrange(8,h-12)),1,1)
        x=int(w*.79)
        for r,col in [(84,'#20ffd394'),(68,'#33ffcc86'),(55,'#ffca81')]:
            p.setBrush(c(col))
            p.drawEllipse(QPoint(x,86),r,r)
        for j,col in enumerate(['#994959','#653453','#422941','#291e35']):
            p.setBrush(c(col))
            pts=[QPoint(0,h)]
            for i in range(33):
                y=90+j*23+rng.randrange(-28,23)+int(22*(1-abs(i-24)/8))
                pts.append(QPoint(w*i//32,min(h,y+max(0,17-i)*7)))
            p.drawPolygon(QPolygon(pts+[QPoint(w,h)]))
        p.end()

class Worker(Thread):
    """Run blocking work without touching widgets."""
    def __init__(self,fn):
        super().__init__(daemon=True)
        self.fn=fn
        self.value=self.error=None

    def run(self):
        try: self.value=self.fn()
        except Exception as exc: self.error=str(exc)

class Window(QMainWindow):
    def __init__(self):
        super().__init__()
        self.setWindowTitle('BeastManager — Chained Beasts')
        self.resize(1140,740)
        self.setMinimumSize(970,650)
        self.page='Library'
        self.available={}
        self.manager_update=None
        self.setAcceptDrops(True)
        self.busy=False
        self.draw()
    def run(self,f):
        try: f()
        except Exception as e:
            QMessageBox.warning(self,'Could not complete action',str(e))
            self.draw()
    def background(self,fn,callback,automatic=False):
        self.busy=True
        if not automatic: self.centralWidget().setEnabled(False)
        self.setWindowTitle('BeastManager — Checking releases…')
        self.worker=Worker(fn)
        self.callback=callback
        self.worker.start()
        QTimer.singleShot(80,self.finished)
    progress=None
    deploying=False
    def finished(self):
        if self.progress:
            self.upgrade_button.setText(self.progress)
        if self.callback is None: return
        if self.deploying or self.worker.is_alive():
            QTimer.singleShot(80,self.finished)
            return
        if self.progress:
            self.progress=None
            self.upgrade_button.setText('Update to v'+self.manager_update)
        value,error=self.worker.value,self.worker.error
        self.worker=None
        self.busy=False
        self.centralWidget().setEnabled(True)
        self.setWindowTitle('BeastManager — Chained Beasts')
        if error: QMessageBox.warning(self,'Updates',error)
        else: self.run(lambda:self.callback(value))
    def closeEvent(self,e):
        if self.progress or self.deploying:
            e.ignore()
            return
        if isinstance(self.centralWidget(),ConfigPage) and not self.centralWidget().can_leave():
            e.ignore()
            return
        # Workers never install anything themselves. Drop pending callbacks on exit.
        self.callback=None
        e.accept()
    def draw(self,page=None):
        self.setAcceptDrops(True)
        if page: self.page=page
        self.m=m=Manager()
        root=QWidget()
        self.setCentralWidget(root)
        h=QHBoxLayout(root)
        h.setContentsMargins(0,0,0,0)
        h.setSpacing(0)
        rail=QFrame()
        rail.setObjectName('rail')
        rail.setFixedWidth(224)
        h.addWidget(rail)
        a=box(rail,18,28,6)
        a.addWidget(label('  BEASTMANAGER',18,'#ffc781',True))
        a.addWidget(label('   C H A I N E D   B E A S T S',11,'#c6b5d4',True))
        a.addSpacing(35)
        a.addWidget(label('   ACTIVE PROFILE',11,'#aba1ba',True))
        combo=ProfileButton()
        combo.setObjectName('profile')
        combo.setFixedSize(188,42)
        combo.setAccessibleName(m.s['current'])
        combo.setToolTip(m.s['current'])
        menu=QMenu(combo)
        menu.setFixedWidth(188)
        for name in m.s['profiles']:
            action=menu.addAction(menu.fontMetrics().elidedText(name,Qt.ElideRight,142).replace('&','&&'))
            action.triggered.connect(lambda checked=False,k=name:self.run(lambda:self.switch(k)) if k!=m.s['current'] else None)
            if name==m.s['current']: menu.setDefaultAction(action)
        combo.setMenu(menu)
        a.addWidget(combo)
        a.addSpacing(23)
        for k in ['Library','Profiles','Settings']:
            nav=btn('   '+k,lambda k=k:self.draw(k),'selected' if k==self.page else 'nav')
            nav.setIcon(QIcon(glyph(k)))
            nav.setIconSize(QSize(20,20))
            a.addWidget(nav)
        a.addStretch()
        ok=(m.game/'ChainedBeasts.exe').exists()
        if self.manager_update:
            self.upgrade_button=btn('Update to v'+self.manager_update,self.upgrade,'primary')
            a.addWidget(self.upgrade_button)
            a.addSpacing(6)
        a.addWidget(label('  ●   '+('Game detected' if ok else 'Select game folder'),13,'#8ee0bc' if ok else '#ffc781'))
        a.addWidget(label('  BeastManager v'+APP_VERSION,12,'#a69db6'))
        main=QWidget()
        h.addWidget(main,1)
        l=box(main,32,28,20)
        row(l,label(self.page,30,bold=True),None,btn('Check updates',self.updates),btn('+  Import ZIP',self.manual))
        if self.page=='Library':
            banner=Banner()
            banner.setFixedHeight(178)
            b=box(banner,26,20,5)
            b.addWidget(label('S T E A M     /     '+m.s['current'].upper(),11,'#ffdbab',True))
            b.addWidget(label('Chained Beasts',30,bold=True))
            b.addSpacing(8)
            launch=btn('Launch modded',lambda:self.launch(True),'primary')
            vanilla=btn('Play vanilla',lambda:self.launch(False))
            for control in (launch,vanilla): control.setFixedSize(166,44)
            row(b,launch,vanilla,None)
            l.addWidget(banner)
            search=QLineEdit()
            search.setPlaceholderText('Search mods…')
            search.setFixedWidth(215)
            direct=[k for k,r in self.releases().items() if r['url']]
            self.count=label(f'{len(m.active)} enabled',18,bold=True)
            heading=row(l,self.count,None,search)
            if len(direct)>1: heading.addWidget(btn('Update all',lambda:self.update(direct)))
        scroll=QScrollArea()
        scroll.setWidgetResizable(True)
        body=QWidget()
        scroll.setWidget(body)
        l.addWidget(scroll)
        self.list=box(body,0,0)
        space_scrollbar(scroll,self.list)
        if self.page=='Library':
            items=m.s['mods']
            cards=[(v['name'].lower(),self.card(k,v)) for k,v in items.items()]
            search.textChanged.connect(lambda text:[w.setVisible(text.lower() in n) for n,w in cards])
            if not cards:
                self.list.addWidget(label('Your library is empty. Drop a mod ZIP here or import one from disk.',16))
                row(self.list,btn('Import ZIP',self.manual,'primary'),None)
        elif self.page=='Profiles': self.profiles()
        else: self.settings()
        self.list.addStretch()
    def card(self,k,v):
        frame=QFrame()
        frame.setObjectName('card')
        l=box(frame,20,16,9)
        active=k in self.m.active
        release=self.releases().get(k)
        badge=label('')
        image=QPixmap()
        if v.get('iconHash'): image.loadFromData(self.m.read(v['iconHash']),'PNG')
        badge.setPixmap(glyph('mod',size=28) if image.isNull() else image.scaled(46,46,Qt.KeepAspectRatio,Qt.SmoothTransformation))
        badge.setAlignment(Qt.AlignCenter)
        badge.setFixedSize(55,55)
        badge.setStyleSheet('background:#393048;border-radius:12px')
        r=row(l,badge)
        col=QVBoxLayout()
        r.addLayout(col,1)
        heading=row(col,label(v['name'],17,bold=True),label('v'+v['version'],13,'#b5a9c6'),None)
        sub=label(v.get('description',k),13,'#c3bbcf')
        sub.setWordWrap(True)
        col.addWidget(sub)
        paths=[self.m.path('BepInEx/config/'+safe(cfg)) for cfg in v.get('configs',[])]
        paths=[p for p in paths if p.is_file()]
        if paths:
            r.addWidget(btn('Configure',lambda:self.edit(paths[0],paths,v['name'])))
        toggle=btn('✓  Enabled' if active else 'Disabled',lambda:self.toggle(k,toggle),'on' if active else '')
        toggle.setFixedWidth(104)
        r.addWidget(toggle)
        r.addWidget(btn('Remove',lambda:self.remove(k)))
        u=source(v)
        scope={'local':'Local only','everyone':'All players need this version','host':'Host only'}[v['scope']]
        foot=row(l,label(scope,12,'#ccabdf'),None)
        if u:
            link=btn({'github':'GitHub','gitlab':'GitLab','custom':'Update feed','nexus':'Nexus Mods'}[u['provider']]+' ↗',lambda:QDesktopServices.openUrl(QUrl(homepage(u))))
            link.setToolTip(homepage(u))
            link.setStyleSheet('color:#d0b6eb;background:transparent;border:none;padding:3px;font-size:12px')
            foot.addWidget(link)
        else: foot.addWidget(label('Local ZIP',12,'#baaaca'))
        if release:
            action=btn(('Update to v' if release['url'] else 'View v')+release['version'],
                       lambda:self.update([k]) if release['url'] else link.click(),'primary')
            action.setStyleSheet('padding:4px 9px;font-size:12px;border-radius:6px')
            heading.insertWidget(2,action)
        self.list.addWidget(frame)
        return frame
    def apply(self,approved=None):
        extra={}
        if self.m.active and not (self.m.game/'BepInEx/core/BepInEx.Core.dll').exists():
            check(ask('Install the bundled BepInEx 6 loader with these mods?'),'Installation cancelled.')
            extra=self.m.framework()
        self.m.apply(extra=extra,approved=approved)
        self.draw()
    def confirm_replace(self,mod,conflicts,origin):
        dialog=QMessageBox(self)
        dialog.setWindowTitle('Existing installation detected')
        dialog.setIcon(QMessageBox.Warning)
        dialog.setTextFormat(Qt.PlainText)
        dialog.setText(f"Back up existing files and install {mod['name']} {mod['version']}?")
        paths='\n'.join(list(conflicts)[:3])
        if len(conflicts)>3: paths+=f'\n… and {len(conflicts)-3} more'
        dialog.setInformativeText(f"These files differ from the ZIP and are outside BeastManager’s control:\n\n{paths}\n\nA verified copy will be saved in data/backups before replacement.\nUpdate source: {origin}\nOnly install trusted packages.")
        dialog.setDetailedText('\n'.join(conflicts))
        replace=dialog.addButton('Back up and replace',QMessageBox.AcceptRole)
        cancel=dialog.addButton(QMessageBox.Cancel)
        dialog.setDefaultButton(cancel)
        dialog.setEscapeButton(cancel)
        dialog.exec()
        return dialog.clickedButton()==replace

    def import_zip(self,p):
        check(p.stat().st_size<160_000_000,'Package too large')
        b=p.read_bytes()
        v,files=unpack(b)
        k=v['id']
        old=self.m.s['mods'].get(k)
        same,conflicts=self.m.inspect_import(files)
        action='Replace across all profiles' if old else ('Manage existing installation' if same else 'Install and enable')
        origin=homepage(source(v)) or 'Local ZIP'
        prompt=f"{action} — {v['name']} {v['version']}?\n\nUpdates: {origin}\n\nOnly install trusted plugins. They run with your account permissions."
        if old:
            before,after=version(old['version']),version(v['version'])
            action='Update' if after>before else ('Downgrade' if after<before else 'Replace')
            prompt=f"{action} {v['name']} across all profiles?\\n\\n{old['version']} → {v['version']}\\nUpdates: {origin}\\n\\nOnly import trusted packages."
        if old and source(old)!=source(v): prompt+='\n\nThe update source will change.'
        if old: conflicts={}
        if conflicts:
            if not self.confirm_replace(v,conflicts,origin): return
        elif not ask(prompt): return
        self.m.add(b)
        if not old: self.m.active.append(k)
        self.apply(conflicts)
    def manual(self):
        p=QFileDialog.getOpenFileName(self,'Import mod',str(ROOT),'Mod packages (*.zip)')[0]
        if p: self.import_zip(Path(p))
    def dragEnterEvent(self,e):
        urls=e.mimeData().urls()
        if not self.busy and not self.deploying and len(urls)==1 and urls[0].isLocalFile() and urls[0].toLocalFile().lower().endswith('.zip'):
            e.acceptProposedAction()
    def dropEvent(self,e):
        if not self.busy and not self.deploying:
            self.run(lambda:self.import_zip(Path(e.mimeData().urls()[0].toLocalFile())))
    def releases(self):
        return {k:r for k,r in self.available.items() if k in self.m.s['mods']
                and self.m.s['mods'][k]['version']==r['previous'] and source(self.m.s['mods'][k])==r['source']}
    def update(self,keys):
        if self.busy: return
        releases=[self.releases()[k] for k in keys if self.releases()[k]['url']]
        if not releases: return
        details='\n'.join(r['id']+' → '+r['version']+'   ('+urlsplit(r['url']).hostname+')' for r in releases)
        if not ask('Update across all profiles?\n\n'+details): return
        def install(batch):
            self.m=Manager()
            for r,b in batch:
                check(self.releases().get(r['id'])==r,'Library changed. Check updates again.')
                self.m.add(b,r)
            self.apply()
        self.background(lambda:[(r,retrieve(r)) for r in releases],install)
    def upgrade(self):
        if self.busy: return
        v=self.manager_update
        if QMessageBox.question(self,'Update BeastManager',
                f'Download and install BeastManager v{v}? BeastManager will restart automatically. Your mods and profiles will stay in place.')!=QMessageBox.Yes:
            return
        self.progress='Connecting…'
        def report(text):
            self.progress=text
        def restart(exe):
            if APPIMAGE:
                self_update.install_image(exe,lock)
            else:
                self_update.launch(exe,'--finish-update',Path(sys.executable).name)
            self.close()
        self.background(lambda:self_update.prepare(v,report),restart)
        self.setWindowTitle('BeastManager — Updating…')

    def updates(self,automatic=False):
        if self.busy: return
        mods=list(self.m.s['mods'].values())
        def fetch():
            result,errors={},[]
            manager=None
            try: manager=latest_manager()
            except Exception as e: errors.append('BeastManager — '+str(e))
            for v in mods:
                try:
                    if source(v):
                        item=latest(v)
                        if item: result[v['id']]=item
                except Exception as e: errors.append(v['name']+' — '+str(e))
            return result,errors,manager
        def show(pair):
            previous=self.available
            self.available,errors,manager=pair
            changed=self.manager_update!=manager
            self.manager_update=manager
            if not isinstance(self.centralWidget(),ConfigPage) and (changed or (self.page=='Library' and previous!=self.available)): self.draw()
            if not automatic:
                status=f'BeastManager v{manager} available' if manager else f'Installed BeastManager v{APP_VERSION}'
                QMessageBox.information(self,'Updates','\n'.join([status,f'Mod updates available: {len(self.releases())}']+errors))
        self.background(fetch,show,automatic)
    def launch(self,mode):
        if not mode:
            if (self.m.game/'doorstop_config.ini').exists(): self.m.apply(True)
            else: self.m.guard()
            vanilla()
            return
        if not (self.m.game/'doorstop_config.ini').exists():
            if not ask('Install BepInEx before launch?'): return
            self.m.apply(True,extra=self.m.framework())
        else: self.m.apply(True)
        check(QDesktopServices.openUrl(QUrl('steam://rungameid/3569420')),'Steam could not open.')
    def toggle(self,k,button):
        if self.deploying: return
        m=self.m
        enable=k not in m.active
        loader=enable and not (m.game/'BepInEx/core/BepInEx.Core.dll').exists()
        self.deploying=True
        if loader and not ask('Install the bundled BepInEx 6 loader with these mods?'):
            self.deploying=False
            return

        def display(on,count):
            button.setText('✓  Enabled' if on else 'Disabled')
            button.setObjectName('on' if on else '')
            button.style().unpolish(button)
            button.style().polish(button)
            self.count.setText(f'{count} enabled')

        self.centralWidget().setEnabled(False)
        display(enable,len(m.active)+(1 if enable else -1))
        self.setWindowTitle('BeastManager — Applying changes…')
        def deploy():
            if enable: m.active.append(k)
            else: m.active.remove(k)
            m.apply(extra=m.framework() if loader else {})
        job=Worker(deploy)
        def complete():
            if job.is_alive():
                QTimer.singleShot(30,complete)
                return
            self.setWindowTitle('BeastManager — Chained Beasts')
            self.centralWidget().setEnabled(True)
            if job.error is not None:
                self.m=Manager()
                display(k in self.m.active,len(self.m.active))
                QMessageBox.warning(self,'Could not change mod',job.error)
            self.deploying=False
        job.start()
        QTimer.singleShot(30,complete)
    def remove(self,k):
        if ask('Remove '+k+' from every profile? Configuration and backup files will remain.'):
            for a in self.m.s['profiles'].values():
                if k in a: a.remove(k)
            del self.m.s['mods'][k]
            self.apply()
    def switch(self,k):
        check(k in self.m.s['profiles'],'Unknown profile')
        if k==self.m.s['current']: return
        self.m.s['current']=k
        self.apply()

    def panel(self):
        frame=QFrame()
        frame.setObjectName('card')
        self.list.addWidget(frame)
        return box(frame,18,14,11)

    def divider(self,l):
        line=QFrame()
        line.setFixedHeight(1)
        line.setStyleSheet('background:#393444')
        l.addWidget(line)

    def emblem(self,mod=None,size=32):
        image=QPixmap()
        if mod and mod.get('iconHash'):
            image.loadFromData(self.m.read(mod['iconHash']),'PNG')
        icon=label('')
        icon.setFixedSize(size,size)
        icon.setAlignment(Qt.AlignCenter)
        icon.setStyleSheet('background:#373044;border-radius:7px')
        icon.setPixmap(glyph('mod' if mod else 'Settings',size=size-12) if image.isNull()
                       else image.scaled(size-8,size-8,Qt.KeepAspectRatio,Qt.SmoothTransformation))
        return icon

    def profiles(self):
        l=self.list
        row(l,btn('Duplicate active',self.duplicate),btn('Export',self.export),
            btn('Import profile',lambda:self.loadprofile(False)),btn('Compare party',lambda:self.loadprofile(True)),None)
        t=label('Profiles share installed versions and settings. Unmanaged plugins stay active.',14,'#c3bbcf')
        t.setWordWrap(True)
        l.addWidget(t)
        for k,a in self.m.s['profiles'].items():
            panel=self.panel()
            current=k==self.m.s['current']
            header=row(panel,label(k,18,bold=True))
            if current:
                status=label('Active',13,'#8ae5bd',True)
                status.setStyleSheet(status.styleSheet()+';background:#243933;border-radius:9px;padding:4px 10px')
                header.addWidget(status)
            header.addStretch()
            header.addWidget(label(f"{len(a)} mod"+('' if len(a)==1 else 's'),14,'#c3bbcf'))
            if current:
                header.addWidget(btn('Rename',self.rename))
            else:
                header.addWidget(btn('Delete',lambda k=k:self.delete_profile(k)))
                header.addWidget(btn('Activate',lambda k=k:self.switch(k),'primary'))
            if not a:
                self.divider(panel)
                panel.addWidget(label('No mods enabled',14,'#bcb1cb'))
            for i in a:
                v=self.m.s['mods'][i]
                self.divider(panel)
                row(panel,self.emblem(v),label(v['name'],15,bold=True),None,
                    label('v'+v['version'],14,'#d3bfdc'))

    def rename(self):
        old=self.m.s['current']
        k,ok=QInputDialog.getText(self,'Rename profile','Profile name',text=old)
        if ok and k!=old:
            check(k.strip() and k not in self.m.s['profiles'],'Choose a unique name.')
            self.m.s['profiles'][k]=self.m.s['profiles'].pop(old)
            self.switch(k)
    def delete_profile(self,k):
        if ask('Delete profile '+k+'? Installed mods will remain available.'):
            del self.m.s['profiles'][k]
            self.apply()
    def duplicate(self):
        k,ok=QInputDialog.getText(self,'Duplicate profile','Profile name')
        if ok:
            check(k.strip() and k not in self.m.s['profiles'],'Choose a unique name.')
            self.m.s['profiles'][k]=self.m.active.copy()
            self.switch(k)
    def profile(self):
        return {k:self.m.s['mods'][k]['version'] for k in self.m.active}
    def party(self):
        return {k:v for k,v in self.profile().items() if self.m.s['mods'][k]['scope']=='everyone'}
    def export(self):
        p=QFileDialog.getSaveFileName(self,'Share profile',str(ROOT/'profile.json'),'JSON (*.json)')[0]
        if p: atomic(Path(p),json.dumps(dict(name=self.m.s['current'],mods=self.profile(),party=self.party()),indent=2).encode())
    def loadprofile(self,compare_only):
        p=QFileDialog.getOpenFileName(self,'Open profile',str(ROOT),'JSON (*.json)')[0]
        if not p: return
        v=json.loads(Path(p).read_bytes())
        if compare_only:
            diff=compare(self.party(),v['party'])
            QMessageBox.information(self,'Managed mods • yours / theirs','\n'.join(diff) or 'Required versions match.')
            return
        missing=[k+' '+ver for k,ver in v['mods'].items() if self.m.s['mods'].get(k,{}).get('version')!=ver]
        check(not missing,'Install these versions first:\n'+'\n'.join(missing))
        k,ok=QInputDialog.getText(self,'Import','New profile name',text=str(v['name']))
        if ok:
            check(k.strip() and k not in self.m.s['profiles'],'Choose a unique name.')
            self.m.s['profiles'][k]=list(v['mods'])
            self.switch(k)
    def settings(self):
        l=self.list
        flag=ROOT/'data/no-startup-check'
        def auto():
            if flag.exists(): flag.unlink()
            else: atomic(flag,b'1')
            self.draw()
        row(l,label('Check for updates at startup'),None,btn('Off' if flag.exists() else 'On',auto))
        l.addWidget(label('Game folder',18,bold=True))
        t=label(self.m.s['game'] or 'Game not detected',13,'#bcb1cb')
        t.setWordWrap(True)
        l.addWidget(t)
        row(l,btn('Choose folder',self.choose),btn('Install / repair BepInEx',self.repair),btn('Undo last change',self.undo),None)
        l.addSpacing(14)
        l.addWidget(label('BepInEx configuration',18,bold=True))
        owners={name.lower():v for v in self.m.s['mods'].values() for name in v.get('configs',[])}
        files=sorted((self.m.game/'BepInEx/config').glob('*.cfg'))
        if not files:
            l.addWidget(label('Launch the game with mods enabled to generate configuration files.',14,'#bcb1cb'))
        for p in files:
            owner=owners.get(p.name.lower())
            title=owner['name'] if owner else ('BepInEx' if p.name.lower()=='bepinex.cfg' else p.stem)
            panel=self.panel()
            line=row(panel,self.emblem(owner,42))
            details=QVBoxLayout()
            details.setSpacing(3)
            details.addWidget(label(title,16,bold=True))
            details.addWidget(label(p.name,14,'#c3bbcf'))
            line.addLayout(details,1)
            edit=btn('Edit',lambda p=p,title=title:self.edit(p,title=title))
            edit.setAccessibleName('Edit '+p.name)
            edit.setFixedWidth(78)
            line.addWidget(edit)
        if sys.platform.startswith('linux'):
            l.addSpacing(14)
            l.addWidget(label('Steam Play / Proton',18,bold=True))
            l.addWidget(label('In Steam, open Chained Beasts → Properties → General → Launch Options.',13,'#c3bbcf'))
            option=QLineEdit('WINEDLLOVERRIDES="winhttp.dll=n,b" %command%')
            option.setReadOnly(True)
            option.setAccessibleName('Proton launch options')
            copy=btn('Copy',lambda:QApplication.clipboard().setText(option.text()))
            row(l,option,copy)
    def choose(self):

        p=QFileDialog.getExistingDirectory(self,'Chained Beasts',str(ROOT))
        if p:
            check((Path(p)/'ChainedBeasts.exe').exists(),'Invalid game folder')
            if Path(p).resolve()==self.m.game.resolve(): return
            if self.m.s['owned']:
                if not ask('Disable all managed mods in the current game folder and switch folders? Your existing profiles and configs will be kept. The new folder will start with an empty profile.'): return
                name='New installation'
                while name in self.m.s['profiles']: name+=' +'
                self.m.s['profiles'][name]=[]
                self.m.s['current']=name
                self.m.apply()
            self.m.s['game']=str(Path(p))
            self.m.save()
            self.draw()
    def repair(self):
        if ask('Add missing BepInEx files? Existing configurations will be preserved.'):
            self.m.apply(extra=self.m.framework())
            QMessageBox.information(self,'Loader','BepInEx files checked.')
            self.draw()
    def undo(self):
        if ask('Restore the previous manager state and affected game files?'):
            self.m.restore()
            self.draw()
    def edit(self,p,paths=None,title=None):
        paths=paths or [p]
        try:
            page=ConfigPage(self,paths,title or p.stem,paths.index(p))
        except Exception:
            try:
                page=ConfigPage(self,paths,title or p.stem,paths.index(p),raw_only=True)
            except (OSError,UnicodeError) as exc:
                QMessageBox.warning(self,'Cannot open configuration',str(exc))
                return
        self.setAcceptDrops(False)
        self.setCentralWidget(page)

if __name__=='__main__':
    if sys.platform=='win32':
        import ctypes
        ctypes.windll.shell32.SetCurrentProcessExplicitAppUserModelID('BeastManager.ChainedBeasts')
    app=QApplication([])
    scrolling=AutoScroll(app)
    app.setApplicationName('BeastManager')
    app.setApplicationVersion(APP_VERSION)
    app.setStyle('Fusion')
    app.setStyleSheet(STYLE)
    from PySide6.QtCore import QLockFile
    if len(sys.argv)==3 and sys.argv[1]=='--finish-update':
        try: self_update.finish(sys.argv[2])
        except Exception as exc:
            QMessageBox.warning(None,'BeastManager update failed',str(exc))
            sys.exit(1)
        sys.exit(0)
    lock=QLockFile(str(ROOT/'manager.lock'))
    if not lock.tryLock(0):
        QMessageBox.warning(None,'Chained Beasts','Manager already running or folder is read-only.')
        sys.exit(1)
    app.setWindowIcon(brand_icon())
    window=Window()
    if '--preview' in sys.argv: window.setAttribute(Qt.WA_DontShowOnScreen)
    window.show()
    if APPIMAGE and len(sys.argv)==3 and sys.argv[1]=='--image-updated':
        self_update.image_ready(sys.argv[2])
    if len(sys.argv)==3 and sys.argv[1]=='--updated':
        self_update.ready(sys.argv[2])
    if '--preview' in sys.argv:
        for page in ['Settings','Profiles','Library']: window.draw(page)
        (ROOT/'.build').mkdir(exist_ok=True)
        app.processEvents()
        window.grab().scaledToWidth(900,Qt.SmoothTransformation).save(str(ROOT/'.build/preview.png'))
    else:
        if not (ROOT/'data/no-startup-check').exists(): window.updates(True)
        app.exec()
    lock.unlock()
