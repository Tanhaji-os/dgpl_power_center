# 🚀 op_llm_run: Optimal Local LLM & Autonomous Agent Stack

An engineered, high-throughput local LLM execution engine and agent orchestration stack optimized for consumer GPUs (**NVIDIA RTX 2050 4GB VRAM**) with zero cloud dependencies. Includes a full-stack **Mac-smooth workstation optimizer** with a **1–10 Calibrated Power Scaling Dial**, **Thermal Guard**, and **reboot auto-reset** for zero-lag desktop responsiveness on 8GB RAM.

---

## ⚡ Key Capabilities

- **Inference Engines**:
  - **`engines/llama-cpp`**: Bleeding-edge CUDA server supporting `spark2_5` GGUF architecture with 64K context window and Flash Attention.
  - **`engines/ollama`**: Dynamic LRU GPU model switcher hosting Qwen 3.5, Granite 4, Ministral, and Olmo fleets.
- **Autonomous Agent Layer**:
  - **`agents/hermes-agent`**: Multi-stage Debian latest container with Node 26 SPA Dashboard (`http://127.0.0.1:9119`) and full CLI REPL.
- **Intelligent GPU Orchestrator**:
  - **`orchestrator/switch_gpu_mode.sh`**: Single-command VRAM mode switcher (Dedicated Spark, Dedicated Ollama, Hybrid Split VRAM).
- **Mac-Smooth Workstation Optimizer**:
  - **`orchestrator/system_tune.sh`**: Kernel sysctl, ZRAM, THP, zswap elimination, priority scheduling, and systemd-oomd anti-freeze.
  - **`orchestrator/power_tune.sh`**: 1–10 Calibrated Power Scaling Dial, Named Profiles (`ac`, `bat`, `super`, `super+`), Thermal Guard telemetry, and tmpfs reboot auto-reset.
- **Strict Resource Boundaries**:
  - Hard-capped host RAM at **1 GB max (`--memory="1g"`)** per container.
  - Pinned 8 CPU cores (`--cpuset-cpus="0-7"`).
  - VRAM budget optimized for 4GB memory envelopes.

---

## 📁 Repository Layout

```
op_llm_run/
├── README.md                      # Master documentation & quickstart
├── op.sh                          # 👑 Unified CLI control tool (symlinked to /usr/local/bin/op)
├── .gitignore                     # Git ignore rules for models, weights, env
├── agents/
│   └── hermes-agent/
│       ├── Dockerfile.debian      # Multi-stage Debian latest + Node 26 + UV build
│       ├── run_hermes.sh          # Interactive CLI launcher
│       └── run_hermes_web.sh      # Web Dashboard launcher (Port 9119)
├── engines/
│   ├── llama-cpp/
│   │   └── run_spark_gpu.sh       # Spark-X2.5-4B CUDA llama-server launcher (Port 8085)
│   └── ollama/
│       └── run_ollama_gpu.sh      # Ollama Fleet GPU runner (Port 11434)
├── orchestrator/
│   ├── system_tune.sh             # Mac-smooth kernel/memory/priority optimizer
│   ├── power_tune.sh              # 1–10 Power Dial, named profiles, auto & thermals
│   ├── switch_gpu_mode.sh         # Interactive GPU mode & VRAM orchestrator
│   ├── stop_all.sh                # Graceful container shutdown & VRAM reclaim
│   └── status.sh                  # Live GPU, telemetry & container reporter
├── configs/
│   ├── hermes_config.yaml         # Multi-provider Hermes configuration
│   └── hermes.env.example         # Environment template
├── benchmarks/
│   ├── benchmark_spark.py         # Automated inference benchmarking tool
│   └── *.json                     # Verified benchmark results (Spark, Gemma 4, DGPL)
├── drivers/
│   └── hp-wmi-patch/              # 🌪️ Out-of-tree HP WMI Dual Fan & ACPI Profile driver
│       ├── hp-wmi.c               # Patched driver adding Victus Board 8C30 whitelist
│       ├── Makefile               # Kernel build script with updates/ target
│       ├── 0001-platform-x86-*.patch # Upstream-ready kernel patch
│       └── README.md              # Driver compilation & sysfs guide
└── docs/
    ├── POWER_MANAGEMENT_AND_BATTERY_ARCHITECTURE.md # 🔋 Full hardware power & battery guide
    ├── UPSTREAM_KERNEL_CONTRIBUTION_GUIDE.md        # 🐧 Kernel upstream submission runbook
    ├── SYSTEM_OPTIMIZATION.md     # 🧠 Comprehensive workstation tuning reference
    ├── ARCHITECTURE.md            # Hardware topology & memory layout
    ├── VRAM_MANAGEMENT_POSTMORTEM.md # 4GB VRAM allocation analysis & post-mortem
    ├── BENCHMARK_ANALYSIS.md      # Performance benchmarks on RTX 2050
    ├── REPRODUCTION_GUIDE.md      # Zero-dependency reproduction runbook
    └── PROVIDERS_AND_DASHBOARD.md # Multi-provider & Web UI guide
```

