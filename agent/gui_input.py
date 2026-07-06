import argparse
import sys
from PyQt5.QtWidgets import (
    QApplication,
    QComboBox,
    QDialog,
    QWidget,
    QLineEdit,
    QVBoxLayout,
    QLabel,
    QPushButton,
    QHBoxLayout,
)
from PyQt5.QtCore import Qt, QTimer
from PyQt5.QtGui import QFont


MONO_FONT = "PxPlus IBM VGA8, Terminus, IBM Plex Mono, DejaVu Sans Mono, monospace"


class ChatInputDialog(QDialog):
    def __init__(self, choose_mode=False, initial_mode="assist"):
        super().__init__()
        self.submitted_text = ""
        self.selected_mode = initial_mode if initial_mode in {"chat", "assist", "act"} else "assist"
        self.choose_mode = choose_mode
        self._drag_position = None
        self.init_ui()
        
    def init_ui(self):
        self.setWindowFlags(Qt.WindowStaysOnTopHint | Qt.Dialog | Qt.FramelessWindowHint)
        self.setAttribute(Qt.WA_TranslucentBackground)
        self.setWindowTitle("Roamer TTY")
        
        layout = QVBoxLayout()
        layout.setContentsMargins(8, 8, 8, 8)
        
        container = QWidget(self)
        container.setObjectName("Container")
        container.setStyleSheet("""
            QWidget#Container {
                background-color: rgba(4, 7, 7, 242);
                border: 1px solid #8affba;
                border-radius: 0px;
            }
            QLabel {
                color: #d6ffdf;
                font-family: %s;
            }
            QLabel#Prompt {
                color: #42d1ff;
                font-size: 14px;
                font-weight: bold;
            }
            QLineEdit {
                background-color: transparent;
                border: 0px;
                border-radius: 0px;
                color: #d6ffdf;
                padding: 5px 2px;
                font-family: %s;
                font-size: 14px;
                selection-background-color: #8affba;
                selection-color: #020504;
            }
            QLineEdit:focus {
                border: 0px;
                background-color: transparent;
            }
            QComboBox {
                background-color: #09100f;
                border: 1px solid #0f5c47;
                border-radius: 0px;
                color: #d6ffdf;
                padding: 4px 8px;
                font-family: %s;
                font-size: 11px;
            }
            QComboBox::drop-down {
                border-left: 1px solid #0f5c47;
                width: 18px;
            }
            QComboBox QAbstractItemView {
                background-color: #050807;
                color: #d6ffdf;
                border: 1px solid #8affba;
                selection-background-color: #0f5c47;
            }
            QPushButton {
                background-color: transparent;
                border: 1px solid #0f5c47;
                border-radius: 0px;
                color: #d6ffdf;
                min-width: 28px;
                padding: 4px 6px;
                font-family: %s;
                font-size: 10px;
                font-weight: bold;
            }
            QPushButton#SendButton {
                border-color: #ffbd40;
            }
            QPushButton#CancelButton {
                border-color: #ff619d;
            }
            QPushButton:hover {
                background-color: #10251f;
            }
            QPushButton:pressed {
                background-color: #8affba;
                color: #020504;
            }
        """ % (MONO_FONT, MONO_FONT, MONO_FONT, MONO_FONT))
        
        container_layout = QVBoxLayout(container)
        container_layout.setContentsMargins(10, 8, 10, 8)
        container_layout.setSpacing(6)

        input_row = QHBoxLayout()
        input_row.setSpacing(6)

        self.label = QLabel(">", container)
        self.label.setObjectName("Prompt")
        self.label.setFont(QFont("DejaVu Sans Mono", 12))
        input_row.addWidget(self.label)

        if self.choose_mode:
            self.mode_combo = QComboBox(container)
            self.mode_combo.addItems(["assist", "chat", "act"])
            self.mode_combo.setCurrentText(self.selected_mode)
            self.mode_combo.setFont(QFont("DejaVu Sans Mono", 9))
            input_row.addWidget(self.mode_combo)
        else:
            self.mode_combo = None
        
        self.entry = QLineEdit(container)
        self.entry.setFont(QFont("DejaVu Sans Mono", 11))
        self.entry.setPlaceholderText("ask roamer")
        self.entry.returnPressed.connect(self.submit)
        input_row.addWidget(self.entry, 1)
        
        self.cancel_button = QPushButton("x", container)
        self.cancel_button.setObjectName("CancelButton")
        self.cancel_button.clicked.connect(self.reject)
        self.send_button = QPushButton(">", container)
        self.send_button.setObjectName("SendButton")
        self.send_button.clicked.connect(self.submit)
        input_row.addWidget(self.cancel_button)
        input_row.addWidget(self.send_button)
        container_layout.addLayout(input_row)
        
        layout.addWidget(container)
        self.setLayout(layout)
        
        self.setFixedSize(520, 58)
        self.center_on_screen()
        
    def center_on_screen(self):
        primary = QApplication.primaryScreen()
        if primary is None:
            return
        screen = primary.geometry()
        size = self.geometry()
        self.move((screen.width() - size.width()) // 2, (screen.height() - size.height()) // 2)
        
    def keyPressEvent(self, event):
        if event.key() == Qt.Key_Escape:
            self.reject()
        else:
            super().keyPressEvent(event)

    def mousePressEvent(self, event):
        if event.button() == Qt.LeftButton:
            self._drag_position = event.globalPos() - self.frameGeometry().topLeft()
            event.accept()
        else:
            super().mousePressEvent(event)

    def mouseMoveEvent(self, event):
        if self._drag_position is not None and event.buttons() & Qt.LeftButton:
            self.move(event.globalPos() - self._drag_position)
            event.accept()
        else:
            super().mouseMoveEvent(event)

    def mouseReleaseEvent(self, event):
        self._drag_position = None
        super().mouseReleaseEvent(event)
            
    def submit(self):
        text = self.entry.text().strip()
        if text:
            self.submitted_text = text
            if self.mode_combo is not None:
                self.selected_mode = self.mode_combo.currentText()
            self.accept()

if __name__ == "__main__":
    parser = argparse.ArgumentParser(description="Roamer prompt input dialog")
    parser.add_argument("--choose-mode", action="store_true", help="Show a run-mode selector and print the selected mode before the query")
    parser.add_argument("--mode", choices=["chat", "assist", "act"], default="assist", help="Initial run mode for --choose-mode")
    args = parser.parse_args()

    app = QApplication(sys.argv)
    dialog = ChatInputDialog(choose_mode=args.choose_mode, initial_mode=args.mode)
    dialog.show()
    QTimer.singleShot(0, dialog.raise_)
    QTimer.singleShot(0, dialog.activateWindow)
    QTimer.singleShot(0, dialog.entry.setFocus)
    result = dialog.exec_()
    if result == QDialog.Accepted and dialog.submitted_text:
        if args.choose_mode:
            print(f"__ROAMER_MODE__={dialog.selected_mode}")
        print(dialog.submitted_text)
    sys.exit(0)
