# 🚀 op_llm_run: Optimal Local LLM & Autonomous Agent Stack

An engineered, high-throughput local LLM execution engine and agent orchestration stack optimized for consumer GPUs (**NVIDIA RTX 2050 4GB VRAM**) with zero cloud dependencies. Includes a full-stack **Mac-smooth workstation optimizer** for zero-lag desktop responsiveness on 8GB RAM.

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
  - **`orchestrator/power_tune.sh`**: Dynamic AC/Battery power profile switching with GPU D3cold, audio pop fix, and Race-to-Sleep CPPC.
- **Strict Resource Boundaries**:
  - Hard-capped host RAM at **1 GB max (`--memory="1g"`)** per container.
  - Pinned 8 CPU cores (`--cpuset-cpus="0-7"`).
  - VRAM budget optimized for 4GB memory envelopes.

---

## 📁 Repository Layout

```
op_llm_run/
├── README.md                      # Master documentation & quickstart
├── op.sh                          # 👑 Unified CLI control tool (symlinked to /home/vikas/.local/bin/op)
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
│   ├── power_tune.sh              # Dynamic AC vs Battery power profile switcher
│   ├── switch_gpu_mode.sh         # Interactive GPU mode & VRAM orchestrator
│   ├── stop_all.sh                # Graceful container shutdown & VRAM reclaim
│   └── status.sh                  # Live GPU & container telemetry
├── configs/
│   ├── hermes_config.yaml         # Multi-provider Hermes configuration
│   └── hermes.env.example         # Environment template
├── benchmarks/
│   ├── benchmark_spark.py         # Automated inference benchmarking tool
│   └── *.json                     # Verified benchmark results (Spark, Gemma 4, DGPL)
└── docs/
    ├── SYSTEM_OPTIMIZATION.md     # 🧠 Comprehensive workstation tuning reference (NEW)
    ├── ARCHITECTURE.md            # Hardware topology & memory layout
    ├── VRAM_MANAGEMENT_POSTMORTEM.md # 4GB VRAM allocation analysis & post-mortem
    ├── BENCHMARK_ANALYSIS.md      # Performance benchmarks on RTX 2050
    ├── REPRODUCTION_GUIDE.md      # Zero-dependency reproduction runbook
    └── PROVIDERS_AND_DASHBOARD.md # Multi-provider & Web UI guide
```

---

## 👑 Master CLI: `op`

The unified control tool for both system optimization and local LLM orchestration:

