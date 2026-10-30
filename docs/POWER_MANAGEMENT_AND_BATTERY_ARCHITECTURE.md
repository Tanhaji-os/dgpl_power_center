# 🔋 OP Workstation Power Management & Battery Architecture
<!-- Canonical Architecture & Engineering SSOT for Linux Battery Optimization -->

> **Hardware Target**: HP Laptop 15-fb0xxx · AMD Ryzen 5 7535HS (6C/12T, Zen 3+ 6nm, Radeon 660M iGPU) + NVIDIA GeForce RTX 2050 Mobile (4GB GDDR6, Ampere GA107, 35–45W TGP) · 40.5 Wh 3-cell Li-ion Battery.
> **Display Panel**: BOE 2506 (1920x1080@60Hz / 40Hz eDP).
> **Wireless**: MediaTek MT7921 Wi-Fi 6 (802.11ax) + Bluetooth 5.3 PCIe.
> **Operating Environment**: Arch Linux (Kernel 6.13+), KDE Plasma 6 Wayland, KWin compositor.

---

## 🏛️ Architecture Overview

The OP Power Management subsystem closes the traditional battery life gap between Windows and Linux on hybrid AMD/NVIDIA laptops. It provides a multi-tier hardware control hierarchy comprising:

1. **Kernel Driver & Hardware Knobs (`orchestrator/power_tune.sh`)**:
   - `amd_pstate_epp` energy-performance preference tuning (`power`, `balance_power`, `balance_performance`, `performance`).
   - Dynamic CPU frequency scaling via `scaling_max_freq` (caps from 1.5 GHz up to 4.55 GHz).
   - Display panel refresh rate switching (40 Hz / 60 Hz via KWin Wayland DRM/KMS).
   - PCIe Runtime Power Management (ASPM L1.1/L1.2, D3cold 0.0W for discrete RTX 2050).
   - MediaTek MT7921 802.11ax power saving (`iw dev wlo1 set power_save on/off`) & RF hardware isolation.
   - Screen backlight calibration via KDE Solid PowerManagement D-Bus (`org.kde.Solid.PowerManagement.Actions.BrightnessControl`).

2. **Liquid-Glass Control Center GUI (`orchestrator/power_widget.py`)**:
   - Translucent frosted-glass PyQt6/PyQt5 floating widget with Wayland-native compositor dragging (`startSystemMove()`).
   - Sits in KDE Plasma 6 System Tray with real-time status icon and telemetry badges.
   - Dual controls: Graduated tick mark rulers with clickable notches AND direct click-to-type numerical input boxes for:
     - ⚡ **Power Scaling Dial (1–10)**
     - 🖥️ **Display Refresh Rate (40 Hz / Auto / 60 Hz)**
     - ☀️ **Screen Brightness (5% to 100%)**
   - Interactive Discrete GPU Gate with process inspector and Flatpak spawner termination.
   - Managed as a persistent user service (`op-power-widget.service`).

3. **Master CLI Orchestrator (`/usr/local/bin/op` -> `op.sh`)**:
   - Unified command line providing `op power <1..10|auto|ultra|ac>`, `op refresh`, `op wifi`, `op bt`, `op gpu`, `op widget`, `op tui`.

---

## ⚡ 1–10 Precision Power Scaling Dial

| Dial Level | Profile Name | CPU Max Freq | CPU EPP | Display Hz | Wi-Fi PS | Target Power | Est. Runtime (40.5Wh) |
|:---:|---|:---:|:---:|:---:|:---:|:---:|:---:|
| **1** | **Ultra-Eco** | 1.5 GHz | `power` | 40 Hz | `on` | **< 3.0W** | **13.5+ Hours** |
| **2** | **Deep Eco** | 1.8 GHz | `power` | 40 Hz | `on` | **~ 3.5W** | **11.5 Hours** |
| **3** | **Smooth Battery** | 2.2 GHz | `power` | 40 Hz | `on` | **~ 4.0W** | **10.1 Hours** |
| **4** | **Balanced Light** | 2.6 GHz | `balance_power` | 40 Hz | `on` | **~ 4.5W** | **9.0 Hours** |
| **5** | **Eco Default** | 3.0 GHz | `balance_power` | Auto (40/60) | `auto` | **~ 5.0W** | **8.1 Hours** |
| **6** | **Performance Light**| 3.3 GHz | `balance_power` | 60 Hz | `auto` | **~ 7.0W** | **5.8 Hours** |
| **7** | **Workstation Eco** | 3.6 GHz | `balance_performance`| 60 Hz | `off` | **~ 12.0W** | **3.4 Hours** |
| **8** | **Turbo High** | 4.0 GHz | `balance_performance`| 60 Hz | `off` | **~ 25.0W** | **1.6 Hours** |
| **9** | **Pro Compute** | 4.3 GHz | `performance` | 60 Hz | `off` | **~ 35.0W** | **1.1 Hours** |
| **10** | **AC Max Unleashed** | 4.55 GHz | `performance` | 60 Hz | `off` | **~ 45.0W+** | **Plugged In** |

