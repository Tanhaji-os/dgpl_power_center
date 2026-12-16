# Developer Onboarding & Architecture Guide — OP Workstation Suite

Welcome to **OP Workstation Suite** (`op_llm_run`). This document provides instructions for developers cloning, developing, and running the project across any modern Linux distribution.

---

## 🏗️ 1. Project Architecture

OP is structured as a modular Rust Cargo workspace located in `crates/`:

| Crate | Directory | Purpose |
|---|---|---|
| **`op-core`** | `crates/op-core/` | Low-level Hardware Abstraction Layer (HAL) for cpufreq dial (1–10), battery telemetry, thermal sensing, dynamic refresh rates, discrete GPU D3cold sleep, PCIe per-slot gating, and peripheral shields. |
| **`op-tune`** | `crates/op-tune/` | Kernel sysctl and ZRAM tuning engine for Mac-smooth 60 FPS desktop responsiveness. |
| **`op-engine`** | `crates/op-engine/` | Dockerized LLM inference orchestrator (Spark llama-server CUDA + Ollama). |
| **`op-tui`** | `crates/op-tui/` | High-refresh-rate terminal UI dashboard (Ratatui). |
| **`op-tray`** | `crates/op-tray/` | Native StatusNotifierItem (KDE / Freedesktop) system tray icon daemon. |
| **`op-gui`** | `crates/op-gui/` | Modern native Liquid-Glass desktop GUI built with Slint UI. |
| **`op-cli`** | `crates/op-cli/` | Master command-line orchestrator (`op`). |

---

## ⚡ 2. Quickstart (Clone & Run in 60 Seconds)

```bash
# 1. Clone repository
git clone https://github.com/Tanhaji-os/dgpl_power_center.git
cd dgpl_power_center

# 2. Run automated test suite
make test

# 3. Build optimized release binaries
make build-release

# 4. Install for current user (no sudo required)
./install.sh --user
```

---

## 📦 3. System Prerequisites by Distribution

OP runs on **any Linux distribution and any hardware** (laptops, desktops, VMs). Ensure standard development tools are installed:

### Arch Linux / Manjaro / EndeavourOS
```bash
sudo pacman -S --needed base-devel rust cargo libx11 libxkbcommon wayland pipewire wireplumber iw
```

### Ubuntu / Debian / Pop!_OS
```bash
sudo apt-get update
sudo apt-get install -y build-essential pkg-config libx11-dev libxkbcommon-dev libwayland-dev pipewire wireplumber iw
```

### Fedora / RHEL
```bash
sudo dnf install -y gcc pkg-config libX11-devel libxkbcommon-devel wayland-devel pipewire-utils iw
```

### openSUSE Tumbleweed / Leap
```bash
sudo zypper install -y gcc pkg-config libX11-devel libxkbcommon-devel wayland-devel pipewire-tools iw
```

---

## 🧪 4. Testing & Verification Standard

OP enforces rigorous empirical testing across 7 core dimensions. All tests must execute live code against authentic hardware or virtualized registers:

```bash
# Run tests with single-threaded execution to prevent concurrent hardware register races
cargo test --manifest-path crates/Cargo.toml -- --test-threads=1

# Or simply:
make test
```

### The 7 Edge-Case Verification Dimensions
1. **Dimension 1 (Boundary & Negative)**: Invalid power levels (0, 11, 255) and invalid refresh rates fail safely without crashes.
2. **Dimension 2 (Idempotency)**: Calling set operations repeatedly produces consistent hardware state ($f(f(x)) = f(x)$).
3. **Dimension 3 (Dynamic Hardware Discovery)**: Panel outputs, batteries (or desktop AC mode), GPUs, and thermal zones are detected dynamically without hardcoded sysfs paths.
4. **Dimension 4 (Persistence & Sync)**: Multi-tier persistence ($XDG_RUNTIME_DIR + /tmp) stays strictly in sync with hardware state.
5. **Dimension 5 (Telemetry Performance)**: Full hardware status query loop executes in $<400\text{ms}$ (1s loop budget).
6. **Dimension 6 (Sensors Shield)**: Microphone mute, camera interface kill/bind, geolocation block, and bluetooth radio controls operate safely.
7. **Dimension 7 (PCIe Granular Management)**: Per-device PCIe runtime power states (Ethernet, SD Card, Wi-Fi 6, Discrete GPU, USB) transition gracefully.

---

## 🖥️ 5. Multi-DE & Multi-Hardware Compatibility Invariants

- **Desktop Environments**:
  - **KDE Plasma**: Dynamic refresh rates switch via `kscreen-doctor`.
  - **Hyprland / Sway**: Dynamic refresh rates switch via `wlr-randr`.
  - **GNOME / XFCE / X11**: Refresh rates switch via `xrandr`.
  - **Headless / VMs**: Degrades gracefully and records user power mode without crashing.
- **Hardware Topology**:
  - **Laptops**: Dynamically locates `BAT0` / `BAT1` and computes real-time Wh battery energy.
  - **Desktops / VMs**: Recognizes absence of battery power supplies and defaults to AC Online mode.
  - **NVIDIA GPU**: Detects vendor `0x10de` dynamically and controls D3cold sleep; if missing, reports `offline` without panicking.
  - **Fans**: Probes vendor HP WMI sysfs nodes, falls back to generic ACPI hwmon fans, and defaults to BIOS auto curve if no controllable fans exist.

---

## 🌿 6. Git Workflow & Contributing

- **Default Development Branch**: `save-dev`
- **Pinned Committer Identity**:
  ```bash
  git config user.name "your-github-username"
  git config user.email "support@durbhasigurukulam.com"
  ```
- **Promotion Pipeline**: `feature branch` $\to$ `save-dev` $\to$ `dev` $\to$ `main` $\to$ `save-dev-safe`
- **Zero Binary Clutter**: Never commit compiled binaries, `.gguf` weights, or files $>50\text{MB}$ to Git.

---

## 🏢 7. Corporate Identity & Legal SSOT

- **Entity**: Durbhasi Gurukulam Private Limited (DGPL)
- **Jurisdiction**: Jaipur, Rajasthan, Bharat (India)
- **Support**: `support@durbhasigurukulam.com`
