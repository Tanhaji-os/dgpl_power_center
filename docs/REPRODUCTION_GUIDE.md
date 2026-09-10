# Reproduction Guide: op_llm_run

Step-by-step instructions to deploy and run `op_llm_run` on any Linux workstation with NVIDIA GPU.

---

## 1. Prerequisites

- Linux (x86_64) with NVIDIA GPU (>= 4GB VRAM).
- NVIDIA Container Toolkit configured for Docker.
- Git, Docker, Docker Compose.

---

## 2. Setup & Installation

```bash
# Clone the repository
git clone git@github.com:vk-alto-none/op_llm_run.git /save_data/projects/op_llm_run
cd /save_data/projects/op_llm_run

# Build Hermes Agent image
docker build -t hermes-spark:latest -f agents/hermes-agent/Dockerfile.debian /home/vikas/Desktop/hermes-agent
```

---

## 3. Launching Services

```bash
# Launch the interactive orchestrator
bash orchestrator/switch_gpu_mode.sh
```

Choose from:
- `1`: Dedicated Spark-X2.5-4B GPU Mode (Port 8085)
- `2`: Dedicated Ollama Fleet Mode (Port 11434)
- `3`: Split VRAM Hybrid Mode
- `4`: View live GPU VRAM & Container Telemetry
- `5`: Restart Hermes Web Dashboard (Port 9119)