---

## 🖥️ Display Refresh Rate Architecture & Physical Limits

Empirical verification of panel EDID via `edid-decode`:
```text
Manufacturer: BOE, Model: 2506
DTD 1: 1920x1080 @ 60.00 Hz (Pixel Clock: 149.60 MHz, Hsync: 68.4 kHz)
DTD 2: 1920x1080 @ 40.00 Hz (Pixel Clock: 99.73 MHz, Hsync: 45.6 kHz)
```

### Physical & Driver Invariants:
1. **TCON PLL Locking**: The embedded Timing Controller (TCON) PLL is factory-calibrated strictly for 149.6 MHz and 99.73 MHz. Arbitrary low frequencies (e.g. 27 Hz, 30 Hz) cause pixel clock collapse below ~90 MHz, resulting in eDP link training failure and screen blanking.
2. **Subpixel Voltage Decay**: The BOE panel utilizes standard amorphous silicon (a-Si) LCD technology. Below 35–40 Hz, liquid crystal cells cannot maintain charge between scanlines, producing severe visible flicker and eye fatigue. 40 Hz is the hardware-engineered safety minimum.
3. **KWin Wayland Mode Switching**: Switching modes executes via:
   ```bash
   kscreen-doctor "output.eDP-1.mode.1920x1080@40"
   kscreen-doctor "output.eDP-1.mode.1920x1080@60"
   ```
4. **Wattage Benefit**: Operating at 40 Hz reduces GPU display engine RAMDAC and eDP link bandwidth by 33%, saving approximately **0.8W – 1.2W** continuously.

---

## 🎮 Discrete GPU Gate (NVIDIA RTX 2050 Mobile)

The NVIDIA RTX 2050 Mobile is wired via PCIe `0000:01:00.0`. When active, its idle baseline draws 4W – 8W. When properly placed in runtime D3cold sleep, the PCIe power rail is severed, reducing draw to **0.0W**.

### Key Architectural Invariants:
1. **Process Terminator & Flatpak Immunity Shield**:
   - `Xorg`, `Xwayland`, `kwin_wayland`, `kwin`, `sddm`, `systemd` are strictly protected from kill actions.
   - Applications holding GPU handles (e.g. `missioncenter-m`) launched via Flatpak are supervised by a root spawner process (`io.missioncenter.MissionCenter`). Killing only the child helper triggers an instant 10ms respawn loop. The GPU cleaner terminates both the Flatpak application root and process group.
2. **Non-Intrusive Polling**:
   - Executing `nvidia-smi` wakes the GPU from D3cold to D0.
   - Telemetry polling is guarded by reading sysfs directly:
     `/sys/bus/pci/devices/0000:01:00.0/power/runtime_status`
   - Only if status is non-`suspended` does the system query process IDs.

---

## 📶 Networking & Radio Optimization

1. **MediaTek MT7921 802.11ax Wi-Fi 6**:
   - **`Wi-Fi PS: ON`**: Enables IEEE 802.11 sleep cycles between beacon DTIM intervals. Reduces NIC draw from ~1.1W to ~0.2W (**saves ~0.8W**).
   - **`Wi-Fi Radio: OFF`**: Disables RF transmitter via `nmcli radio wifi off`, placing the PCIe adapter into D3hot sleep (**saves ~1.2W** when offline).
2. **Bluetooth 5.3**:
   - Controlled via `rfkill block bluetooth` (**saves ~0.4W** when no peripherals are connected).

---

## 🚀 Service Integration & Autostart

The widget runs under systemd user supervision:
- Unit: `~/.config/systemd/user/op-power-widget.service`
- Autostart: Enabled on login (`systemctl --user enable op-power-widget.service`)
- Polling: 2.5s asynchronous telemetry timer
- Instant Toggle: `op widget` or tray icon click invokes StatusNotifierItem activate action.
