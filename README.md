# ⚡ DGPL Power Center: Workstation Hardware Control Plane & Energy Management Stack
<!-- Canonical Engineering SSOT for Linux Battery Optimization, Fan Control & Workstation Performance -->

An engineered, high-performance native Rust power management control center, thermal supervisor, and local LLM execution engine optimized for consumer hybrid laptops (**AMD Ryzen 5 7535HS + NVIDIA GeForce RTX 2050 Mobile**) with zero cloud dependencies. 

Closes the traditional Linux battery drain gap, delivering **13.5+ hours of real-world endurance on a 40.5 Wh battery (<3.0W discharge)**, coupled with a Mac-smooth 60 FPS desktop feel, zero-snapback dual active fan controls, intelligent CPU Auto Power Sync, and dynamic wall-clock exhaustion projections.

---

## 🏛️ 7-Crate Native Rust Workspace Architecture

The entire hardware control plane, desktop UI, tray daemon, and CLI tools are implemented in a high-throughput, memory-safe Rust workspace:

```
crates/
├── op-core/       # 🦀 Hardware Abstraction Layer (HAL): Direct sysfs I/O (<10µs),
│                  #    ACPI EC dual fan control, 1–10 power dial scaling, display modes,
│                  #    dGPU D3cold sleep gate, authentic Wh/W battery telemetry.
├── op-gui/        # 🪟 Slint Liquid-Glass Desktop GUI: Wayland-native compositor dragging,
│                  #    dedicated coalesced fan worker thread, preview bubble tracking,
│                  #    3.0s atomic interaction guard, dual-status badges.
├── op-tray/       # 📌 Native KDE StatusNotifierItem Tray Daemon (ksni): <2.2MB RAM,
│                  #    dedicated power icon (preferences-system-power-symbolic),
│                  #    dynamic Max Turbo fan glyph, wall-clock depletion projections.
├── op-tui/        # 📟 Ratatui 60 FPS Terminal Cockpit: Real-time telemetry dashboard.
├── op-cli/        # ⚡ Unified CLI Orchestrator: Installed to /usr/local/bin/op.
├── op-tune/       # 🧠 Workstation Optimizer: Sysctl, ZRAM, THP, priority scheduling.
└── op-engine/     # 🤖 LLM Container Orchestrator: Spark-X2.5 CUDA & Ollama fleet switcher.
```

---

## ⚡ v3.5 Key Innovations & Architecture Highlights

### 1. 2-Tier In-Memory ACPI AML Caching & Laptop EC D-State Shield (`DGPL-LAW-EC-ACPI-001`)
- **Embedded Controller D-State Bottleneck**: Probing `/sys/class/power_supply/ACAD/online` takes ~86ms, and `BAT0/status` takes ~204ms due to HP BIOS ACPI AML embedded controller handshakes over LPC/eSPI. High-frequency sysfs queries previously stalled threads in uninterruptible sleep (`Dsl`), artificially inflating CPU load averages to 1.5+.
- **In-Memory RwLock Caching**: Implemented `CACHED_AC` (2000ms TTL) and `CACHED_BATTERY` (5000ms TTL) in `op-core::power`. Normal telemetry queries return instantly in `<0.001ms` from RAM with zero ACPI bus access.
- **Instant Hardware Invalidation**: `PowerController::invalidate_hardware_cache()` immediately flushes the cache upon genuine AC connect/disconnect events or user dial changes.

### 2. Event-Driven Linux Netlink & eventfd Watcher Architecture (`DGPL-LAW-WATCHER-001`)
- **Elimination of Polling Loops**: `op-tray` replaced continuous 1000ms polling with `PowerEventListener` using raw `AF_NETLINK` (`NETLINK_KOBJECT_UEVENT`) and `eventfd` mouse-hover channels.
- **Uevent Classification & 10s Battery Throttling**: AC adapter events wake the daemon immediately (<1ms), while kernel 1-second battery change notifications (`BAT0`) are throttled to at most once per 10–15s when unhovered, absorbing intermediate packets directly in `libc::poll`.
- **Pure Read-Only D-Bus Introspection**: Purged side-effecting `mark_hover_active()` calls from StatusNotifierItem getters (`tool_tip()`, `menu()`), eliminating an infinite 30+ wakeups/sec recursion loop. Idle CPU dropped from 15%–25% down to **< 0.1%** in sleep (`S`) state.

### 3. Strict Manual Dial Lock Invariant & Dynamic UI Auto Display
- **Persistent User Lock**: Selecting a dial level explicitly (e.g. `op power 10`) atomically locks the system into `"manual"` policy. AC transitions honor the user's manual dial lock without overriding or reverting to auto presets.
- **Dynamic Auto Status Display**: The Slint liquid-glass UI clearly highlights policy vs live hardware:
  - Under Manual Lock: `Level X: <Name> (Manual Lock)` with amber/red accent and `🔒 Manual Lock · <Watts>`.
  - Under Auto Policy on AC: `Level 10: <Name> (Auto AC Active)` with green accent and `⚡ Auto Sync AC · 45W+`.
  - Under Auto Policy on Battery: `Level 5: <Name> (Auto Battery Active)` with green accent and `🔋 Auto Sync Bat · ~ 5.0W`.
