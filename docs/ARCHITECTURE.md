# Architecture & Hardware Engineering: op_llm_run

Comprehensive specification of the optimal local LLM execution engine, agent pipeline, and workstation optimization stack, tuned for consumer GPU hardware (NVIDIA RTX 2050 4GB) on a memory-constrained 8GB laptop.

---

## 1. System Topology & Resource Boundaries

```
+-------------------------------------------------------------------------------------------+
|                                    HOST WORKSTATION                                       |
|  AMD Ryzen 5 7535HS (6C/12T) · 8 GiB DDR5 · NVIDIA RTX 2050 4GB · NVMe 512GB           |
|  Arch Linux · KDE Plasma (Wayland) · Kernel 6.x LTS                                     |
|                                                                                           |
|  ┌─────────────────────────────────────────────────────────────────────────────────────┐  |
|  │                        SYSTEM OPTIMIZATION LAYER (op tune)                          │  |
|  │  ZRAM 8G (zstd) │ sysctl tuning │ Priority Scheduling │ systemd-oomd │ irqbalance  │  |
|  │  noatime ext4   │ zswap=off     │ VA-API HW Accel      │ Font Render  │ Audio Fix   │  |
|  │  Browser RAM Opt│ GLIBC Compaction│ KWin Memory Lock  │ HID Zero-Lag │ Sub-ms Sched│  |
|  └─────────────────────────────────────────────────────────────────────────────────────┘  |
|                                                                                           |
|  ┌─────────────────────────────────────────────────────────────────────────────────────┐  |
|  │          1–10 POWER DIAL, DEFAULT LEVEL 1 & THERMAL GUARD (op power / op temp)      │  |
|  │  Default Mode (Bat=1, AC=10) │ 1–10 Dial │ On-Demand Dynamic Auto Mode │ Tmpfs Reset│  |
|  │  PCIe ASPM Policy │ Global PCI Runtime PM │ WiFi Power Save │ Concurrency Mutex     │  |
|  │  Real-Time Thermals: CPU Tctl/TjMax, iGPU, dGPU, NVMe, DDR5 SPD, Wi-Fi & Battery    │  |
|  └─────────────────────────────────────────────────────────────────────────────────────┘  |
|                                                                                           |
|  +---------------------------+    +---------------------------+    +---------------+      |
|  |  Hermes Web Dashboard     |    |   Spark-X2.5 llama-server |    |  Ollama Fleet |      |
|  |   (Container: Port 9119)  |    |    (Container: Port 8085) |    |  (Port 11434) |      |
|  |   - Vite SPA Dashboard    |    |   - ghcr.io/ggml-org/     |    |  - Qwen 3.5   |      |
|  |   - FastAPI Backend       |    |     llama.cpp:server-cuda |    |  - Granite 4  |      |
|  |   - RAM: <= 135 MiB       |    |   - RAM: <= 835 MiB       |    |  - Ministral  |      |
|  +-------------+-------------+    +-------------+-------------+    +-------+-------+      |
|                |                                |                          |               |
|                +-------------> REST /v1 <-------+                          |               |
|                |                                                           |               |
|                +-----------------------> REST /v1 <------------------------+               |
|                                                                                           |
|  +---------------------------------------------------------------------------------+     |
|  |                         NVIDIA RTX 2050 (4,096 MiB VRAM)                        |     |
|  |  Spark-X2.5-4B (Q4_K_M): 3,658 MiB VRAM  |  Ollama on-demand dynamic swapping  |     |
|  +---------------------------------------------------------------------------------+     |
+-------------------------------------------------------------------------------------------+
```

---

## 2. Hardware Resource Budgeting