---

## 👑 Master CLI: `op`

The unified control tool for system optimization, power tuning, thermals, and local LLM orchestration:

```bash
# Apply Mac-smooth 60 FPS desktop tuning & zero-thrash ZRAM (8GB)
op tune

# Show real-time hardware thermals (CPU Tctl, iGPU, dGPU, NVMe, DDR5 RAM, Wi-Fi & TjMax headroom)
op temp

# Show real-time CPU, GPU VRAM, RAM, ZRAM, Power Dial & container health
op status

# 1–10 Calibrated Power Scaling Dial
op power 1..10       # Level 1 (Ultra-Eco <3W) to Level 10 (Max Unleashed 45W)
op power ac          # Level 10: AC full-power profile (45W GPU, Max Boost)
op power bat         # Level 6: Battery balanced profile (>80% Race-to-Sleep)
op power super       # Level 5: Super Power Saving profile (30-80% / 5s burst)
op power super+      # Level 3: Super+ Ultra Eco profile (<30% / <3.5W)
op power auto        # Auto-tune by charger & battery capacity (auto-resets on reboot)
op power reset       # Reset power profile to dynamic auto mode
op power burst [sec] # Trigger temporary turbo boost (default: 5 seconds)
op power status      # Show live power source, battery discharge wattage & CPU EPP

# Dual Active Fan Control (HP Victus 15 Patched EC WMI Driver)
op fan status        # Query live dual RPM, PWM values and ACPI platform profile
op fan auto          # Restore dynamic BIOS thermal curve
op fan silent        # Engage 0 RPM silent mode (low-power profile)
op fan max           # Engage 100% Max Turbo Boost
op fan <0..100>      # Set manual fan speed percentage (0–100%)

# Start Spark-X2.5-4B CUDA engine (Port 8085) + Hermes Dashboard (Port 9119)
op start spark

# Start Ollama Engine (Port 11434) + Hermes Dashboard (Port 9119)
op start ollama

# Stop all LLM containers & reclaim 100% GPU VRAM + host RAM for pure workstation use
op stop

# Interactive GPU mode switcher
op switch

# Open Hermes Web Dashboard in browser
op web

# Launch interactive Hermes terminal agent
op cli

# Run automated Spark benchmark suite
op benchmark
```

---

## ⚡ Mac-Smooth Workstation Optimization (60 FPS & Zero Swap Thrash)

For seamless multi-hour multitasking (Brave browser with 20+ tabs, IDE, terminal, Dolphin file manager, 4K video) alongside background LLM inference:

