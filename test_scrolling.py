"""Offscreen Qt checks for gaps, click scrolling and drag scrolling."""
from unittest.mock import patch
from PySide6.QtWidgets import QApplication, QScrollArea, QWidget, QVBoxLayout
from PySide6.QtCore import Qt, QPoint
from PySide6.QtTest import QTest
from scrolling import AutoScroll, space_scrollbar

app = QApplication([])
controller = AutoScroll(app)
area = QScrollArea()
area.resize(340, 220)
area.setWidgetResizable(True)
area.setAttribute(Qt.WA_DontShowOnScreen)
body = QWidget()
layout = QVBoxLayout(body)
layout.setContentsMargins(0, 0, 0, 0)
area.setWidget(body)
space_scrollbar(area, layout)
area.show()
app.processEvents()
assert layout.contentsMargins().right() == 0
body.setMinimumHeight(960)
app.processEvents()
assert layout.contentsMargins().right() == 12
QTest.mouseClick(body, Qt.MiddleButton)
assert controller.timer.isActive()
with patch('scrolling.QCursor') as cursor:
    cursor.pos.return_value = controller.anchor + QPoint(0, 80)
    controller.tick()
    assert area.verticalScrollBar().value() > 0
QTest.keyClick(body, Qt.Key_Escape)
assert not controller.timer.isActive()
QTest.mousePress(body, Qt.MiddleButton)
with patch('scrolling.QCursor') as cursor:
    cursor.pos.return_value = controller.anchor - QPoint(0, 80)
    controller.tick()
    assert area.verticalScrollBar().value() == 0
QTest.mouseRelease(body, Qt.MiddleButton)
assert not controller.timer.isActive()
body.setMinimumHeight(0)
app.processEvents()
assert layout.contentsMargins().right() == 0
print('Scrollbar spacing and middle-click modes passed')
