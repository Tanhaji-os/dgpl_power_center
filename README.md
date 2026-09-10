# 🚀 op_llm_run: Optimal Local LLM & Autonomous Agent Stack

An engineered, high-throughput local LLM execution engine and agent orchestration stack optimized for consumer GPUs (**NVIDIA RTX 2050 4GB VRAM**) with zero cloud dependencies.

---

## ⚡ Key Capabilities

- **Inference Engines**:
  - **`engines/llama-cpp`**: Bleeding-edge CUDA server supporting `spark2_5` GGUF architecture with 64K context window and Flash Attention.
  - **`engines/ollama`**: Dynamic LRU GPU model switcher hosting Qwen 3.5, Granite 4, Ministral, and Olmo fleets.
- **Autonomous Agent Layer**:
  - **`agents/hermes-agent`**: Multi-stage Debian latest container with Node 26 SPA Dashboard (`http://127.0.0.1:9119`) and full CLI REPL.
- **Intelligent GPU Orchestrator**:
  - **`orchestrator/switch_gpu_mode.sh`**: Single-command VRAM mode switcher (Dedicated Spark, Dedicated Ollama, Hybrid Split VRAM).
- **Strict Resource Boundaries**:
  - Hard-capped host RAM at **1 GB max (`--memory="1g"`)** per container.
  - Pinned 8 CPU cores (`--cpuset-cpus="0-7"`).
  - VRAM budget optimized for 4GB memory envelopes.

---

## 📁 Repository Layout

```
op_llm_run/
├── README.md                      # Master documentation & quickstart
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
│   ├── switch_gpu_mode.sh         # Interactive GPU mode & VRAM orchestrator
│   └── status.sh                  # Live GPU & container telemetry
├── configs/
│   ├── hermes_config.yaml         # Multi-provider Hermes configuration
│   └── hermes.env.example         # Environment template
├── benchmarks/
│   ├── benchmark_spark.py         # Automated inference benchmarking tool
│   └── *.json                     # Verified benchmark results (Spark, Gemma 4, DGPL)
└── docs/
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

- **ZRAM 8.0 GiB (`ram * 1.0`) with `zstd`**: In-RAM compression eliminates slow NVMe disk swap page faults (`kswapd0` disk thrashing).
- **Consolidated Sysctl (`/etc/sysctl.d/99-mac-smooth-performance.conf`)**:
  - `vm.swappiness = 15` (Favors physical RAM for active GUI applications).
  - `vm.vfs_cache_pressure = 50` (Retains directory & file tree metadata in RAM for instant Dolphin/IDE browsing).
  - `vm.watermark_boost_factor = 0` (Eliminates memory allocation micro-stutters).
  - `vm.page-cluster = 0` & `vm.compaction_proactiveness = 0` (Optimized for ZRAM compression).
- **CPU & I/O Priority Scheduling**:
  - Desktop interactive apps (`kwin_wayland`, `plasmashell`, `pipewire`, `brave`, `antigravity-ide`, `dolphin`, `konsole`) get high scheduling priority (`nice -n -5`, best-effort IO).
  - Background LLMs and Docker containers run at low priority (`nice -n 10`, idle IO).

---

## 🔋 Intelligent AC vs. Battery Power Management

- **AC Power Profile (`op power ac`)**:
  - Full CPU throughput with boost and `performance` EPP.
  - Maximum 45W NVIDIA RTX 2050 GPU TGP.
  - Zero thermal or power bottlenecks for local model fine-tuning, inference, and heavy compilation.
- **Battery Zero-Lag Profile (`op power bat`)**:
  - **"Race-to-Sleep" Hardware CPPC (`amd_pstate_epp=balance_performance`)**: Dynamic 50ms CPU boost at 4.5 GHz launches apps like Dolphin and Brave instantly without freezes or "Not Responding" hangs, then immediately drops to 400 MHz idle C6 state to maximize battery endurance.
  - **dGPU Runtime PM (D3cold 0W)**: RTX 2050 automatically suspends into D3cold state (0 Watts) when no LLMs are running; the power-efficient AMD Radeon 660M iGPU (~1.5W) powers the desktop. When LLMs run on battery, GPU power is capped to 30W to extend battery life.
  - **Automated Udev Rule**: `/etc/udev/rules.d/99-power-switch.rules` automatically applies the optimal profile whenever the charger is plugged or unplugged.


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
```

### 4. Stop All Services
```bash
./op.sh stop
```