- **ZRAM 8.0 GiB (`ram * 1.0`) with `zstd`**: In-RAM compression eliminates slow NVMe disk swap page faults (`kswapd0` disk thrashing). zswap disabled to prevent double-compression memory waste.
- **Consolidated Sysctl** (14 kernel parameters tuned):
  - `vm.swappiness = 15` — favors physical RAM for active GUI applications.
  - `vm.vfs_cache_pressure = 50` — retains directory & file tree metadata in RAM.
  - `vm.watermark_boost_factor = 0` — eliminates memory allocation micro-stutters.
  - `vm.page-cluster = 0` & `vm.compaction_proactiveness = 0` — optimized for ZRAM compression.
  - `kernel.split_lock_mitigate = 0` — eliminates 100μs+ CPU stalls from Chromium/Electron.
  - `net.ipv4.tcp_fastopen = 3` — saves 1 RTT on HTTPS connections.
- **Filesystem**: ext4 `noatime` mount — eliminates unnecessary inode writes, extends SSD lifespan.
- **CPU & I/O Priority Scheduling**:
  - Desktop interactive apps (`kwin_wayland`, `plasmashell`, `pipewire`, `brave`, `dolphin`) → `nice -n -5`, best-effort IO.
  - Background LLMs and Docker containers → `nice -n 10`, idle IO.
- **Input Immunity & Swap Exclusion**:
  - `MemoryLow=256M` for `kwin_wayland` and `MemoryLow=128M` for `plasmashell` prevents kernel page eviction under load.
  - `kernel.sched_wakeup_granularity_ns = 500000` (0.5ms preemption) for instant input responsiveness.
  - USB HID autosuspend permanently disabled for zero mouse/keyboard wakeup lag.
- **irqbalance**: Distributes hardware interrupts across all 12 threads (prevents CPU 0 bottleneck).
- **systemd-oomd**: Userspace anti-freeze watchdog.
- **Font Rendering**: Subpixel RGB + hintslight for Mac-quality crisp text.
- **Browser/Electron**: VA-API hardware video decoding + native Wayland rendering.
- **Audio**: Dynamic `snd_hda_intel.power_save` per power profile (AC=0, Battery=10) + WirePlumber suspend tuning.

> 📖 **Full details**: [`docs/SYSTEM_OPTIMIZATION.md`](docs/SYSTEM_OPTIMIZATION.md)

---

## 🔋 1–10 Calibrated Power Scaling Dial, Auto & Thermal Guard

```
                       1–10 POWER SCALING DIAL MATRIX & CALIBRATED POWER CURVES
 ┌───────┬──────────────────────┬─────────────┬───────────┬─────────────┬──────────────┬──────────────┬───────────────┐
 │ Level │ Name / Profile       │ Target Pwr  │ AMD EPP   │ CPU Boost   │ PCIe ASPM    │ dGPU TGP     │ Auto-Trigger  │
 ├───────┼──────────────────────┼─────────────┼───────────┼─────────────┼──────────────┼──────────────┼───────────────┤
 │   1   │ Emergency Ultra-Eco  │ < 3.0 W     │ power     │ 0 (Off)     │ powersupersav│ 0W (D3cold)  │ Battery ≤ 15% │
 │   2   │ Deep Battery Eco     │ ~ 3.5 W     │ power     │ 0 (Off)     │ powersupersav│ 0W (D3cold)  │ Manual Dial   │
 │   3   │ Super+ Eco (super+)  │ ~ 4.0 W     │ power     │ 0 (Off)     │ powersupersav│ 0W (D3cold)  │ Battery 16–30%│
 │   4   │ Adaptive Eco Short   │ ~ 4.5 W     │ bal_power │ 1 (3s burst)│ powersave    │ 0W (D3cold)  │ Manual Dial   │
 │   5   │ Super Eco (super)    │ ~ 5.5 W     │ bal_power │ 1 (5s burst)│ powersave    │ 0W (D3cold)  │ Battery 31–80%│
 │   6   │ Balanced Bat (bat)   │ ~ 7.0 W     │ bal_perf  │ 1 (4.5GHz)  │ powersave    │ 0W (D3cold)  │ Battery > 80% │
 │   7   │ Heavy Battery Pro    │ ~ 12.0 W    │ bal_perf  │ 1 (4.5GHz)  │ powersave    │ 30W TGP      │ Manual Dial   │
 │   8   │ AC Silent & Cool     │ ~ 20.0 W    │ bal_perf  │ 1 (4.5GHz)  │ default      │ 35W TGP      │ Manual Dial   │
 │   9   │ AC High Performance  │ ~ 35.0 W    │ perf      │ 1 (4.5GHz)  │ default      │ 40W TGP      │ Manual Dial   │
 │  10   │ AC Unleashed (ac)    │ ~ 45.0 W    │ perf      │ 1 (Max)     │ default      │ 45W Max TGP  │ AC Plugged In │
 └───────┴──────────────────────┴─────────────┴───────────┴─────────────┴──────────────┴──────────────┴───────────────┘
```

