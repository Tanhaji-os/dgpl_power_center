# Architecture & Hardware Engineering: op_llm_run

Comprehensive specification of the optimal local LLM execution engine and agent pipeline, specifically tuned for consumer GPU hardware (NVIDIA RTX 2050 4GB).

---

## 1. System Topology & Resource Boundaries

```
+---------------------------------------------------------------------------------------+
|                                    HOST WORKSTATION                                   |
|                                                                                       |
|  +---------------------------+    +---------------------------+    +---------------+  |
|  |  Hermes Web Dashboard     |    |   Spark-X2.5 llama-server |    |  Ollama Fleet |  |
|  |   (Container: Port 9119)  |    |    (Container: Port 8085) |    |  (Port 11434) |  |
|  |   - Vite SPA Dashboard    |    |   - ghcr.io/ggml-org/     |    |  - Qwen 3.5   |  |
|  |   - FastAPI Backend       |    |     llama.cpp:server-cuda |    |  - Granite 4  |  |
|  |   - RAM: <= 135 MiB       |    |   - RAM: <= 835 MiB       |    |  - Ministral  |  |
|  +-------------+-------------+    +-------------+-------------+    +-------+-------+  |
|                |                                |                          |          |
|                +-------------> REST /v1 <-------+                          |          |
|                |                                                           |          |
|                +-----------------------> REST /v1 <------------------------+          |
|                                                                                       |
|  +---------------------------------------------------------------------------------+  |
|  |                         NVIDIA RTX 2050 (4,096 MiB VRAM)                        |  |
|  |  Spark-X2.5-4B (Q4_K_M): 3,658 MiB VRAM  |  Ollama on-demand dynamic swapping  |  |
|  +---------------------------------------------------------------------------------+  |
+---------------------------------------------------------------------------------------+
```

---

## 2. Hardware Resource Budgeting

| Subsystem | Hardware Spec | Enforced Allocation Rule |
|---|---|---|
| **GPU Compute** | RTX 2050 (4,096 MiB) | Full offload (`-ngl 99`, `-fa 1`, `-ctk q4_0`, `-ctv q4_0`) |
| **Host Memory (RAM)** | 16 GB Physical | Hard limit at **1 GB max (`--memory="1g"`)** per container |
| **CPU Core Affinity** | 8 Cores / 16 Threads | Pinned via `--cpuset-cpus="0-7"` |
| **Disk Storage** | NVMe SSD | `/save_data` persistent mount, read-only model binds |

---

## 3. Storage Hierarchy

- **`/save_data/models/`**: Repository of quantized GGUF weights.
- **`/save_data/projects/op_llm_run/`**: Master project repository for orchestration, engines, agents, and benchmarks.
- **`~/.hermes/`**: Host state persistence directory (mounted into `/root/.hermes/` in container) preserving SQLite session history, embeddings, and configuration.