- **AMD CPPC Boost Detection**: Accurately detects Zen 3+ boost clocks up to 4.55 GHz / 4.60 GHz via `amd_pstate_max_freq`, dynamically toggling CPU boost for max performance profiles.

### 4. Fan Slider Coalescing Worker Thread (`DGPL-LAW-FAN-002`)
- **ACPI EC Serialization Invariant**: Reading HP WMI hwmon tachometers across the LPC/eSPI bus consumes $\approx 325\text{ms}$ per register. High-refresh GUI sliders generating 30–60 events/second previously flooded the kernel driver mutex (`hp-wmi.c`), causing 10–15 second UI freezes.
- **Dedicated Background Worker**: Spawning detached threads on slider drags is completely eliminated. A single dedicated thread with an `Arc<Mutex<Option<FanCommand>>>` and `Condvar` coordinates all hardware requests.
- **45ms Trailing-Edge Debouncing**: Rapid cursor movements update a single pending command slot in memory. The worker sleeps for 45ms before flushing to sysfs, reducing 50+ rapid drag events to exactly **1** hardware write (<50ms total latency).
- **Atomic Interaction Guard**: An atomic timestamp (`LAST_USER_FAN_INTERACTION_MS` with a 3.0s grace window) and busy flag (`FAN_IS_APPLYING`) block the 1-second telemetry timer from overwriting in-flight user adjustments. The UI features a real-time amber glow badge (`⏳ Syncing EC...`) during active hardware writes.

### 5. Subsystem Policy Isolation & Dynamic Wall-Clock Depletion
- **Policy Decoupling (`DGPL-LAW-SYS-001`)**: Adjusting CPU power dials strictly preserves the `Auto Sync` display policy (40Hz Bat / 60Hz AC) when configured, rather than overriding it to a fixed 60Hz.
- **Exact Wall-Clock Depletion**: Computes exact finish times (`⏱ Empty at ~HH:MM PM` or `⚡ Full at ~HH:MM PM`) rendered in GUI Card 1, tray tooltips, and menu headers.

---

## ⚡ 1–10 Calibrated Power Scaling Dial Matrix

```
                        1–10 POWER SCALING DIAL MATRIX & CALIBRATED HARDWARE CURVES
 ┌───────┬──────────────────────┬─────────────┬───────────┬─────────────┬──────────────┬──────────────┬───────────────┐
 │ Level │ Name / Profile       │ Target Pwr  │ AMD EPP   │ CPU Boost   │ Display Hz   │ dGPU TGP     │ Primary Use   │
 ├───────┼──────────────────────┼─────────────┼───────────┼─────────────┼──────────────┼──────────────┼───────────────┤
 │   1   │ Emergency Ultra-Eco  │ < 3.0 W     │ power     │ 1.50 GHz    │ 40 Hz        │ 0W (D3cold)  │ Battery Auto  │
 │   2   │ Deep Battery Eco     │ ~ 3.5 W     │ power     │ 1.80 GHz    │ 40 Hz        │ 0W (D3cold)  │ Manual Dial   │
 │   3   │ Smooth Battery       │ ~ 4.0 W     │ power     │ 2.20 GHz    │ 40 Hz        │ 0W (D3cold)  │ Manual Dial   │
 │   4   │ Balanced Light       │ ~ 4.5 W     │ bal_power │ 2.60 GHz    │ 40 Hz        │ 0W (D3cold)  │ Manual Dial   │
 │   5   │ Eco Default          │ ~ 5.0 W     │ bal_power │ 3.00 GHz    │ Auto (40/60) │ 0W (D3cold)  │ Manual Dial   │
 │   6   │ Performance Light    │ ~ 7.0 W     │ bal_perf  │ 3.30 GHz    │ 60 Hz        │ 0W (D3cold)  │ Manual Dial   │
 │   7   │ Workstation Eco      │ ~ 12.0 W    │ bal_perf  │ 3.60 GHz    │ 60 Hz        │ 30W TGP      │ Heavy Battery │
 │   8   │ Turbo High           │ ~ 25.0 W    │ bal_perf  │ 4.00 GHz    │ 60 Hz        │ 35W TGP      │ High Compute  │
 │   9   │ Pro Compute          │ ~ 35.0 W    │ perf      │ 4.30 GHz    │ 60 Hz        │ 40W TGP      │ Extreme Tasks │
 │  10   │ AC Max Unleashed     │ ~ 45.0 W+   │ perf      │ 4.55 GHz    │ 60 Hz        │ 45W Max TGP  │ AC Auto / Live│
 └───────┴──────────────────────┴─────────────┴───────────┴─────────────┴──────────────┴──────────────┴───────────────┘
```

