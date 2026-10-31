#!/usr/bin/env python3
"""
==============================================================================
👑 OP POWER WIDGET — Liquid-Glass Power Control Center (PyQt5/PyQt6)
==============================================================================
Tuned for KDE Plasma 6 Wayland on AMD Ryzen 5 7535HS + NVIDIA RTX 2050.
Features:
  - Frosted translucent glass UI with glowing neon accents
  - System Tray applet with live status and one-click toggle
  - 1-10 Calibrated Power Slider & Quick Presets (Ultra, Eco, Auto, AC Max)
  - Display Refresh Rate Controller (Auto 40Hz <=80%, Force 60Hz, Force 40Hz)
  - Wi-Fi Power Save (Force ON/OFF/Auto) & Wi-Fi Radio Toggle + Idle Suggestion
  - Bluetooth Radio Hardware Cut
  - GPU Process Inspector & One-Click D3cold Cleaner (0.0W Sleep Gate)
  - Real-Time Hardware Telemetry (Battery Discharge, CPU & GPU Watts/Temps)
==============================================================================
"""

import sys
import os
import json
import subprocess
from pathlib import Path

# Dual PyQt6 / PyQt5 Compatibility Layer
try:
    from PyQt6.QtWidgets import (
        QApplication, QWidget, QSystemTrayIcon, QMenu, QSlider, QLineEdit,
        QPushButton, QLabel, QVBoxLayout, QHBoxLayout, QFrame,
        QMessageBox, QGraphicsDropShadowEffect, QScrollArea, QSizePolicy
    )
    from PyQt6.QtCore import Qt, QTimer, QPoint, QObject, pyqtSignal, pyqtSlot, pyqtProperty
    from PyQt6.QtGui import QIcon, QColor, QFont, QCursor, QPixmap, QPainter, QBrush, QPen
    try:
        from PyQt6.QtDBus import QDBusConnection, QDBusInterface
    except ImportError:
        QDBusConnection = None
    QT_VERSION = 6
except ImportError:
    from PyQt5.QtWidgets import (
        QApplication, QWidget, QSystemTrayIcon, QMenu, QSlider, QLineEdit,
        QPushButton, QLabel, QVBoxLayout, QHBoxLayout, QFrame,
        QMessageBox, QGraphicsDropShadowEffect, QScrollArea, QSizePolicy
    )
    from PyQt5.QtCore import Qt, QTimer, QPoint, QObject, pyqtSignal, pyqtSlot, pyqtProperty
    from PyQt5.QtGui import QIcon, QColor, QFont, QCursor, QPixmap, QPainter, QBrush, QPen
    try:
        from PyQt5.QtDBus import QDBusConnection, QDBusInterface
    except ImportError:
        QDBusConnection = None
    QT_VERSION = 5

SCRIPT_DIR = Path(__file__).resolve().parent
POWER_TUNE = SCRIPT_DIR / "power_tune.sh"

def run_cmd(cmd_list):
    """Execute command synchronously and return stdout."""
    try:
        res = subprocess.run(cmd_list, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, timeout=5)
        return res.stdout.strip()
    except Exception:
        return ""

OP_BIN = "/usr/local/bin/op"

def run_sudo_tune(*args):
    """Execute native Rust op backend directly without sudo, falling back to legacy power_tune."""
    if not args:
        return ""
    subcmd = str(args[0])
    if subcmd in ["fan", "power", "display", "gpu", "status", "temp"]:
        cmd = [OP_BIN] + [str(a) for a in args]
        return run_cmd(cmd)
    elif subcmd.isdigit():
        return run_cmd([OP_BIN, "power", subcmd])
    elif subcmd in ["ac", "bat", "auto", "ultra"]:
        return run_cmd([OP_BIN, "power", subcmd])
    elif subcmd == "refresh":
        val = str(args[1]) if len(args) > 1 else "status"
        return run_cmd([OP_BIN, "display", val])
    else:
        cmd = ["sudo", "-n", str(POWER_TUNE)] + list(args)
        return run_cmd(cmd)

class LiquidGlassCard(QFrame):
    def __init__(self, parent=None):
        super().__init__(parent)
        self.setObjectName("liquidCard")
        self.setStyleSheet("""
            #liquidCard {
                background-color: rgba(22, 25, 38, 0.75);
                border: 1px solid rgba(0, 229, 255, 0.18);
                border-radius: 12px;
            }
            QLabel {
                border: none;
                background: transparent;
            }
        """)

