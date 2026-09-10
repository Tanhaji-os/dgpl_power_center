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

## 🚀 Quickstart

### 1. Launch the Orchestrator
```bash
bash orchestrator/switch_gpu_mode.sh
```

### 2. Launch Interactive Hermes CLI
```bash
bash agents/hermes-agent/run_hermes.sh
```

### 3. Launch Web Dashboard
```bash
bash agents/hermes-agent/run_hermes_web.sh
```
Open [http://127.0.0.1:9119](http://127.0.0.1:9119) in your browser.

---

## 📊 Live Status & Telemetry
```bash
bash orchestrator/status.sh
```

---

## 🛑 Stop All Services
```bash
bash orchestrator/stop_all.sh
```

