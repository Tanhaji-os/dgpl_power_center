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
|  │          1–10 POWER DIAL, AUTO & THERMAL GUARD (op power / op temp)                 │  |
|  │  1–10 Precision Dial │ Named Profiles (ac, bat, super, super+) │ Dynamic Auto Mode │  |
|  │  PCIe ASPM Policy │ Global PCI Runtime PM │ WiFi Power Save │ Tmpfs Reboot Reset   │  |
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
| **Input Immunity** | KWin / Libinput | `MemoryLow=256M` (Swap-Immune), `Nice=-11`, `SCHED_RR`, sub-ms preemption |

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

## 5. 1–10 Calibrated Power Scaling Dial, Auto & Thermal Guard

- **1–10 Precision Dial (`op power 1..10`)**: Direct level control from Level 1 (Emergency Ultra-Eco <3W) to Level 10 (AC Unleashed 45W).
- **Named Profiles**:
  - `ac` (Level 10): 45W TGP GPU, CPU Boost enabled, `performance` EPP, audio always-on, ASPM default.
  - `bat` (Level 6): Race-to-Sleep dynamic burst to 4.5GHz with C6 deep idle, PCIe ASPM `powersave`, WiFi power save, dGPU D3cold (0W).
  - `super` (Level 5): Hardware CPPC `balance_power` with **5-second dynamic turbo burst** on app launch, then instant drop to 1.2 GHz base clocks (<5.5W).
  - `super+` (Level 3): CPU Boost **Disabled (`boost=0`)** (drops CPU wattage to **<4.0W**), `power` EPP, deep PCIe ASPM `powersupersave`, strict dGPU 0W.
- **Auto Mode & Reboot Reset**:
  - Manual overrides live in RAM `tmpfs` (`/run/op-power-mode`) and auto-reset to `auto` on reboot.
  - `op power reset` restores auto-tuning immediately.
- **Thermal Guard & Telemetry (`op temp` / `op thermal`)**:
  - Live hardware telemetry across CPU (Tctl / TjMax), iGPU, dGPU, NVMe SSD, DDR5 RAM, and Wi-Fi.
  - Automatic thermal health classification (🟢 Optimal, 🟡 Normal, 🟠 Elevated, 🔴 Throttle Risk).
- **Temporary Turbo Burst (`op power burst [sec]`)**:
  - Temporarily elevates any active eco profile for $N$ seconds (default: 5s) before auto-reverting.
