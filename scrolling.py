"""Shared spacing and mouse-wheel button autoscroll for Qt scroll areas."""
from PySide6.QtCore import QObject, QEvent, QTimer, Qt
from PySide6.QtGui import QCursor
from PySide6.QtWidgets import QApplication, QAbstractScrollArea, QWidget
from shiboken6 import isValid


def space_scrollbar(area, layout):
    bar = area.verticalScrollBar()
    def sync(*_):
        margins = layout.contentsMargins()
        layout.setContentsMargins(margins.left(), margins.top(),
                                  12 if bar.maximum() > bar.minimum() else 0,
                                  margins.bottom())
    bar.rangeChanged.connect(sync)
    sync()


class AutoScroll(QObject):
    def __init__(self, app):
        super().__init__(app)
        self.area = None
        self.timer = QTimer(self)
        self.timer.timeout.connect(self.tick)
        app.installEventFilter(self)

    def stop(self):
        self.timer.stop()
        self.area = None
        QApplication.restoreOverrideCursor()

    def tick(self):
        if not isValid(self.area) or not self.area.isVisible():
            self.stop()
            return
        delta = QCursor.pos() - self.anchor
        for bar, distance in ((self.area.verticalScrollBar(), delta.y()),
                              (self.area.horizontalScrollBar(), delta.x())):
            if abs(distance) > 6:
                self.dragged = True
                speed = min(75, 1 + (abs(distance)-6)//7)
                bar.setValue(bar.value() + (speed if distance > 0 else -speed))

    def eventFilter(self, obj, event):
        kind = event.type()
        if self.area is not None:
            if kind in (QEvent.ApplicationDeactivate, QEvent.Wheel, QEvent.KeyPress,
                        QEvent.MouseButtonPress) or (obj is self.area and kind == QEvent.Hide):
                self.stop()
                return kind in (QEvent.MouseButtonPress, QEvent.KeyPress)
            if kind == QEvent.MouseButtonRelease and event.button() == Qt.MiddleButton:
                if self.dragged:
                    self.stop()
                return True
        elif kind == QEvent.MouseButtonPress and event.button() == Qt.MiddleButton:
            while isinstance(obj, QWidget):
                if isinstance(obj, QAbstractScrollArea) and (
                        obj.verticalScrollBar().maximum() or obj.horizontalScrollBar().maximum()):
                    self.area = obj
                    self.anchor = event.globalPosition().toPoint()
                    self.dragged = False
                    QApplication.setOverrideCursor(Qt.SizeAllCursor)
                    self.timer.start(16)
                    return True
                obj = obj.parentWidget()
        return False