---

## 🚀 Unified CLI Reference: `op`

The unified Rust binary at `/usr/local/bin/op` provides instant, unprivileged hardware controls:

### Workstation GUI, Tray & TUI
```bash
op widget            # Toggle / display floating Slint Liquid-Glass Control Center
op tray              # Launch native KDE StatusNotifierItem background tray applet
op tui               # Launch Ratatui 60 FPS interactive terminal telemetry cockpit
```

### Power Dial & Battery Control
```bash
op power 1..10       # Instant precision dial scaling (Level 1 <3W to Level 10 45W+)
op power auto        # Engage intelligent charger sync (Level 10 on AC / Level 1 on Bat)
op power ac          # Direct alias for Level 10 (AC Max Unleashed 4.55 GHz)
op power bat         # Direct alias for Level 1 (Ultra-Eco 1.50 GHz)
op power status      # Query live power policy, discharge wattage, and battery health
```

### Dual Active Fan Control
```bash
op fan status        # Display live dual RPM, PWM registers, and wattage draw
op fan auto          # Restore dynamic BIOS EC thermal curve
op fan silent        # Force 0 RPM silent mode (low-power profile)
op fan max           # Force 100% Max Turbo Boost cooling
op fan 35            # Set quiet 35% manual PWM curve (~0.6W fan power)
op fan 70            # Set high 70% manual PWM curve (~2.8W fan power)
op fan <0..100>      # Set arbitrary PWM speed percentage
```

### Display Refresh Rate & GPU Gate
```bash
op refresh auto      # Dynamic refresh rate sync (40 Hz on Battery / 60 Hz on AC)
op refresh 60        # Lock display panel to 60 Hz
op refresh 40        # Lock display panel to 40 Hz (saves ~0.8W)
op gpu clean         # Terminate GPU compute applications to enforce 0.0W D3cold sleep
```

### Telemetry & Thermals
```bash
op telemetry         # Human-readable summary of CPU, thermals, fans, battery & GPU
op telemetry --json  # Machine-readable JSON telemetry stream for scripts and widgets
op temp              # Live sensors: CPU package, iGPU, dGPU, NVMe SSD, DDR5 & Wi-Fi
op status            # Quick status overview
```

### System Tuning & Local LLMs
```bash
op tune              # Apply Mac-smooth 60 FPS desktop sysctl, ZRAM & priority rules
op start spark       # Launch Spark-X2.5-4B CUDA engine (Port 8085) + Hermes (Port 9119)
op start ollama      # Launch Ollama GPU Fleet (Port 11434)
op stop              # Stop all LLM containers and reclaim 100% VRAM + RAM
```

---

## 🛠️ Systemd User Service Integration

The persistent background widget and system tray daemon operate seamlessly as an unprivileged user service:

- **Service File**: `~/.config/systemd/user/op-power-widget.service`
- **Binary Executable**: `/usr/local/bin/op-rust` (or `/usr/local/bin/op widget`)
- **Management Commands**:
  ```bash
  systemctl --user status op-power-widget.service
  systemctl --user restart op-power-widget.service
  journalctl --user -u op-power-widget.service -f
  ```

---

## 🧪 Empirical Multi-Vector Edge-Case Verification

The codebase includes an exhaustive 5-dimension test harness validating hardware invariants:

```bash
cd /save_data/projects/op_llm_run/crates/op-core
cargo test --test verify_edge_cases
```

- **Vector 1: Negative & Boundary Tests**: Out-of-bounds power dials, invalid fan PWM limits, malformed refresh rates.
- **Vector 2: Idempotency Invariant**: $f(f(x)) \equiv f(x)$ verified across all hardware controllers.
- **Vector 3: Rapid Command Coalescing**: Stress-testing rapid fan slider events without ACPI driver mutex starvation.
- **Vector 4: JSON Telemetry & Schema Integrity**: Verifying valid UTF-8, complete schema fields, and accurate calculations.
- **Vector 5: Test Teardown Hygiene**: Validating that runtime state files are sanitized after test execution.

---

## 🤝 Upstream Kernel Driver Patch

This repository contains the out-of-tree kernel driver patch fixing fan control on the 2024 HP Victus 15 (`8C30` board whitelist):
- Patch: [`drivers/hp-wmi-patch/0001-platform-x86-hp-wmi-Add-HP-Victus-15-fb1xxx-board-8C.patch`](drivers/hp-wmi-patch/0001-platform-x86-hp-wmi-Add-HP-Victus-15-fb1xxx-board-8C.patch)
- Submission Guide: [`docs/UPSTREAM_KERNEL_CONTRIBUTION_GUIDE.md`](docs/UPSTREAM_KERNEL_CONTRIBUTION_GUIDE.md)

---
*© 2026 Durbhasi Gurukulam Private Limited (DGPL). All rights reserved.*