class PowerControlWidget(QWidget):
    def __init__(self):
        super().__init__()
        self.pending_fan_pct = None
        self.fan_debounce_timer = QTimer(self)
        self.fan_debounce_timer.setSingleShot(True)
        self.fan_debounce_timer.setInterval(120)
        self.fan_debounce_timer.timeout.connect(self.apply_fan_slider_value)

        self.init_window_flags()
        self.init_ui()
        self.init_tray()
        self.init_timer()
        self.update_telemetry()

    def init_window_flags(self):
        if QT_VERSION == 6:
            self.setWindowFlags(
                Qt.WindowType.FramelessWindowHint |
                Qt.WindowType.WindowStaysOnTopHint
            )
            self.setAttribute(Qt.WidgetAttribute.WA_TranslucentBackground)
        else:
            self.setWindowFlags(
                Qt.FramelessWindowHint |
                Qt.WindowStaysOnTopHint
            )
            self.setAttribute(Qt.WA_TranslucentBackground)

        screen = QApplication.primaryScreen()
        avail_h = screen.availableGeometry().height() if screen else 1080
        win_h = min(890, avail_h - 60)
        self.resize(470, win_h)
        self.center_on_screen()

        # Dragging & Docking mechanics
        self.old_pos = None
        self.is_side_docked = True

    def mousePressEvent(self, event):
        if event.button() == (Qt.MouseButton.LeftButton if QT_VERSION == 6 else Qt.LeftButton):
            wh = self.windowHandle()
            if wh and hasattr(wh, "startSystemMove"):
                wh.startSystemMove()
            else:
                self.old_pos = event.globalPosition().toPoint() if QT_VERSION == 6 else event.globalPos()

    def mouseMoveEvent(self, event):
        if self.old_pos:
            current_pos = event.globalPosition().toPoint() if QT_VERSION == 6 else event.globalPos()
            delta = current_pos - self.old_pos
            self.move(self.pos() + delta)
            self.old_pos = current_pos

    def mouseReleaseEvent(self, event):
        self.old_pos = None

    def center_on_screen(self):
        screen = QApplication.primaryScreen()
        if screen:
            geo = screen.availableGeometry()
            # Position docked flush at top-right side under KDE top panel
            x = geo.right() - self.width() - 14
            y = geo.top() + 42
            self.move(x, y)

    def toggle_dock_position(self):
        screen = QApplication.primaryScreen()
        if not screen: return
        geo = screen.availableGeometry()
        if not self.is_side_docked:
            # Snap flush to the right edge
            self.move(geo.right() - self.width() - 14, geo.top() + 42)
            self.dock_btn.setText("🎯 Center")
            self.is_side_docked = True
        else:
            # Center on screen
            cx = geo.left() + (geo.width() - self.width()) // 2
            cy = geo.top() + (geo.height() - self.height()) // 2
            self.move(cx, cy)
            self.dock_btn.setText("📌 Side")
            self.is_side_docked = False

    def init_ui(self):
        main_layout = QVBoxLayout(self)
        main_layout.setContentsMargins(12, 12, 12, 12)

        # Outer Glass Container
        self.container = QFrame(self)
        self.container.setStyleSheet("""
            QFrame#MainContainer {
                background-color: rgba(14, 16, 24, 0.94);
                border: 1px solid rgba(0, 229, 255, 0.35);
                border-radius: 18px;
            }
        """)
        self.container.setObjectName("MainContainer")
        
        # Subtle Drop Shadow
        shadow = QGraphicsDropShadowEffect(self)
        shadow.setBlurRadius(32)
        shadow.setColor(QColor(0, 229, 255, 60))
        shadow.setOffset(0, 4)
        self.container.setGraphicsEffect(shadow)

        container_layout = QVBoxLayout(self.container)
        container_layout.setContentsMargins(16, 16, 16, 16)
        container_layout.setSpacing(10)

        # 1. Header Bar
        header = QHBoxLayout()
        title_label = QLabel("👑 OP POWER CONTROL", self)
        title_label.setStyleSheet("color: #00e5ff; font-weight: bold; font-size: 14px; letter-spacing: 1px;")

        self.power_src_badge = QLabel("🔌 AC", self)
        self.power_src_badge.setStyleSheet("""
            background-color: rgba(0, 230, 118, 0.15);
            color: #00e676;
            border: 1px solid #00e676;
            border-radius: 10px;
            padding: 3px 8px;
            font-size: 11px;
            font-weight: bold;
        """)

        self.dock_btn = QPushButton("🎯 Center", self)
        self.dock_btn.setFixedHeight(24)
        self.dock_btn.setStyleSheet("""
            QPushButton {
                background-color: rgba(255, 255, 255, 0.08);
                color: #00e5ff;
                border-radius: 12px;
                border: 1px solid rgba(0, 229, 255, 0.25);
                font-size: 10px;
                font-weight: bold;
                padding: 0 8px;
            }
            QPushButton:hover {
                background-color: rgba(0, 229, 255, 0.2);
                color: #ffffff;
            }
        """)
        self.dock_btn.clicked.connect(self.toggle_dock_position)

        close_btn = QPushButton("✕", self)
        close_btn.setFixedSize(24, 24)
        close_btn.setStyleSheet("""
            QPushButton {
                background-color: rgba(255, 255, 255, 0.08);
                color: #8e92a8;
                border-radius: 12px;
                border: none;
                font-weight: bold;
            }
            QPushButton:hover {
                background-color: rgba(255, 23, 68, 0.3);
                color: #ff1744;
            }
        """)
        close_btn.clicked.connect(self.hide)

        header.addWidget(title_label)
        header.addStretch()
        header.addWidget(self.power_src_badge)
        header.addWidget(self.dock_btn)
        header.addWidget(close_btn)
        container_layout.addLayout(header)

        # Scroll Area for Cards Container
        self.scroll_area = QScrollArea(self.container)
        self.scroll_area.setWidgetResizable(True)
        self.scroll_area.setFrameShape(QFrame.Shape.NoFrame if QT_VERSION == 6 else QFrame.NoFrame)
        self.scroll_area.setHorizontalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff if QT_VERSION == 6 else Qt.ScrollBarAlwaysOff)
        self.scroll_area.setStyleSheet("""
            QScrollArea {
                background: transparent;
                border: none;
            }
            QScrollArea > QWidget > QWidget {
                background: transparent;
            }
            QScrollBar:vertical {
                border: none;
                background: rgba(255, 255, 255, 0.04);
                width: 6px;
                margin: 0px;
                border-radius: 3px;
            }
            QScrollBar::handle:vertical {
                background: rgba(0, 229, 255, 0.35);
                min-height: 24px;
                border-radius: 3px;
            }
            QScrollBar::handle:vertical:hover {
                background: rgba(0, 229, 255, 0.7);
            }
            QScrollBar::add-line:vertical, QScrollBar::sub-line:vertical {
                height: 0px;
            }
            QScrollBar::add-page:vertical, QScrollBar::sub-page:vertical {
                background: none;
            }
        """)

        cards_widget = QWidget()
        cards_widget.setObjectName("CardsContainer")
        cards_widget.setStyleSheet("#CardsContainer { background: transparent; }")
        cards_layout = QVBoxLayout(cards_widget)
        cards_layout.setContentsMargins(0, 0, 4, 0)
        cards_layout.setSpacing(10)

        # 2. Live Telemetry Strip
        telemetry_card = LiquidGlassCard(self)
        tele_layout = QHBoxLayout(telemetry_card)
        tele_layout.setContentsMargins(12, 10, 12, 10)

        # CPU Metric
        cpu_box = QVBoxLayout()
        cpu_box.setSpacing(2)
        cpu_title = QLabel("🔥 CPU", self)
        cpu_title.setStyleSheet("color: #8e92a8; font-size: 10px; font-weight: bold;")
        self.cpu_val = QLabel("--°C | -- GHz", self)
        self.cpu_val.setStyleSheet("color: #ffffff; font-size: 11px; font-weight: bold;")
        cpu_box.addWidget(cpu_title)
        cpu_box.addWidget(self.cpu_val)

        # GPU Metric
        gpu_box = QVBoxLayout()
        gpu_box.setSpacing(2)
        gpu_title = QLabel("🎮 NVIDIA RTX", self)
        gpu_title.setStyleSheet("color: #8e92a8; font-size: 10px; font-weight: bold;")
        self.gpu_val = QLabel("-- W (D3)", self)
        self.gpu_val.setStyleSheet("color: #ffffff; font-size: 11px; font-weight: bold;")
        gpu_box.addWidget(gpu_title)
        gpu_box.addWidget(self.gpu_val)

        # Discharge / Battery Metric
        bat_box = QVBoxLayout()
        bat_box.setSpacing(2)
        bat_title = QLabel("🔋 BATTERY", self)
        bat_title.setStyleSheet("color: #8e92a8; font-size: 10px; font-weight: bold;")
        self.bat_val = QLabel("100% (0.0W)", self)
        self.bat_val.setStyleSheet("color: #ffffff; font-size: 11px; font-weight: bold;")
        bat_box.addWidget(bat_title)
        bat_box.addWidget(self.bat_val)

        # Dual Fans Telemetry Metric
        fans_box = QVBoxLayout()
        fans_box.setSpacing(2)
        fans_title = QLabel("🌪️ FANS", self)
        fans_title.setStyleSheet("color: #8e92a8; font-size: 10px; font-weight: bold;")
        self.fans_tele_val = QLabel("0 | 0 RPM", self)
        self.fans_tele_val.setStyleSheet("color: #ffffff; font-size: 11px; font-weight: bold;")
        fans_box.addWidget(fans_title)
        fans_box.addWidget(self.fans_tele_val)

        tele_layout.addLayout(cpu_box)
        tele_layout.addLayout(gpu_box)
        tele_layout.addLayout(bat_box)
        tele_layout.addLayout(fans_box)
        cards_layout.addWidget(telemetry_card)

        # 3. 1–10 Calibrated Power Slider Bar
        dial_card = LiquidGlassCard(self)
        dial_layout = QVBoxLayout(dial_card)
        dial_layout.setContentsMargins(12, 10, 12, 10)
        dial_layout.setSpacing(6)

        dial_header = QHBoxLayout()
        dial_title = QLabel("⚡ POWER SCALING DIAL", self)
        dial_title.setStyleSheet("color: #8e92a8; font-size: 10px; font-weight: bold;")
        
        dial_val_container = QHBoxLayout()
        dial_val_container.setSpacing(4)
        lvl_lbl = QLabel("Level", self)
        lvl_lbl.setStyleSheet("color: #8e92a8; font-size: 11px; font-weight: bold;")

        self.dial_input = QLineEdit("5", self)
        self.dial_input.setFixedWidth(34)
        self.dial_input.setFixedHeight(22)
        self.dial_input.setAlignment(Qt.AlignCenter)
        self.dial_input.setToolTip("Click to type level (1–10) and press Enter")
        self.dial_input.setStyleSheet("""
            QLineEdit {
                background-color: rgba(0, 229, 255, 0.12);
                color: #00e5ff;
                border: 1px solid #00e5ff;
                border-radius: 6px;
                font-size: 11px;
                font-weight: bold;
                padding: 0;
            }
            QLineEdit:focus {
                background-color: rgba(0, 229, 255, 0.28);
                border: 1px solid #ffffff;
                color: #ffffff;
            }
        """)
        self.dial_input.returnPressed.connect(self.on_dial_input_entered)

        self.dial_level_label = QLabel("· Eco (~5.0W)", self)
        self.dial_level_label.setStyleSheet("color: #00e5ff; font-size: 11px; font-weight: bold;")

        dial_val_container.addWidget(lvl_lbl)
        dial_val_container.addWidget(self.dial_input)
        dial_val_container.addWidget(self.dial_level_label)

        dial_header.addWidget(dial_title)
        dial_header.addStretch()
        dial_header.addLayout(dial_val_container)
        dial_layout.addLayout(dial_header)

        # Slider
        if QT_VERSION == 6:
            self.power_slider = QSlider(Qt.Orientation.Horizontal, self)
        else:
            self.power_slider = QSlider(Qt.Horizontal, self)
        self.power_slider.setRange(1, 10)
        self.power_slider.setValue(5)
        self.power_slider.setStyleSheet("""
            QSlider::groove:horizontal {
                height: 6px;
                background: rgba(255, 255, 255, 0.12);
                border-radius: 3px;
            }
            QSlider::sub-page:horizontal {
                background: qlineargradient(x1:0, y1:0, x2:1, y2:0, stop:0 #00e5ff, stop:1 #d500f9);
                border-radius: 3px;
            }
            QSlider::handle:horizontal {
                background: #ffffff;
                border: 2px solid #00e5ff;
                width: 16px;
                margin-top: -5px;
                margin-bottom: -5px;
                border-radius: 8px;
            }
            QSlider::handle:horizontal:hover {
                background: #00e5ff;
                border: 2px solid #ffffff;
            }
        """)
        self.power_slider.valueChanged.connect(self.on_slider_change)
        dial_layout.addWidget(self.power_slider)

        # Graduated Tick Lines Ruler (1 to 10)
        dial_ticks = self.create_tick_bar([(i, str(i)) for i in range(1, 11)], lambda v: self.set_mode(str(v)), "#00e5ff")
        dial_layout.addLayout(dial_ticks)

        # Quick Preset Buttons
        presets_layout = QHBoxLayout()
        presets_layout.setSpacing(6)

        btn_ultra = self.create_pill_btn("⚡ Ultra", "#d500f9", lambda: self.set_mode("ultra"))
        btn_eco = self.create_pill_btn("🍃 Eco (L5)", "#00e676", lambda: self.set_mode("5"))
        btn_auto = self.create_pill_btn("🔄 Auto", "#00e5ff", lambda: self.set_mode("auto"))
        btn_ac = self.create_pill_btn("🔥 AC Max", "#ff1744", lambda: self.set_mode("10"))

        presets_layout.addWidget(btn_ultra)
        presets_layout.addWidget(btn_eco)
        presets_layout.addWidget(btn_auto)
        presets_layout.addWidget(btn_ac)
        dial_layout.addLayout(presets_layout)

        cards_layout.addWidget(dial_card)

        # 4. Dual Active Fan Controller Card
        fan_card = LiquidGlassCard(self)
        fan_layout = QVBoxLayout(fan_card)
        fan_layout.setContentsMargins(12, 10, 12, 10)
        fan_layout.setSpacing(6)

        fan_header = QHBoxLayout()
        fan_title = QLabel("🌪️ DUAL ACTIVE FANS", self)
        fan_title.setStyleSheet("color: #8e92a8; font-size: 10px; font-weight: bold;")

        fan_val_container = QHBoxLayout()
        fan_val_container.setSpacing(4)
        fan_mode_lbl = QLabel("Mode", self)
        fan_mode_lbl.setStyleSheet("color: #8e92a8; font-size: 11px; font-weight: bold;")

        self.fan_input = QLineEdit("Auto", self)
        self.fan_input.setFixedWidth(46)
        self.fan_input.setFixedHeight(22)
        self.fan_input.setAlignment(Qt.AlignCenter)
        self.fan_input.setToolTip("Click to type 'auto', 'silent', 'max', or 0–100% and press Enter")
        self.fan_input.setStyleSheet("""
            QLineEdit {
                background-color: rgba(0, 229, 255, 0.12);
                color: #00e5ff;
                border: 1px solid #00e5ff;
                border-radius: 6px;
                font-size: 11px;
                font-weight: bold;
                padding: 0;
            }
            QLineEdit:focus {
                background-color: rgba(0, 229, 255, 0.28);
                border: 1px solid #ffffff;
                color: #ffffff;
            }
        """)
        self.fan_input.returnPressed.connect(self.on_fan_input_entered)

        self.fan_status_label = QLabel("· Auto (BIOS Curve)", self)
        self.fan_status_label.setStyleSheet("color: #00e5ff; font-size: 11px; font-weight: bold;")

        fan_val_container.addWidget(fan_mode_lbl)
        fan_val_container.addWidget(self.fan_input)
        fan_val_container.addWidget(self.fan_status_label)

        fan_header.addWidget(fan_title)
        fan_header.addStretch()
        fan_header.addLayout(fan_val_container)
        fan_layout.addLayout(fan_header)

        # Dual RPM Badges Strip
        rpm_strip = QHBoxLayout()
        rpm_strip.setSpacing(8)

        self.cpu_fan_badge = QLabel("CPU Fan: 0 RPM", self)
        self.cpu_fan_badge.setStyleSheet("""
            background-color: rgba(255, 255, 255, 0.05);
            color: #00e5ff;
            border: 1px solid rgba(0, 229, 255, 0.25);
            border-radius: 6px;
            padding: 3px 8px;
            font-size: 10px;
            font-weight: bold;
        """)

        self.gpu_fan_badge = QLabel("GPU Fan: 0 RPM", self)
        self.gpu_fan_badge.setStyleSheet("""
            background-color: rgba(255, 255, 255, 0.05);
            color: #00e5ff;
            border: 1px solid rgba(0, 229, 255, 0.25);
            border-radius: 6px;
            padding: 3px 8px;
            font-size: 10px;
            font-weight: bold;
        """)

        self.fan_profile_badge = QLabel("Profile: balanced", self)
        self.fan_profile_badge.setStyleSheet("""
            background-color: rgba(255, 255, 255, 0.05);
            color: #8e92a8;
            border: 1px solid rgba(255, 255, 255, 0.15);
            border-radius: 6px;
            padding: 3px 8px;
            font-size: 10px;
            font-weight: bold;
        """)

        rpm_strip.addWidget(self.cpu_fan_badge)
        rpm_strip.addWidget(self.gpu_fan_badge)
        rpm_strip.addStretch()
        rpm_strip.addWidget(self.fan_profile_badge)
        fan_layout.addLayout(rpm_strip)

        # Fan Slider (0 to 100%)
        if QT_VERSION == 6:
            self.fan_slider = QSlider(Qt.Orientation.Horizontal, self)
        else:
            self.fan_slider = QSlider(Qt.Horizontal, self)
        self.fan_slider.setRange(0, 100)
        self.fan_slider.setValue(0)
        self.fan_slider.setStyleSheet("""
            QSlider::groove:horizontal {
                height: 6px;
                background: rgba(255, 255, 255, 0.12);
                border-radius: 3px;
            }
            QSlider::sub-page:horizontal {
                background: qlineargradient(x1:0, y1:0, x2:1, y2:0, stop:0 #00e676, stop:0.5 #00e5ff, stop:1 #ff1744);
                border-radius: 3px;
            }
            QSlider::handle:horizontal {
                background: #ffffff;
                border: 2px solid #00e5ff;
                width: 16px;
                margin-top: -5px;
                margin-bottom: -5px;
                border-radius: 8px;
            }
            QSlider::handle:horizontal:hover {
                background: #00e5ff;
                border: 2px solid #ffffff;
            }
        """)
        self.fan_slider.sliderMoved.connect(self.on_fan_slider_moved)
        self.fan_slider.sliderReleased.connect(self.on_fan_slider_released)
        self.fan_slider.valueChanged.connect(self.on_fan_slider_value_changed)
        fan_layout.addWidget(self.fan_slider)

        # Graduated Tick Lines Ruler (0% Silent, 25%, 50%, 75%, 100% Turbo)
        fan_ticks = self.create_tick_bar([
            (0, "0% (Silent)"),
            (25, "25%"),
            (50, "50%"),
            (75, "75%"),
            (100, "100% (Turbo)")
        ], lambda v: self.set_fan_pct(v), "#00e5ff")
        fan_layout.addLayout(fan_ticks)

        # Quick Preset Buttons
        fan_presets = QHBoxLayout()
        fan_presets.setSpacing(6)
        btn_fan_silent = self.create_pill_btn("🤫 Silent (0 RPM)", "#00e676", lambda: self.set_fan("silent"))
        btn_fan_auto = self.create_pill_btn("🔄 Auto (BIOS)", "#00e5ff", lambda: self.set_fan("auto"))
        btn_fan_turbo = self.create_pill_btn("🌪️ Max Turbo", "#ff1744", lambda: self.set_fan("max"))
        fan_presets.addWidget(btn_fan_silent)
        fan_presets.addWidget(btn_fan_auto)
        fan_presets.addWidget(btn_fan_turbo)
        fan_layout.addLayout(fan_presets)

        cards_layout.addWidget(fan_card)

        # 4. Display Refresh Rate Controller
        display_card = LiquidGlassCard(self)
        disp_layout = QVBoxLayout(display_card)
        disp_layout.setContentsMargins(12, 10, 12, 10)
        disp_layout.setSpacing(6)

        disp_header = QHBoxLayout()
        disp_title = QLabel("🖥️ DISPLAY REFRESH RATE", self)
        disp_title.setStyleSheet("color: #8e92a8; font-size: 10px; font-weight: bold;")

        disp_val_container = QHBoxLayout()
        disp_val_container.setSpacing(4)

        self.disp_input = QLineEdit("60", self)
        self.disp_input.setFixedWidth(46)
        self.disp_input.setFixedHeight(22)
        self.disp_input.setAlignment(Qt.AlignCenter)
        self.disp_input.setToolTip("Click to type '40', '60', or 'auto' and press Enter")
        self.disp_input.setStyleSheet("""
            QLineEdit {
                background-color: rgba(0, 230, 118, 0.12);
                color: #00e676;
                border: 1px solid #00e676;
                border-radius: 6px;
                font-size: 11px;
                font-weight: bold;
                padding: 0;
            }
            QLineEdit:focus {
                background-color: rgba(0, 230, 118, 0.28);
                border: 1px solid #ffffff;
                color: #ffffff;
            }
        """)
        self.disp_input.returnPressed.connect(self.on_disp_input_entered)

        self.disp_status_label = QLabel("Hz · Fluid (60 FPS)", self)
        self.disp_status_label.setStyleSheet("color: #00e676; font-size: 11px; font-weight: bold;")

        disp_val_container.addWidget(self.disp_input)
        disp_val_container.addWidget(self.disp_status_label)

        disp_header.addWidget(disp_title)
        disp_header.addStretch()
        disp_header.addLayout(disp_val_container)
        disp_layout.addLayout(disp_header)

        # Refresh Slider (1: 40Hz Eco, 2: Auto Dynamic, 3: 60Hz Fluid)
        if QT_VERSION == 6:
            self.disp_slider = QSlider(Qt.Orientation.Horizontal, self)
        else:
            self.disp_slider = QSlider(Qt.Horizontal, self)
        self.disp_slider.setRange(1, 3)
        self.disp_slider.setValue(3)
        self.disp_slider.setStyleSheet("""
            QSlider::groove:horizontal {
                height: 6px;
                background: rgba(255, 255, 255, 0.12);
                border-radius: 3px;
            }
            QSlider::sub-page:horizontal {
                background: qlineargradient(x1:0, y1:0, x2:1, y2:0, stop:0 #ff9100, stop:0.5 #00e5ff, stop:1 #00e676);
                border-radius: 3px;
            }
            QSlider::handle:horizontal {
                background: #ffffff;
                border: 2px solid #00e676;
                width: 16px;
                margin-top: -5px;
                margin-bottom: -5px;
                border-radius: 8px;
            }
            QSlider::handle:horizontal:hover {
                background: #00e676;
                border: 2px solid #ffffff;
            }
        """)
        self.disp_slider.valueChanged.connect(self.on_disp_slider_change)
        disp_layout.addWidget(self.disp_slider)

        # Graduated Tick Lines Ruler (40 Hz, Auto, 60 Hz)
        disp_ticks = self.create_tick_bar([
            (1, "40 Hz (Eco)"),
            (2, "Auto (≤80%)"),
            (3, "60 Hz (Fluid)")
        ], lambda v: self.set_refresh_by_step(v), "#00e676")
        disp_layout.addLayout(disp_ticks)

        # Quick Presets Buttons
        disp_btns = QHBoxLayout()
        disp_btns.setSpacing(6)
        btn_disp_40 = self.create_pill_btn("⬇️ Force 40Hz", "#ff9100", lambda: self.set_refresh("40"))
        btn_disp_auto = self.create_pill_btn("🔄 Auto (≤80%)", "#00e5ff", lambda: self.set_refresh("auto"))
        btn_disp_60 = self.create_pill_btn("⬆️ Force 60Hz", "#00e676", lambda: self.set_refresh("60"))
        disp_btns.addWidget(btn_disp_40)
        disp_btns.addWidget(btn_disp_auto)
        disp_btns.addWidget(btn_disp_60)
        disp_layout.addLayout(disp_btns)
        cards_layout.addWidget(display_card)

        # 5. Screen Brightness Controller
        bright_card = LiquidGlassCard(self)
        bright_layout = QVBoxLayout(bright_card)
        bright_layout.setContentsMargins(12, 10, 12, 10)
        bright_layout.setSpacing(6)

        bright_header = QHBoxLayout()
        bright_title = QLabel("☀️ SCREEN BRIGHTNESS", self)
        bright_title.setStyleSheet("color: #8e92a8; font-size: 10px; font-weight: bold;")
        
        bright_val_container = QHBoxLayout()
        bright_val_container.setSpacing(4)

        self.bright_input = QLineEdit("100", self)
        self.bright_input.setFixedWidth(40)
        self.bright_input.setFixedHeight(22)
        self.bright_input.setAlignment(Qt.AlignCenter)
        self.bright_input.setToolTip("Click to type brightness (5–100%) and press Enter")
        self.bright_input.setStyleSheet("""
            QLineEdit {
                background-color: rgba(255, 214, 0, 0.12);
                color: #ffd600;
                border: 1px solid #ffd600;
                border-radius: 6px;
                font-size: 11px;
                font-weight: bold;
                padding: 0;
            }
            QLineEdit:focus {
                background-color: rgba(255, 214, 0, 0.28);
                border: 1px solid #ffffff;
                color: #ffffff;
            }
        """)
        self.bright_input.returnPressed.connect(self.on_bright_input_entered)

        self.bright_level_label = QLabel("% (~3.8W)", self)
        self.bright_level_label.setStyleSheet("color: #ffd600; font-size: 11px; font-weight: bold;")

        bright_val_container.addWidget(self.bright_input)
        bright_val_container.addWidget(self.bright_level_label)

        bright_header.addWidget(bright_title)
        bright_header.addStretch()
        bright_header.addLayout(bright_val_container)
        bright_layout.addLayout(bright_header)

        # Brightness Slider
        if QT_VERSION == 6:
            self.bright_slider = QSlider(Qt.Orientation.Horizontal, self)
        else:
            self.bright_slider = QSlider(Qt.Horizontal, self)
        self.bright_slider.setRange(5, 100)
        self.bright_slider.setValue(100)
        self.bright_slider.setStyleSheet("""
            QSlider::groove:horizontal {
                height: 6px;
                background: rgba(255, 255, 255, 0.12);
                border-radius: 3px;
            }
            QSlider::sub-page:horizontal {
                background: qlineargradient(x1:0, y1:0, x2:1, y2:0, stop:0 #ff9100, stop:1 #ffd600);
                border-radius: 3px;
            }
            QSlider::handle:horizontal {
                background: #ffffff;
                border: 2px solid #ffd600;
                width: 16px;
                margin-top: -5px;
                margin-bottom: -5px;
                border-radius: 8px;
            }
            QSlider::handle:horizontal:hover {
                background: #ffd600;
                border: 2px solid #ffffff;
            }
        """)
        self.bright_slider.valueChanged.connect(self.on_brightness_change)
        bright_layout.addWidget(self.bright_slider)

        # Graduated Tick Lines Ruler (5%, 25%, 50%, 75%, 100%)
        bright_ticks = self.create_tick_bar([(5, "5%"), (25, "25%"), (50, "50%"), (75, "75%"), (100, "100%")], lambda v: self.set_brightness(v), "#ffd600")
        bright_layout.addLayout(bright_ticks)

        # Brightness Quick Presets
        bright_presets = QHBoxLayout()
        bright_presets.setSpacing(6)
        btn_b25 = self.create_pill_btn("🌙 25% (Eco)", "#00e676", lambda: self.set_brightness(25))
        btn_b50 = self.create_pill_btn("🌤️ 50% (Normal)", "#00e5ff", lambda: self.set_brightness(50))
        btn_b75 = self.create_pill_btn("☀️ 75% (Bright)", "#ff9100", lambda: self.set_brightness(75))
        btn_b100 = self.create_pill_btn("⚡ 100% (Max)", "#ffd600", lambda: self.set_brightness(100))
        bright_presets.addWidget(btn_b25)
        bright_presets.addWidget(btn_b50)
        bright_presets.addWidget(btn_b75)
        bright_presets.addWidget(btn_b100)
        bright_layout.addLayout(bright_presets)

        cards_layout.addWidget(bright_card)

        # 6. Networking & Radio Controller (Wi-Fi & Bluetooth)
        radio_card = LiquidGlassCard(self)
        radio_layout = QVBoxLayout(radio_card)
        radio_layout.setContentsMargins(12, 10, 12, 10)
        radio_layout.setSpacing(6)

        radio_header = QHBoxLayout()
        radio_title = QLabel("📶 NETWORKING & RADIOS", self)
        radio_title.setStyleSheet("color: #8e92a8; font-size: 10px; font-weight: bold;")
        self.radio_status_label = QLabel("PS: Auto | BT: On", self)
        self.radio_status_label.setStyleSheet("color: #00e5ff; font-size: 11px; font-weight: bold;")
        radio_header.addWidget(radio_title)
        radio_header.addStretch()
        radio_header.addWidget(self.radio_status_label)
        radio_layout.addLayout(radio_header)

        # Wi-Fi Power Save Row
        wifi_ps_layout = QHBoxLayout()
        wifi_ps_label = QLabel("Wi-Fi PS:", self)
        wifi_ps_label.setStyleSheet("color: #ffffff; font-size: 11px;")
        btn_wf_on = self.create_pill_btn("Force ON", "#00e676", lambda: self.set_wifi_ps("on"))
        btn_wf_off = self.create_pill_btn("Force OFF", "#ff1744", lambda: self.set_wifi_ps("off"))
        btn_wf_auto = self.create_pill_btn("Auto", "#00e5ff", lambda: self.set_wifi_ps("auto"))
        wifi_ps_layout.addWidget(wifi_ps_label)
        wifi_ps_layout.addWidget(btn_wf_on)
        wifi_ps_layout.addWidget(btn_wf_off)
        wifi_ps_layout.addWidget(btn_wf_auto)
        radio_layout.addLayout(wifi_ps_layout)

        # Wi-Fi Radio & Bluetooth Toggles
        radio_toggles = QHBoxLayout()
        self.btn_wifi_radio = self.create_pill_btn("📶 Wi-Fi Radio: ON", "#00e5ff", self.toggle_wifi_radio)
        self.btn_bt = self.create_pill_btn("📶 Bluetooth: ON", "#00e5ff", self.toggle_bluetooth)
        radio_toggles.addWidget(self.btn_wifi_radio)
        radio_toggles.addWidget(self.btn_bt)
        radio_layout.addLayout(radio_toggles)

        # Idle Suggestion Box (Hidden by default, shown if disconnected)
        self.suggestion_banner = QLabel("💡 Wi-Fi Disconnected: Turn Radio Off to save ~1.0W!", self)
        self.suggestion_banner.setStyleSheet("""
            background-color: rgba(255, 145, 0, 0.15);
            color: #ff9100;
            border: 1px solid rgba(255, 145, 0, 0.3);
            border-radius: 8px;
            padding: 4px 8px;
            font-size: 10px;
        """)
        self.suggestion_banner.setVisible(False)
        radio_layout.addWidget(self.suggestion_banner)

        cards_layout.addWidget(radio_card)

        # 7. Discrete GPU Cleaner & Sleep Gate
        gpu_card = LiquidGlassCard(self)
        gpu_layout = QVBoxLayout(gpu_card)
        gpu_layout.setContentsMargins(12, 10, 12, 10)
        gpu_layout.setSpacing(6)

        gpu_head = QHBoxLayout()
        gpu_head_title = QLabel("🎮 DISCRETE GPU GATE", self)
        gpu_head_title.setStyleSheet("color: #8e92a8; font-size: 10px; font-weight: bold;")
        self.gpu_d3_badge = QLabel("D3cold: Unknown", self)
        self.gpu_d3_badge.setStyleSheet("color: #00e676; font-size: 11px; font-weight: bold;")
        gpu_head.addWidget(gpu_head_title)
        gpu_head.addStretch()
        gpu_head.addWidget(self.gpu_d3_badge)
        gpu_layout.addLayout(gpu_head)

        self.gpu_apps_label = QLabel("GPU Apps: Scanning...", self)
        self.gpu_apps_label.setStyleSheet("color: #ffffff; font-size: 11px;")
        gpu_layout.addWidget(self.gpu_apps_label)

        gpu_action_btns = QHBoxLayout()
        self.btn_clean_gpu = self.create_pill_btn("🧹 Clean & Sleep (0W)", "#ff1744", self.on_clean_gpu_clicked)
        self.btn_allow_gpu = self.create_pill_btn("🎮 Allow Compute", "#00e676", self.on_allow_gpu_clicked)
        gpu_action_btns.addWidget(self.btn_clean_gpu)
        gpu_action_btns.addWidget(self.btn_allow_gpu)
        gpu_layout.addLayout(gpu_action_btns)

        cards_layout.addWidget(gpu_card)

        self.scroll_area.setWidget(cards_widget)
        container_layout.addWidget(self.scroll_area)

        main_layout.addWidget(self.container)

    def create_tick_bar(self, ticks_data, on_click_callback, accent_color="#00e5ff"):
        """Creates an aligned graduated tick ruler with clickable lines and labels."""
        bar = QHBoxLayout()
        bar.setContentsMargins(8, 2, 8, 2)
        bar.setSpacing(0)
        total = len(ticks_data)
        for idx, (val, label_text) in enumerate(ticks_data):
            col = QVBoxLayout()
            col.setSpacing(2)
            col.setAlignment(Qt.AlignCenter)
            
            line = QFrame(self)
            line.setFixedSize(1, 6)
            line.setStyleSheet("background-color: rgba(255, 255, 255, 0.35); border: none;")
            line.setCursor(QCursor(Qt.PointingHandCursor if QT_VERSION == 6 else Qt.PointingHandCursor))
            line.mousePressEvent = lambda e, v=val: on_click_callback(v)
            
            lbl = QLabel(label_text, self)
            lbl.setAlignment(Qt.AlignCenter)
            lbl.setStyleSheet(f"""
                QLabel {{
                    color: #8e92a8;
                    font-size: 9px;
                    font-weight: bold;
                    border: none;
                    background: transparent;
                    padding: 1px 2px;
                }}
                QLabel:hover {{
                    color: {accent_color};
                    font-weight: bold;
                }}
            """)
            lbl.setCursor(QCursor(Qt.PointingHandCursor if QT_VERSION == 6 else Qt.PointingHandCursor))
            lbl.mousePressEvent = lambda e, v=val: on_click_callback(v)
            
            col.addWidget(line, 0, Qt.AlignCenter)
            col.addWidget(lbl, 0, Qt.AlignCenter)
            bar.addLayout(col)
            if idx < total - 1:
                bar.addStretch(1)
        return bar

    def create_pill_btn(self, text, accent_color, callback):
        btn = QPushButton(text, self)
        btn.setFixedHeight(28)
        btn.setStyleSheet(f"""
            QPushButton {{
                background-color: rgba(255, 255, 255, 0.06);
                color: #ffffff;
                border: 1px solid rgba(255, 255, 255, 0.12);
                border-radius: 8px;
                font-size: 11px;
                font-weight: 500;
                padding: 0 8px;
            }}
            QPushButton:hover {{
                background-color: rgba(255, 255, 255, 0.12);
                border: 1px solid {accent_color};
                color: {accent_color};
            }}
            QPushButton:pressed {{
                background-color: {accent_color};
                color: #000000;
                font-weight: bold;
            }}
        """)
        btn.clicked.connect(callback)
        return btn

    def init_tray(self):
        try:
            self.tray_icon = QSystemTrayIcon(self)
            self.tray_icon.setIcon(self.get_theme_tray_icon(100, True))
            self.tray_icon.setToolTip("👑 OP Power Control Center")

            tray_menu = QMenu()
            tray_menu.setStyleSheet("""
                QMenu {
                    background-color: #12141f;
                    color: #ffffff;
                    border: 1px solid #00e5ff;
                    border-radius: 8px;
                    padding: 4px;
                }
                QMenu::item:selected {
                    background-color: #00e5ff;
                    color: #000000;
                    font-weight: bold;
                    border-radius: 4px;
                }
            """)

            action_show = tray_menu.addAction("👑 Open Power Control")
            action_show.triggered.connect(self.toggle_window)

            tray_menu.addSeparator()
            action_ultra = tray_menu.addAction("⚡ Ultra-Saving Mode")
            action_ultra.triggered.connect(lambda: self.set_mode("ultra"))

            action_eco = tray_menu.addAction("🍃 Balanced Eco (L5)")
            action_eco.triggered.connect(lambda: self.set_mode("5"))

            action_auto = tray_menu.addAction("🔄 Dynamic Auto Profile")
            action_auto.triggered.connect(lambda: self.set_mode("auto"))

            action_ac = tray_menu.addAction("🔥 AC Max Unleashed (L10)")
            action_ac.triggered.connect(lambda: self.set_mode("10"))

            tray_menu.addSeparator()
            action_fan_auto = tray_menu.addAction("🔄 Fan: Auto (BIOS)")
            action_fan_auto.triggered.connect(lambda: self.set_fan("auto"))

            action_fan_silent = tray_menu.addAction("🤫 Fan: Silent (0 RPM)")
            action_fan_silent.triggered.connect(lambda: self.set_fan("silent"))

            action_fan_max = tray_menu.addAction("🌪️ Fan: Max Turbo (100%)")
            action_fan_max.triggered.connect(lambda: self.set_fan("max"))

            tray_menu.addSeparator()
            action_clean = tray_menu.addAction("🧹 Clean GPU & Sleep (0W)")
            action_clean.triggered.connect(self.on_clean_gpu_clicked)

            tray_menu.addSeparator()
            action_quit = tray_menu.addAction("✕ Quit Widget")
            action_quit.triggered.connect(QApplication.instance().quit)

            self.tray_icon.setContextMenu(tray_menu)
            self.tray_icon.activated.connect(self.on_tray_activated)
            self.tray_icon.show()
        except Exception:
            pass

    def get_theme_tray_icon(self, pct, is_ac):
        if is_ac:
            icon = QIcon.fromTheme("preferences-system-power-management")
            if not icon.isNull():
                return icon
            return QIcon.fromTheme("battery-charging")
        else:
            if pct > 80:
                icon = QIcon.fromTheme("battery-100")
            elif pct > 60:
                icon = QIcon.fromTheme("battery-080")
            elif pct > 40:
                icon = QIcon.fromTheme("battery-060")
            elif pct > 20:
                icon = QIcon.fromTheme("battery-040")
            else:
                icon = QIcon.fromTheme("battery-caution")
            if not icon.isNull():
                return icon
            return QIcon.fromTheme("battery")

    def on_tray_activated(self, reason):
        if reason == (QSystemTrayIcon.ActivationReason.Trigger if QT_VERSION == 6 else QSystemTrayIcon.Trigger):
            self.toggle_window()

    def toggle_window(self):
        if self.isVisible():
            self.hide()
        else:
            self.center_on_screen()
            self.show()
            self.raise_()
            self.update_telemetry()

    def init_timer(self):
        self.timer = QTimer(self)
        self.timer.setInterval(1000) # Poll every 1.0 second for snappy real-time feedback
        self.timer.timeout.connect(self.update_telemetry)
        self.timer.start()

    def update_telemetry(self):
        # 1. AC & Battery Status
        ac_online = False
        for ps in Path("/sys/class/power_supply").glob("A*"):
            online_f = ps / "online"
            if online_f.exists():
                ac_online = (online_f.read_text().strip() == "1")
                break

        bat_cap = 100
        p_watts = "0.0W"
        for bat in Path("/sys/class/power_supply").glob("BAT*"):
            cap_f = bat / "capacity"
            if cap_f.exists():
                bat_cap = int(cap_f.read_text().strip())
            p_f = bat / "power_now"
            if p_f.exists():
                val = int(p_f.read_text().strip())
                if val > 0:
                    p_watts = f"{val / 1000000:.1f}W"
            break

        if ac_online:
            self.power_src_badge.setText("🔌 AC Power")
            self.power_src_badge.setStyleSheet("background-color: rgba(0, 230, 118, 0.15); color: #00e676; border: 1px solid #00e676; border-radius: 10px; padding: 3px 8px; font-size: 11px; font-weight: bold;")
            self.bat_val.setText(f"{bat_cap}% · Plugged")
        else:
            self.power_src_badge.setText("🔋 Battery")
            self.power_src_badge.setStyleSheet("background-color: rgba(255, 145, 0, 0.15); color: #ff9100; border: 1px solid #ff9100; border-radius: 10px; padding: 3px 8px; font-size: 11px; font-weight: bold;")
            self.bat_val.setText(f"{bat_cap}% · {p_watts}")

        if hasattr(self, 'tray_icon') and self.tray_icon:
            self.tray_icon.setIcon(self.get_theme_tray_icon(bat_cap, ac_online))
            p_text = "AC Connected" if ac_online else f"Discharging ({p_watts})"
            self.tray_icon.setToolTip(f"👑 OP Power Control Center\nBattery: {bat_cap}% · {p_text}\nClick to toggle controls")

        # 2. CPU Telemetry
        cpu_temp = "N/A"
        for h in Path("/sys/class/hwmon").glob("hwmon*/temp1_input"):
            name_f = h.parent / "name"
            if name_f.exists() and name_f.read_text().strip() in ["k10temp", "coretemp"]:
                val = int(h.read_text().strip())
                cpu_temp = f"{val // 1000}°C"
                break
        
        freq_ghz = "N/A"
        freq_f = Path("/sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq")
        if freq_f.exists():
            freq_ghz = f"{int(freq_f.read_text().strip()) / 1000000:.1f} GHz"
        self.cpu_val.setText(f"{cpu_temp} | {freq_ghz}")

        # 3. GPU Telemetry
        gpu_stat = "unknown"
        gpu_f = Path("/sys/bus/pci/devices/0000:01:00.0/power/runtime_status")
        if gpu_f.exists():
            gpu_stat = gpu_f.read_text().strip()

        gpu_watts = "0.0W" if gpu_stat == "suspended" else "Active"
        if gpu_stat == "suspended":
            self.gpu_val.setText("0.0W (D3cold)")
            self.gpu_val.setStyleSheet("color: #00e676; font-size: 11px; font-weight: bold;")
            self.gpu_d3_badge.setText("🟢 D3cold (0.0W)")
            self.gpu_d3_badge.setStyleSheet("color: #00e676; font-size: 11px; font-weight: bold;")
        else:
            self.gpu_val.setText("Active (~4W)")
            self.gpu_val.setStyleSheet("color: #ff9100; font-size: 11px; font-weight: bold;")
            self.gpu_d3_badge.setText("🟠 Active (Awake)")
            self.gpu_d3_badge.setStyleSheet("color: #ff9100; font-size: 11px; font-weight: bold;")

        # 4. Display Refresh Telemetry
        ref_override = Path("/run/op-refresh-override")
        ref_over_val = ref_override.read_text().strip() if ref_override.exists() else "auto"
        ref_rate = Path("/run/op-refresh-rate")
        cur_hz = ref_rate.read_text().strip() if ref_rate.exists() else "60"

        if hasattr(self, 'disp_slider') and not self.disp_slider.isSliderDown():
            self.disp_slider.blockSignals(True)
            if ref_over_val == "40":
                self.disp_slider.setValue(1)
            elif ref_over_val == "auto":
                self.disp_slider.setValue(2)
            elif ref_over_val == "60":
                self.disp_slider.setValue(3)
            self.disp_slider.blockSignals(False)

        if hasattr(self, 'disp_input') and not self.disp_input.hasFocus():
            self.disp_input.setText(ref_over_val if ref_over_val != "auto" else cur_hz)

        desc = "· Eco (-0.8W)" if cur_hz == "40" else "· Fluid (60 FPS)"
        if ref_over_val == "auto":
            desc += " [Auto]"
        self.disp_status_label.setText(f"Hz {desc}")

        # 4b. Brightness Telemetry Sync
        cur_b_out = run_cmd(["qdbus6", "org.kde.Solid.PowerManagement", "/org/kde/Solid/PowerManagement/Actions/BrightnessControl",
                             "org.kde.Solid.PowerManagement.Actions.BrightnessControl.brightness"])
        if cur_b_out.isdigit():
            b_pct = max(5, min(100, int(cur_b_out) // 100))
            if hasattr(self, 'bright_slider') and not self.bright_slider.isSliderDown():
                self.bright_slider.blockSignals(True)
                self.bright_slider.setValue(b_pct)
                self.bright_slider.blockSignals(False)
                if hasattr(self, 'bright_input') and not self.bright_input.hasFocus():
                    self.bright_input.setText(str(b_pct))
                w_est = 0.5 + (b_pct / 100.0) * 3.3
                self.bright_level_label.setText(f"% (~{w_est:.1f}W)")

        # 5. Radio Telemetry (Wi-Fi PS, Wi-Fi Radio, BT)
        wf_ps = "auto"
        wf_ps_f = Path("/run/op-wifi-override")
        if wf_ps_f.exists():
            wf_ps = wf_ps_f.read_text().strip()
        
        bt_blocked = False
        rf_out = run_cmd(["rfkill", "list", "bluetooth"])
        if "Soft blocked: yes" in rf_out:
            bt_blocked = True
        
        self.radio_status_label.setText(f"PS: {wf_ps} | BT: {'Off' if bt_blocked else 'On'}")
        self.btn_bt.setText(f"📶 Bluetooth: {'OFF' if bt_blocked else 'ON'}")
        self.btn_bt.setStyleSheet(f"border-color: {'#ff1744' if bt_blocked else '#00e676'}; color: {'#ff1744' if bt_blocked else '#00e676'};")

        # Wi-Fi disconnected check
        dev_out = run_cmd(["nmcli", "-t", "-f", "DEVICE,STATE", "dev"])
        if "wlo1:disconnected" in dev_out:
            self.suggestion_banner.setVisible(True)
        else:
            self.suggestion_banner.setVisible(False)

        # 6. GPU Apps Scan (Throttled to avoid GUI thread freezing)
        if gpu_stat == "suspended":
            self.gpu_apps_label.setText("✅ GPU Asleep (0.0W D3cold) · Zero Drain")
            self.gpu_apps_label.setStyleSheet("color: #00e676; font-size: 11px;")
        else:
            self.gpu_scan_ticks = getattr(self, 'gpu_scan_ticks', 0) + 1
            if self.gpu_scan_ticks % 4 == 1 or not hasattr(self, 'cached_gpu_label'):
                raw_gpu_apps = run_cmd(["sudo", "-n", str(POWER_TUNE), "gpu", "list"])
                try:
                    gpu_apps = json.loads(raw_gpu_apps)
                    if len(gpu_apps) == 0:
                        self.cached_gpu_label = ("✅ No compute apps on GPU · D3cold Sleep Ready", "color: #00e676; font-size: 11px;")
                    else:
                        names = ", ".join([f"{a['name']}({a['pid']})" for a in gpu_apps[:2]])
                        if len(gpu_apps) > 2:
                            names += f" +{len(gpu_apps)-2} more"
                        self.cached_gpu_label = (f"⚠️ {len(gpu_apps)} Apps holding GPU: {names}", "color: #ff9100; font-size: 11px; font-weight: bold;")
                except Exception:
                    self.cached_gpu_label = ("GPU Apps: Clean", "color: #00e676; font-size: 11px;")
            
            if hasattr(self, 'cached_gpu_label'):
                text, style = self.cached_gpu_label
                self.gpu_apps_label.setText(text)
                self.gpu_apps_label.setStyleSheet(style)

        # 7. Dual Active Fans Telemetry Sync
        hp_hwmon = None
        for p in Path("/sys/devices/platform/hp-wmi/hwmon").glob("hwmon*"):
            if (p / "fan1_input").exists():
                hp_hwmon = p
                break

        fan1_rpm = 0
        fan2_rpm = 0
        pwm_en = 2
        if hp_hwmon:
            try:
                fan1_rpm = int((hp_hwmon / "fan1_input").read_text().strip())
            except Exception:
                pass
            try:
                fan2_rpm = int((hp_hwmon / "fan2_input").read_text().strip())
            except Exception:
                pass
            try:
                pwm_en = int((hp_hwmon / "pwm1_enable").read_text().strip())
            except Exception:
                pass

        fan_override_f = Path("/run/op-fan-override")
        fan_override = fan_override_f.read_text().strip() if fan_override_f.exists() else None

        prof_f = Path("/sys/firmware/acpi/platform_profile")
        plat_prof = prof_f.read_text().strip() if prof_f.exists() else "balanced"

        # Update Top Telemetry Strip
        if hasattr(self, 'fans_tele_val'):
            self.fans_tele_val.setText(f"{fan1_rpm} | {fan2_rpm} RPM")

        # Update Badges in Fan Card
        if hasattr(self, 'cpu_fan_badge'):
            c_rpm_color = "#00e676" if fan1_rpm == 0 else ("#ff9100" if fan1_rpm > 3500 else "#00e5ff")
            self.cpu_fan_badge.setText(f"CPU Fan: {fan1_rpm} RPM")
            self.cpu_fan_badge.setStyleSheet(f"background-color: rgba(255, 255, 255, 0.05); color: {c_rpm_color}; border: 1px solid {c_rpm_color}; border-radius: 6px; padding: 3px 8px; font-size: 10px; font-weight: bold;")

        if hasattr(self, 'gpu_fan_badge'):
            g_rpm_color = "#00e676" if fan2_rpm == 0 else ("#ff9100" if fan2_rpm > 3500 else "#00e5ff")
            self.gpu_fan_badge.setText(f"GPU Fan: {fan2_rpm} RPM")
            self.gpu_fan_badge.setStyleSheet(f"background-color: rgba(255, 255, 255, 0.05); color: {g_rpm_color}; border: 1px solid {g_rpm_color}; border-radius: 6px; padding: 3px 8px; font-size: 10px; font-weight: bold;")

        if hasattr(self, 'fan_profile_badge'):
            self.fan_profile_badge.setText(f"Profile: {plat_prof}")

        # Update Fan Slider and Input if user is not actively editing or dragging
        if hasattr(self, 'fan_input') and hasattr(self, 'fan_slider'):
            if not self.fan_input.hasFocus() and not self.fan_slider.isSliderDown() and self.pending_fan_pct is None:
                if pwm_en == 2 or not fan_override:
                    self.fan_input.setText("Auto")
                    self.fan_status_label.setText("· Auto (BIOS Curve)")
                    self.fan_status_label.setStyleSheet("color: #00e5ff; font-size: 11px; font-weight: bold;")
                elif fan_override == "silent" or (fan_override == "0" and pwm_en == 1):
                    self.fan_input.setText("0")
                    self.fan_slider.blockSignals(True)
                    self.fan_slider.setValue(0)
                    self.fan_slider.blockSignals(False)
                    self.fan_status_label.setText("· Silent (0 RPM)")
                    self.fan_status_label.setStyleSheet("color: #00e676; font-size: 11px; font-weight: bold;")
                elif fan_override in ["max", "turbo"] or pwm_en == 0:
                    self.fan_input.setText("100")
                    self.fan_slider.blockSignals(True)
                    self.fan_slider.setValue(100)
                    self.fan_slider.blockSignals(False)
                    self.fan_status_label.setText("· Max Turbo (100%)")
                    self.fan_status_label.setStyleSheet("color: #ff1744; font-size: 11px; font-weight: bold;")
                elif fan_override and fan_override.isdigit():
                    pct = int(fan_override)
                    self.fan_input.setText(fan_override)
                    self.fan_slider.blockSignals(True)
                    self.fan_slider.setValue(pct)
                    self.fan_slider.blockSignals(False)
                    self.fan_status_label.setText(f"· Manual ({pct}%)")
                    self.fan_status_label.setStyleSheet("color: #00e5ff; font-size: 11px; font-weight: bold;")

    def on_fan_input_entered(self):
        text = self.fan_input.text().strip().lower()
        if text in ["auto", "a", "bios", "reset"]:
            self.set_fan("auto")
        elif text in ["silent", "quiet", "s"]:
            self.set_fan("silent")
        elif text in ["max", "turbo", "boost", "m", "t"]:
            self.set_fan("max")
        else:
            num = text.replace("%", "")
            if num.isdigit():
                pct = max(0, min(100, int(num)))
                self.set_fan_pct(pct)

    def on_fan_slider_moved(self, val):
        self.pending_fan_pct = val
        if hasattr(self, 'fan_input') and not self.fan_input.hasFocus():
            self.fan_input.setText(str(val))
        if hasattr(self, 'fan_status_label'):
            if val == 0:
                self.fan_status_label.setText("· Silent (0 RPM)")
                self.fan_status_label.setStyleSheet("color: #00e676; font-size: 11px; font-weight: bold;")
            elif val == 100:
                self.fan_status_label.setText("· Max Turbo (100%)")
                self.fan_status_label.setStyleSheet("color: #ff1744; font-size: 11px; font-weight: bold;")
            else:
                self.fan_status_label.setText(f"· Manual ({val}%)")
                self.fan_status_label.setStyleSheet("color: #00e5ff; font-size: 11px; font-weight: bold;")
        self.fan_debounce_timer.start(120)

    def on_fan_slider_released(self):
        self.fan_debounce_timer.stop()
        self.apply_fan_slider_value()

    def on_fan_slider_value_changed(self, val):
        if not self.fan_slider.isSliderDown():
            self.pending_fan_pct = val
            self.apply_fan_slider_value()

    def apply_fan_slider_value(self):
        if self.pending_fan_pct is None:
            self.pending_fan_pct = self.fan_slider.value()
        val = max(0, min(100, int(self.pending_fan_pct)))
        self.pending_fan_pct = None
        self.execute_fan_async("set", str(val))
        if hasattr(self, 'fan_input') and not self.fan_input.hasFocus():
            self.fan_input.setText(str(val))
        if hasattr(self, 'fan_status_label'):
            if val == 0:
                self.fan_status_label.setText("· Silent (0 RPM)")
                self.fan_status_label.setStyleSheet("color: #00e676; font-size: 11px; font-weight: bold;")
            elif val == 100:
                self.fan_status_label.setText("· Max Turbo (100%)")
                self.fan_status_label.setStyleSheet("color: #ff1744; font-size: 11px; font-weight: bold;")
            else:
                self.fan_status_label.setText(f"· Manual ({val}%)")
                self.fan_status_label.setStyleSheet("color: #00e5ff; font-size: 11px; font-weight: bold;")

    def set_fan_pct(self, pct):
        pct = max(0, min(100, int(pct)))
        if hasattr(self, 'fan_slider'):
            self.fan_slider.blockSignals(True)
            self.fan_slider.setValue(pct)
            self.fan_slider.blockSignals(False)
        self.pending_fan_pct = pct
        self.apply_fan_slider_value()

    def execute_fan_async(self, *args):
        cmd = [OP_BIN, "fan"] + list(args)
        try:
            subprocess.Popen(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        except Exception:
            pass

    def set_fan(self, mode):
        self.pending_fan_pct = None
        self.fan_debounce_timer.stop()
        self.execute_fan_async(mode)
        if mode == "auto":
            if hasattr(self, 'fan_input') and not self.fan_input.hasFocus():
                self.fan_input.setText("Auto")
            if hasattr(self, 'fan_status_label'):
                self.fan_status_label.setText("· Auto (BIOS Curve)")
                self.fan_status_label.setStyleSheet("color: #00e5ff; font-size: 11px; font-weight: bold;")
        elif mode == "silent":
            if hasattr(self, 'fan_slider'):
                self.fan_slider.blockSignals(True)
                self.fan_slider.setValue(0)
                self.fan_slider.blockSignals(False)
            if hasattr(self, 'fan_input') and not self.fan_input.hasFocus():
                self.fan_input.setText("0")
            if hasattr(self, 'fan_status_label'):
                self.fan_status_label.setText("· Silent (0 RPM)")
                self.fan_status_label.setStyleSheet("color: #00e676; font-size: 11px; font-weight: bold;")
        elif mode in ["max", "turbo"]:
            if hasattr(self, 'fan_slider'):
                self.fan_slider.blockSignals(True)
                self.fan_slider.setValue(100)
                self.fan_slider.blockSignals(False)
            if hasattr(self, 'fan_input') and not self.fan_input.hasFocus():
                self.fan_input.setText("100")
            if hasattr(self, 'fan_status_label'):
                self.fan_status_label.setText("· Max Turbo (100%)")
                self.fan_status_label.setStyleSheet("color: #ff1744; font-size: 11px; font-weight: bold;")

    def on_dial_input_entered(self):
        text = self.dial_input.text().strip()
        if text.isdigit():
            val = max(1, min(10, int(text)))
            self.dial_input.setText(str(val))
            self.set_mode(str(val))
        elif text.lower() in ["u", "ultra"]:
            self.set_mode("ultra")
        elif text.lower() in ["a", "auto"]:
            self.set_mode("auto")

    def on_bright_input_entered(self):
        text = self.bright_input.text().strip().replace("%", "")
        if text.isdigit():
            val = max(5, min(100, int(text)))
            self.bright_input.setText(str(val))
            self.set_brightness(val)

    def on_slider_change(self, val):
        if hasattr(self, 'dial_input') and not self.dial_input.hasFocus():
            self.dial_input.setText(str(val))
        self.set_mode(str(val))

    def set_mode(self, mode):
        run_sudo_tune(mode)
        if mode.isdigit():
            self.power_slider.blockSignals(True)
            self.power_slider.setValue(int(mode))
            self.power_slider.blockSignals(False)
            if hasattr(self, 'dial_input') and not self.dial_input.hasFocus():
                self.dial_input.setText(mode)
            desc_map = {
                "1": "· Ultra-Eco (<3W)",
                "2": "· Deep Eco (~3.5W)",
                "3": "· Smooth Battery (~4.0W)",
                "4": "· Balanced Light (~4.5W)",
                "5": "· Eco (~5.0W)",
                "6": "· Performance Light (~7W)",
                "7": "· Workstation Eco (~12W)",
                "8": "· Turbo High (~25W)",
                "9": "· Pro Compute (~35W)",
                "10": "· AC Max Unleashed (45W)"
            }
            self.dial_level_label.setText(desc_map.get(mode, f"· Level {mode}"))
        elif mode == "ultra":
            self.power_slider.blockSignals(True)
            self.power_slider.setValue(1)
            self.power_slider.blockSignals(False)
            if hasattr(self, 'dial_input') and not self.dial_input.hasFocus():
                self.dial_input.setText("1")
            self.dial_level_label.setText("· Ultra-Saving (<2.5W)")
        elif mode == "auto":
            self.dial_level_label.setText("· Dynamic Auto")
        self.update_telemetry()

    def on_brightness_change(self, val):
        if hasattr(self, 'bright_input') and not self.bright_input.hasFocus():
            self.bright_input.setText(str(val))
        w_est = 0.5 + (val / 100.0) * 3.3
        self.bright_level_label.setText(f"% (~{w_est:.1f}W)")
        raw_val = int(val * 100)
        run_cmd(["qdbus6", "org.kde.Solid.PowerManagement", "/org/kde/Solid/PowerManagement/Actions/BrightnessControl",
                 "org.kde.Solid.PowerManagement.Actions.BrightnessControl.setBrightnessSilent", str(raw_val)])

    def set_brightness(self, pct):
        if hasattr(self, 'bright_slider'):
            self.bright_slider.blockSignals(True)
            self.bright_slider.setValue(pct)
            self.bright_slider.blockSignals(False)
        self.on_brightness_change(pct)

    def on_disp_slider_change(self, val):
        mapping = {1: "40", 2: "auto", 3: "60"}
        mode = mapping.get(val, "auto")
        self.set_refresh(mode)

    def set_refresh_by_step(self, step):
        mapping = {1: "40", 2: "auto", 3: "60"}
        mode = mapping.get(step, "auto")
        self.set_refresh(mode)

    def on_disp_input_entered(self):
        text = self.disp_input.text().strip().lower()
        if "40" in text:
            self.set_refresh("40")
        elif "60" in text:
            self.set_refresh("60")
        elif "auto" in text or text in ["a", "dyn"]:
            self.set_refresh("auto")

    def set_refresh(self, hz):
        run_sudo_tune("refresh", hz)
        if hasattr(self, 'disp_slider'):
            self.disp_slider.blockSignals(True)
            if hz == "40":
                self.disp_slider.setValue(1)
            elif hz == "auto":
                self.disp_slider.setValue(2)
            elif hz == "60":
                self.disp_slider.setValue(3)
            self.disp_slider.blockSignals(False)
        if hasattr(self, 'disp_input') and not self.disp_input.hasFocus():
            self.disp_input.setText(hz)
        self.update_telemetry()

    def set_wifi_ps(self, val):
        run_sudo_tune("wifi", val)
        self.update_telemetry()

    def toggle_wifi_radio(self):
        dev_out = run_cmd(["nmcli", "radio", "wifi"])
        new_mode = "off" if "enabled" in dev_out else "on"
        run_sudo_tune("wifi-radio", new_mode)
        self.btn_wifi_radio.setText(f"📶 Wi-Fi Radio: {new_mode.upper()}")
        self.update_telemetry()

    def toggle_bluetooth(self):
        run_sudo_tune("bt", "toggle")
        self.update_telemetry()

    def on_clean_gpu_clicked(self):
        # Scan first to ask user confirmation
        raw_gpu_apps = run_cmd(["sudo", "-n", str(POWER_TUNE), "gpu", "list"])
        try:
            gpu_apps = json.loads(raw_gpu_apps)
        except Exception:
            gpu_apps = []

        if len(gpu_apps) > 0:
            app_list_str = "\n".join([f"• {a['name']} (PID: {a['pid']})" for a in gpu_apps])
            msg = f"The following processes are holding the NVIDIA RTX 2050 GPU awake:\n\n{app_list_str}\n\nTerminate them to allow 0.0W D3cold sleep?"
            reply = QMessageBox.question(self, "🧹 Clean GPU Confirmation", msg,
                                         QMessageBox.StandardButton.Yes | QMessageBox.StandardButton.No if QT_VERSION == 6
                                         else QMessageBox.Yes | QMessageBox.No)
            if reply != (QMessageBox.StandardButton.Yes if QT_VERSION == 6 else QMessageBox.Yes):
                return

        pids = [str(a['pid']) for a in gpu_apps]
        run_sudo_tune("gpu", "clean", *pids)
        self.update_telemetry()

    def on_allow_gpu_clicked(self):
        run_sudo_tune("gpu", "allow")
        self.update_telemetry()

def main():
    import signal
    try:
        signal.signal(signal.SIGHUP, signal.SIG_IGN)
    except Exception:
        pass

    app = QApplication(sys.argv)
    app.setApplicationName("op-power-widget")
    app.setDesktopFileName("op-power-widget.desktop")
    app.setQuitOnLastWindowClosed(False)

    # Single-instance enforcement: kill existing instance if running
    pid_file = Path(f"/run/user/{os.getuid()}/op-power-widget.pid")
    if pid_file.exists():
        try:
            old_pid = int(pid_file.read_text().strip())
            if old_pid != os.getpid() and Path(f"/proc/{old_pid}").exists():
                import signal
                os.kill(old_pid, signal.SIGTERM)
        except Exception:
            pass
    try:
        pid_file.write_text(str(os.getpid()))
    except Exception:
        pass

    widget = PowerControlWidget()

    # If --minimized or -m is passed (e.g. at system login/autostart), stay in tray
    # Otherwise, show the Liquid-Glass Control Center immediately
    if "--minimized" not in sys.argv and "-m" not in sys.argv:
        widget.show()
        widget.raise_()

    sys.exit(app.exec() if QT_VERSION == 6 else app.exec_())

if __name__ == "__main__":
    main()