```bash
# Apply Mac-smooth 60 FPS desktop tuning & zero-thrash ZRAM (8GB)
op tune

# Start Spark-X2.5-4B CUDA engine (Port 8085) + Hermes Dashboard (Port 9119)
op start spark

# Start Ollama Engine (Port 11434) + Hermes Dashboard (Port 9119)
op start ollama

# Stop all LLM containers & reclaim 100% GPU VRAM + host RAM for pure workstation use
op stop

# Show real-time CPU, GPU VRAM, RAM, ZRAM & container health
op status

# Interactive GPU mode switcher
op switch

# Open Hermes Web Dashboard in browser
op web

# Launch interactive Hermes terminal agent
op cli

# Run automated Spark benchmark suite
op benchmark

# Power Management: Switch to AC Full-Power Profile (45W GPU, Max Boost)
op power ac

# Power Management: Switch to Battery Zero-Lag Efficiency Profile (Race-to-Sleep, D3cold GPU)
op power bat

# Power Management: Live Power & Battery Telemetry
op power status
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
- **irqbalance**: Distributes hardware interrupts across all 12 threads (prevents CPU 0 bottleneck).
- **systemd-oomd**: Userspace anti-freeze watchdog.
- **Font Rendering**: Subpixel RGB + hintslight for Mac-quality crisp text.
- **Browser/Electron**: VA-API hardware video decoding + native Wayland rendering.
- **Audio**: Dynamic `snd_hda_intel.power_save` per power profile (AC=0, Battery=10) + WirePlumber suspend tuning.

> 📖 **Full details**: [`docs/SYSTEM_OPTIMIZATION.md`](docs/SYSTEM_OPTIMIZATION.md)

---

## 🔋 4-Tier Dynamic Power & Super+ Burst Architecture

- **Tier 1: ⚡ AC Full-Power Performance (`op power ac`)**:
  - Full CPU throughput with boost and `performance` EPP on all 12 threads.
  - Maximum 45W NVIDIA RTX 2050 GPU TGP.
  - Audio `power_save=0` — zero pops/clicks on audio resume.
- **Tier 2: 🔋 Battery Balanced Profile (>80% Capacity) (`op power bat`)**:
  - **"Race-to-Sleep" Hardware CPPC (`amd_pstate_epp=balance_performance`)**: Dynamic 50ms CPU boost at 4.5 GHz launches apps instantly, then drops to 400 MHz idle C6 state.
  - **PCIe ASPM Bus Power Saving (`powersave`)**: Forces motherboard PCIe links and NVMe into low-power L1 states (saves ~1.2W).
  - **Global PCI Runtime PM & WiFi Power Save**: Unused PCI devices auto-suspend; dynamic WiFi radio power save (saves ~1.2W).
  - **dGPU Runtime PM (D3cold 0W)**: RTX 2050 suspends to 0W when no LLMs are running; AMD Radeon 660M iGPU (~1.5W) drives desktop.
  - Audio `power_save=10` — 10-second timeout.
- **Tier 3: 🍃 Under 80% Super Power Saving Mode (30%–80%) (`op power super`)**:
  - **AMD EPP (`amd_pstate_epp=balance_power`)**: Hardware CPPC energy-saving curve.
  - **⚡ 5-Second Dynamic Burst**: CPU provides a temporary **5-second turbo burst to 4.2 GHz** on app launch, then immediately drops to **1.2 GHz base clocks (<4.5W)**.
  - **PCIe ASPM (`powersave`) & WiFi Power Save**: Active.
  - **Strict dGPU D3cold (0W)** & Audio `power_save=5`.
- **Tier 4: 🛑 Under 30% Super+ Ultra Eco Mode (`op power super+`)**:
  - **AMD EPP (`amd_pstate_epp=power`)**: Maximum strict energy-conservation CPPC curve.
  - **CPU Boost Disabled (`boost=0`)**: Hard frequency cap at base clock, dropping total CPU wattage from 25W+ to **<3.5W**.
  - **Deep PCIe ASPM (`powersupersave`)**: Deepest L1.2 sub-states for maximum platform endurance.
  - **Strict dGPU D3cold (0W)** & audio instant DAC sleep (`power_save=1`).
  - **Desktop Fluidity Retained**: `nice -5` on compositor guarantees 60 FPS smooth browsing at ultra-low wattage.
- **⚡ On-Demand Turbo Burst (`op power burst [seconds]`)**:
  - Temporarily activates full turbo performance boost for $N$ seconds (default: 5s) before auto-reverting to the active tier.
- **Automated Switching**:
  - **Udev Rule (`/etc/udev/rules.d/99-power-switch.rules`)**: Automatically applies optimal profile on AC plug/unplug.
  - **Systemd Timer (`op-power-auto.timer`)**: Evaluates battery capacity every 2 minutes and auto-switches between Tier 2, Tier 3, and Tier 4 seamlessly.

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
| `~/.config/fontconfig/fonts.conf` | Subpixel RGB typography rendering |
| `/etc/docker/daemon.json` | Docker log rotation (10MB max, 3 files) |
| `/etc/sddm.conf.d/10-wayland.conf` | SDDM X11 greeter config (Wayland greeter unstable with NVIDIA) |
| `/etc/udev/rules.d/50-usb-input-no-autosuspend.rules` | Zero-latency USB HID mouse/keyboard power autosuspend immunity |
| `/etc/udev/rules.d/99-power-switch.rules` | Auto AC/Battery/Super power profile switching on charger events |
| `/etc/systemd/system/op-power-auto.timer` | 2-minute periodic battery monitor (auto-triggers Super Eco Mode at $\le 30\%$) |
| `/etc/modprobe.d/audio_no_powersave.conf` | HDA audio pop/click prevention |
| `/etc/wireplumber/wireplumber.conf.d/51-disable-suspension.conf` | WirePlumber node suspend tuning |

---

## 🚀 Quickstart

### 1. Unified Control
```bash
./op.sh tune
./op.sh start spark
```

### 2. Manual Orchestration
```bash
bash orchestrator/switch_gpu_mode.sh
```

### 3. Live Status & Telemetry
```bash
./op.sh status
./op.sh power status
```

### 4. Stop All Services
```bash
./op.sh stop
```

---

## 📚 Documentation

| Document | Description |
|---|---|
| [`docs/SYSTEM_OPTIMIZATION.md`](docs/SYSTEM_OPTIMIZATION.md) | 🧠 Comprehensive workstation tuning reference with research-validated rationale |
| [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) | Hardware topology & memory layout |
| [`docs/VRAM_MANAGEMENT_POSTMORTEM.md`](docs/VRAM_MANAGEMENT_POSTMORTEM.md) | 4GB VRAM allocation analysis & post-mortem |
| [`docs/BENCHMARK_ANALYSIS.md`](docs/BENCHMARK_ANALYSIS.md) | Performance benchmarks on RTX 2050 |
| [`docs/REPRODUCTION_GUIDE.md`](docs/REPRODUCTION_GUIDE.md) | Zero-dependency reproduction runbook |
| [`docs/PROVIDERS_AND_DASHBOARD.md`](docs/PROVIDERS_AND_DASHBOARD.md) | Multi-provider & Web UI guide |
