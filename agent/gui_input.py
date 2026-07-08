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
from PyQt5.QtGui import QColor, QFont, QPalette


MONO_FONT = "PxPlus IBM VGA8, Terminus, IBM Plex Mono, DejaVu Sans Mono, monospace"
UI_BG = "rgba(0, 0, 0, 230)"
UI_BG_SOLID = "#000000"
ROAMER_COLOR = "#de886d"
UI_TEXT = "#de886d"
UI_TEXT_MUTED = "rgba(222, 136, 109, 125)"


class ChatInputDialog(QDialog):
    def __init__(self, choose_mode=False, initial_mode="assist", placeholder="ask roamer", password=False):
        super().__init__()
        self.submitted_text = ""
        self.selected_mode = initial_mode if initial_mode in {"chat", "assist", "act"} else "assist"
        self.choose_mode = choose_mode
        self.placeholder = placeholder
        self.password = password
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
                background-color: %s;
                border: 1px solid %s;
                border-radius: 8px;
            }
            QLabel {
                color: %s;
                font-family: %s;
            }
            QLabel#Prompt {
                color: %s;
                font-size: 14px;
                font-weight: bold;
            }
            QLineEdit {
                background-color: transparent;
                border: 0px;
                border-radius: 0px;
                color: %s;
                padding: 5px 2px;
                font-family: %s;
                font-size: 14px;
                selection-background-color: %s;
                selection-color: %s;
            }
            QLineEdit:focus {
                border: 0px;
                background-color: transparent;
            }
            QComboBox {
                background-color: %s;
                border: 1px solid %s;
                border-radius: 5px;
                color: %s;
                padding: 4px 8px;
                font-family: %s;
                font-size: 11px;
            }
            QComboBox::drop-down {
                border-left: 1px solid %s;
                width: 18px;
            }
            QComboBox QAbstractItemView {
                background-color: %s;
                color: %s;
                border: 1px solid %s;
                selection-background-color: %s;
                selection-color: %s;
            }
            QPushButton {
                background-color: %s;
                border: 1px solid %s;
                border-radius: 5px;
                color: %s;
                min-width: 18px;
                max-width: 24px;
                min-height: 16px;
                max-height: 16px;
                padding: 0px;
                font-family: %s;
                font-size: 10px;
                font-weight: bold;
            }
            QPushButton#SendButton {
                min-width: 24px;
                max-width: 24px;
            }
            QPushButton#CancelButton {
                min-width: 18px;
                max-width: 18px;
            }
            QPushButton:hover {
                background-color: rgba(222, 136, 109, 34);
            }
            QPushButton:pressed {
                background-color: %s;
                color: %s;
            }
        """ % (
            UI_BG,
            ROAMER_COLOR,
            UI_TEXT,
            MONO_FONT,
            ROAMER_COLOR,
            UI_TEXT,
            MONO_FONT,
            ROAMER_COLOR,
            UI_BG_SOLID,
            UI_BG_SOLID,
            ROAMER_COLOR,
            UI_TEXT,
            MONO_FONT,
            ROAMER_COLOR,
            UI_BG_SOLID,
            UI_TEXT,
            ROAMER_COLOR,
            ROAMER_COLOR,
            UI_BG_SOLID,
            UI_BG_SOLID,
            ROAMER_COLOR,
            UI_TEXT,
            MONO_FONT,
            ROAMER_COLOR,
            UI_BG_SOLID,
        ))
        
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
        self.entry.setPlaceholderText(self.placeholder)
        if self.password:
            self.entry.setEchoMode(QLineEdit.Password)
        if hasattr(QPalette, "PlaceholderText"):
            entry_palette = self.entry.palette()
            entry_palette.setColor(QPalette.PlaceholderText, QColor(222, 136, 109, 125))
            self.entry.setPalette(entry_palette)
        self.entry.returnPressed.connect(self.submit)
        input_row.addWidget(self.entry, 1)
        
        self.cancel_button = QPushButton("X", container)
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
    parser.add_argument("--placeholder", default="ask roamer", help="Placeholder text for the input field")
    parser.add_argument("--password", action="store_true", help="Hide typed input")
    args = parser.parse_args()

    app = QApplication(sys.argv)
    dialog = ChatInputDialog(
        choose_mode=args.choose_mode,
        initial_mode=args.mode,
        placeholder=args.placeholder,
        password=args.password,
    )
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