- **Reboot Auto-Reset (`/run/op-power-mode`)**: Manual power levels live in ephemeral tmpfs and automatically reset to intelligent `auto` on reboot.
- **Thermal Guard (`op temp`)**: Live multi-sensor tracking for CPU package, iGPU, dGPU, NVMe SSD, DDR5 RAM, and Wi-Fi.
- **Dynamic 5s Burst (`op power burst [sec]`)**: Temporary boost for compilation or instant app launches.
- **Autonomous Sync**: `op-power-auto.timer` updates battery curves every 2 minutes without user intervention.

---

## 🛡️ System Configuration Files

| File | Purpose |
|---|---|
| `~/.config/brave-flags.conf` | VA-API hardware accel + RAM optimization for Brave |
| `~/.config/chrome-flags.conf` | VA-API hardware accel + RAM optimization for Google Chrome |
| `~/.config/chromium-flags.conf` | VA-API hardware accel + RAM optimization for Chromium |
| `~/.config/electron-flags.conf` | Native Wayland rendering + low-RAM flags for Electron apps |
| `~/.config/environment.d/10-memory.conf` | System-wide GLIBC heap compaction (`ARENA_MAX=2`, instant RAM trim) |
| `~/.mozilla/firefox/*/user.js` | Firefox in-RAM cache cap (64MB) + aggressive tab unloader |
| `~/.config/systemd/user/plasma-kwin_wayland.service.d/override.conf` | KWin Wayland swap immunity (`MemoryLow=256M`) & real-time scheduling (`SCHED_RR`) |
| `~/.config/systemd/user/plasma-plasmashell.service.d/override.conf` | Plasmashell memory protection (`MemoryLow=128M`) & priority scheduling |
| `~/.config/kscreenlockerrc` | Lock screen bypass on resume (`LockOnResume=false`, `Autolock=false`) |
| `~/.config/ksmserverrc` | Session restore storm elimination (`loginMode=emptySession`) |
| `~/.local/share/applications/op-*.desktop` | Desktop app shortcuts for Turbo Sleep, Fast Hibernate & Telemetry |
| `/usr/lib/systemd/system-sleep/mt7921e-fix` | Automated MediaTek MT7921 driver unload/reload on sleep/wake |
| `/etc/systemd/system.conf.d/00-watchdog-timeout.conf` | Zero-hang 5s stop timeout (`DefaultTimeoutStopSec=5s`) & watchdog disable |
| `/etc/systemd/sleep.conf.d/00-custom.conf` | Pure S4 direct-shutdown hibernation (`HibernateMode=shutdown`) |
| `/etc/tmpfiles.d/00-hibernation.conf` | Uncapped image size (`/sys/power/image_size = 0`) & shutdown disk mode |
| `/etc/sddm.conf.d/autologin.conf` | SDDM instantaneous auto-login (`User=vikas`, `Session=plasma.desktop`) |
| `/etc/sddm.conf.d/10-wayland.conf` | SDDM X11 greeter config (Wayland greeter unstable with NVIDIA) |
| `/etc/modprobe.d/mt7921.conf` | MediaTek MT7921 PCIe ASPM disable (`disable_aspm=Y`) |
| `/etc/modprobe.d/nvidia-pm.conf` | NVIDIA VRAM allocation preservation (`NVreg_PreserveVideoMemoryAllocations=1`) |
| `/etc/modprobe.d/blacklist-watchdog.conf` | Blacklist AMD SP5100 watchdog timer (`sp5100_tco,iTCO_wdt`) |
| `/etc/udev/rules.d/50-usb-input-no-autosuspend.rules` | Zero-latency USB HID mouse/keyboard power autosuspend immunity |
| `/etc/udev/rules.d/99-power-switch.rules` | Auto AC/Battery/Super power profile switching on charger events |
| `/etc/systemd/system/op-power-auto.timer` | 2-minute periodic battery monitor (auto-triggers Super Eco Mode at $\le 30\%$) |
| `/etc/modprobe.d/audio_no_powersave.conf` | HDA audio pop/click prevention |
| `/etc/wireplumber/wireplumber.conf.d/51-disable-suspension.conf` | WirePlumber node suspend tuning |

