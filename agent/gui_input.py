import sys
from PyQt5.QtWidgets import QApplication, QDialog, QWidget, QLineEdit, QVBoxLayout, QLabel, QPushButton, QHBoxLayout
from PyQt5.QtCore import Qt, QTimer
from PyQt5.QtGui import QFont

class ChatInputDialog(QDialog):
    def __init__(self):
        super().__init__()
        self.submitted_text = ""
        self.init_ui()
        
    def init_ui(self):
        # Dialog windows receive focus more reliably than frameless tool windows.
        self.setWindowFlags(Qt.WindowStaysOnTopHint | Qt.Dialog)
        self.setAttribute(Qt.WA_TranslucentBackground)
        self.setWindowTitle("Ask Clawd")
        
        # Main layout
        layout = QVBoxLayout()
        layout.setContentsMargins(16, 16, 16, 16)
        
        # Container widget for background styling
        container = QWidget(self)
        container.setObjectName("Container")
        container.setStyleSheet("""
            QWidget#Container {
                background-color: #1a1a24;
                border: 2px solid #82fae0;
                border-radius: 12px;
            }
        """)
        
        container_layout = QVBoxLayout(container)
        container_layout.setSpacing(8)
        
        # Label
        self.label = QLabel("🐾 Ask Clawd anything...", container)
        self.label.setStyleSheet("color: #82fae0; font-weight: bold; font-size: 12px;")
        font = QFont("Sans-Serif", 10)
        self.label.setFont(font)
        container_layout.addWidget(self.label)
        
        # Input Entry
        self.entry = QLineEdit(container)
        self.entry.setStyleSheet("""
            QLineEdit {
                background-color: #252535;
                border: 1px solid #3d3d52;
                border-radius: 6px;
                color: #ffffff;
                padding: 10px;
                font-size: 14px;
            }
            QLineEdit:focus {
                border: 1px solid #82fae0;
            }
        """)
        self.entry.setFont(QFont("Sans-Serif", 11))
        self.entry.setPlaceholderText("Type your message here...")
        self.entry.returnPressed.connect(self.submit)
        container_layout.addWidget(self.entry)
        
        # Bottom tip
        button_row = QHBoxLayout()
        button_row.addStretch(1)
        self.cancel_button = QPushButton("Cancel", container)
        self.cancel_button.clicked.connect(self.reject)
        self.send_button = QPushButton("Send", container)
        self.send_button.clicked.connect(self.submit)
        button_row.addWidget(self.cancel_button)
        button_row.addWidget(self.send_button)
        container_layout.addLayout(button_row)
        
        self.tip = QLabel("Press [Enter] to Send  •  [Esc] to Cancel", container)
        self.tip.setStyleSheet("color: #6a6a8a; font-size: 10px;")
        container_layout.addWidget(self.tip)
        
        layout.addWidget(container)
        self.setLayout(layout)
        
        self.setFixedSize(450, 140)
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
            
    def submit(self):
        text = self.entry.text().strip()
        if text:
            self.submitted_text = text
            self.accept()

if __name__ == "__main__":
    app = QApplication(sys.argv)
    dialog = ChatInputDialog()
    dialog.show()
    QTimer.singleShot(0, dialog.raise_)
    QTimer.singleShot(0, dialog.activateWindow)
    QTimer.singleShot(0, dialog.entry.setFocus)
    result = dialog.exec_()
    if result == QDialog.Accepted and dialog.submitted_text:
        print(dialog.submitted_text)
    sys.exit(0)