| Subsystem | Hardware Spec | Enforced Allocation Rule |
|---|---|---|
| **GPU Compute** | RTX 2050 (4,096 MiB) | Full offload (`-ngl 99`, `-fa 1`, `-ctk q4_0`, `-ctv q4_0`) |
| **Host Memory (RAM)** | 8 GiB DDR5 Physical | Hard limit at **1 GB max (`--memory="1g"`)** per container |
| **Compressed Swap** | ZRAM 8 GiB (zstd) | `priority=100`, ZRAM-first; NVMe swap as safety net at `pri=10` |
| **CPU Core Affinity** | 6 Cores / 12 Threads | Pinned via `--cpuset-cpus="0-7"` |
| **Disk Storage** | NVMe SSD (512 GiB) | `/save_data` persistent mount, `noatime`, read-only model binds |
| **Interrupt Distribution** | irqbalance | Hardware IRQs balanced across all 12 threads |
| **Input Immunity** | KWin / Libinput | `MemoryLow=256M` (Swap-Immune), dynamic root `Nice=-11`, sub-ms preemption |

---

## 3. Storage Hierarchy

- **`/save_data/models/`**: Repository of quantized GGUF weights.
- **`/save_data/projects/op_llm_run/`**: Master project repository for orchestration, engines, agents, and benchmarks.
- **`~/.hermes/`**: Host state persistence directory (mounted into `/root/.hermes/` in container) preserving SQLite session history, embeddings, and configuration.

---

## 4. Memory Management Strategy

```
┌─────────────────────────────────────────────────────────┐
│                   8 GiB Physical RAM                    │
│                                                         │
│  ┌─────────────┐  ┌──────────────┐  ┌───────────────┐  │
│  │ Active Apps  │  │ File Cache   │  │ Kernel/System │  │
│  │ (Desktop UI, │  │ (vfs_cache   │  │ (sysctl       │  │
│  │  Browser,    │  │  pressure=50 │  │  optimized)   │  │
│  │  IDE, LLM)   │  │  keeps warm) │  │               │  │
│  └──────┬───────┘  └──────┬───────┘  └───────────────┘  │
│         │                 │                              │
│         ▼ (memory pressure)                              │
│  ┌─────────────────────────────────────────────────────┐ │
│  │ ZRAM 8 GiB (zstd, ~3:1 ratio = ~24 GiB effective)  │ │
│  │ Priority: 100 (always used first)                    │ │
│  └──────────────────────┬──────────────────────────────┘ │
│                         │ (ZRAM full, rare)               │
│  ┌──────────────────────▼──────────────────────────────┐ │
│  │ NVMe Disk Swap 8 GiB (safety net)                   │ │
│  │ Priority: 10 (only used when ZRAM exhausted)         │ │
│  └─────────────────────────────────────────────────────┘ │
│                                                          │
│  zswap = DISABLED (prevents double-compression waste)    │
│  systemd-oomd = ACTIVE (anti-freeze watchdog)            │
│  GLIBC Compaction = MALLOC_ARENA_MAX=2 (Zero heap waste) │
└──────────────────────────────────────────────────────────┘
```

---

## 5. 1–10 Calibrated Power Scaling Dial, Default Level 1 & Thermal Guard

- **Default Profile (`op power def` / startup)**:
  - **On Battery (Without Charger)**: Level 1 (Emergency Ultra-Eco <3.0W, Boost=0, EPP=power, ASPM=powersupersave, dGPU=0W).
  - **On AC (With Charger)**: Level 10 (AC Unleashed 45W, Boost=1, EPP=performance, dGPU=45W).
  - **Reboot Resilience**: Resets to Default profile automatically on boot via tmpfs state clearing.
- **On-Demand Dynamic Auto Scaler (`op power auto`)**:
  - Dynamically adapts between Level 6 (>80%), Level 5 (31-80%), Level 3 (16-30%), and Level 1 (≤15%) based on battery capacity.
- **1–10 Precision Dial (`op power 1..10`)**: Direct manual level lock.
- **Thermal Guard & Telemetry (`op temp` / `op thermal`)**:
  - Live hardware telemetry across CPU (Tctl / TjMax), iGPU, dGPU, NVMe SSD, DDR5 RAM, and Wi-Fi.
  - Active Emergency Throttle: Automatic boost suppression if CPU exceeds 90°C.
- **Hardened Edge Case Defenses**:
  - `flock` concurrency mutex on `/run/op-power.lock`.
  - Signal trap on `burst` restoring active mode on Ctrl+C.
  - Safe user-space cgroup drop-ins preventing systemd unit exit 211 crashes.
