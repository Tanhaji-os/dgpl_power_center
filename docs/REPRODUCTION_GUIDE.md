# Reproduction Guide: op_llm_run

Step-by-step instructions to deploy and run `op_llm_run` on any Linux workstation with NVIDIA GPU.

---

## 1. Prerequisites

- Linux (x86_64) with NVIDIA GPU (>= 4GB VRAM).
- NVIDIA Container Toolkit configured for Docker.
- Git, Docker, Docker Compose.

---

## 2. Models Setup

### A. Spark-X2.5-4B (For llama.cpp CUDA Server)
```bash
wget -c "https://huggingface.co/XHToken/Spark-X2.5-4B-GGUF/resolve/main/Spark-X2.5-4B-Q4_K_M.gguf" -O "${HOME:-/tmp}/Desktop/Spark-X2.5-4B-Q4_K_M.gguf"
```

### B. DGPL CyberSec Mini (For Ollama Fleet)
```bash
# Copy GGUF and Modelfile into Ollama container
docker cp "${HOME:-/tmp}/Desktop/cybersec-gemma4-heretic-q4_k_m.gguf" ollama:/root/cybersec-gemma4-heretic-q4_k_m.gguf
docker cp /save_data/projects/op_llm_run/engines/ollama/Modelfiles/Modelfile.cybersec-mini ollama:/root/Modelfile.cybersec-mini

# Register model in Ollama
docker exec ollama ollama create dgpl-cybersec-mini:latest -f /root/Modelfile.cybersec-mini
```

---

## 3. Build Hermes Agent Container

```bash
cd /save_data/projects/op_llm_run
docker build -t hermes-spark:latest -f agents/hermes-agent/Dockerfile.debian "${HOME:-/tmp}/Desktop/hermes-agent"
```

---

## 4. Launch Services

```bash
# Launch the interactive orchestrator
bash orchestrator/switch_gpu_mode.sh
```

Choose from:
- `1`: Dedicated Spark-X2.5-4B GPU Mode (Port 8085)
- `2`: Dedicated Ollama Fleet Mode (Port 11434) — Includes `dgpl-cybersec-mini:latest`, `qwen3.5:4b`, `granite4`, `ministral-3`
- `3`: Split VRAM Hybrid Mode
- `4`: View live GPU VRAM & Container Telemetry
- `5`: Restart Hermes Web Dashboard (Port 9119)