---

## 🚀 Quickstart

```bash
# 1. Launch interactive power & workstation menu
op
op menu

# 2. Liquid-Glass GUI & Terminal TUI
op widget      # Launch/toggle floating Liquid-Glass Power Control Center & Tray Icon
op tui         # Launch interactive curses Terminal Power Dashboard

# 3. Fast Sleep & Hibernation
op sleep       # Mac-style instant sleep (<0.5s wake via lid/key, ~0.1W)
op hibernate   # Windows-style 0W zero-drain NVMe swap hibernation (~2.5s resume)
op hybrid      # Hybrid sleep (RAM instant wake + NVMe swap safety backup)
op boot-stats  # View bootloader, kernel, initrd & userspace startup timings

# 4. Precision Power Dial & Hardware Knobs
op power 1..10 # 1=Ultra-Eco <3W → 10=Max Unleashed 45W
op power auto  # Adaptive battery curve (16-30%=Level 3, 31-80%=Level 5, >80%=Level 6)
op refresh     # Display refresh rate: auto, 60, or 40
op wifi        # Wi-Fi 802.11 power saving: auto, on, off
op wifi-radio  # Hardware Wi-Fi RF radio: on, off
op bt          # Bluetooth radio: on, off, toggle
op gpu clean   # Terminate GPU compute apps to engage 0.0W D3cold sleep
op temp        # Live CPU, GPU, NVMe, DDR5 & Wi-Fi thermals

# 5. Local LLM Engines & Agents
op start spark # Launch Spark-X2.5-4B CUDA engine (Port 8085) + Hermes Dashboard (Port 9119)
op web         # Open Hermes Web UI in browser
op cli         # Launch terminal agent CLI
op stop        # Stop all containers & reclaim 100% VRAM + RAM
```

---

## 📚 Documentation

| Document | Description |
|---|---|
| [`docs/POWER_MANAGEMENT_AND_BATTERY_ARCHITECTURE.md`](docs/POWER_MANAGEMENT_AND_BATTERY_ARCHITECTURE.md) | 🔋 Comprehensive battery optimization, 1–10 dial, refresh rate, and GPU D3cold architecture |
| [`docs/SYSTEM_OPTIMIZATION.md`](docs/SYSTEM_OPTIMIZATION.md) | 🧠 Comprehensive workstation tuning reference with research-validated rationale |
| [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) | Hardware topology & memory layout |
| [`docs/VRAM_MANAGEMENT_POSTMORTEM.md`](docs/VRAM_MANAGEMENT_POSTMORTEM.md) | 4GB VRAM allocation analysis & post-mortem |
| [`docs/BENCHMARK_ANALYSIS.md`](docs/BENCHMARK_ANALYSIS.md) | Performance benchmarks on RTX 2050 |
| [`docs/REPRODUCTION_GUIDE.md`](docs/REPRODUCTION_GUIDE.md) | Zero-dependency reproduction runbook |
| [`docs/PROVIDERS_AND_DASHBOARD.md`](docs/PROVIDERS_AND_DASHBOARD.md) | Multi-provider & Web UI guide |
