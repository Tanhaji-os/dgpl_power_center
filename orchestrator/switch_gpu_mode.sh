#!/usr/bin/env bash
# ==============================================================================
# op_llm_run: Intelligent GPU VRAM Mode Orchestrator (RTX 2050 4GB VRAM)
# ==============================================================================
set -e

GREEN='\033[0;32m'
YELLOW='\033[1;33m'
CYAN='\033[0;36m'
RED='\033[0;31m'
BOLD='\033[1m'
NC='\033[0m'

echo -e "${CYAN}${BOLD}================================================================${NC}"
echo -e "${CYAN}${BOLD}       🚀 op_llm_run: GPU VRAM Orchestrator (4GB VRAM)          ${NC}"
echo -e "${CYAN}${BOLD}================================================================${NC}"
echo "1) ⚡ Dedicated Spark-X2.5 GPU Mode   (100% VRAM to Spark-X2.5-4B @ 8085)"
echo "2) 🦙 Dedicated Ollama Fleet Mode     (100% VRAM to Ollama Models @ 11434)"
echo "3) ⚖️  Split VRAM Hybrid Mode          (Spark @ 2GB + Ollama @ 2GB)"
echo "4) 📊 Show Live GPU VRAM & Container Telemetry"
echo "5) 🌐 Restart Hermes Web Dashboard    (Port 9119)"
echo "6) 🛑 Stop All Inference Engines"
echo -e "${CYAN}----------------------------------------------------------------${NC}"

read -rp "Select mode [1-6]: " choice

case "$choice" in
  1)
    echo -e "${YELLOW}🔄 Activating Dedicated Spark-X2.5 GPU Mode...${NC}"
    # Cleanly purge any active Ollama models from GPU VRAM
    if docker ps --format '{{.Names}}' | grep -q "^ollama$"; then
      echo "  → Purging Ollama VRAM allocations..."
      docker restart ollama >/dev/null 2>&1 || true
      sleep 1
    fi
    bash "$(dirname "$0")/../engines/llama-cpp/run_spark_gpu.sh"
    echo -e "${GREEN}✓ Spark-X2.5-4B is running with full GPU acceleration!${NC}"
    nvidia-smi
    ;;

  2)
    echo -e "${YELLOW}🔄 Activating Dedicated Ollama Fleet Mode...${NC}"
    bash "$(dirname "$0")/../engines/ollama/run_ollama_gpu.sh"
    echo -e "${GREEN}✓ Ollama has 100% GPU VRAM. Use /model or Web UI to switch models.${NC}"
    nvidia-smi
    ;;

  3)
    echo -e "${YELLOW}🔄 Activating Split VRAM Hybrid Mode...${NC}"
    docker rm -f spark-cuda-server 2>/dev/null || true
    docker run -d --rm \
      --name spark-cuda-server \
      --gpus all \
      --cpuset-cpus="0-7" \
      --memory="1g" \
      -p 8085:8080 \
      -v /home/vikas/Desktop:/models:ro \
      ghcr.io/ggml-org/llama.cpp:server-cuda \
      -m /models/Spark-X2.5-4B-Q4_K_M.gguf \
      --host 0.0.0.0 \
      --port 8080 \
      -ngl 20 \
      -fa 1 \
      -ctk q4_0 \
      -ctv q4_0 \
      -c 32768 \
      -t 8
    echo -e "${GREEN}✓ Spark running in hybrid mode (~2GB VRAM).${NC}"
    nvidia-smi
    ;;

  4)
    bash "$(dirname "$0")/status.sh"
    ;;

  5)
    echo -e "${YELLOW}🌐 Restarting Hermes Web Dashboard...${NC}"
    bash "$(dirname "$0")/../agents/hermes-agent/run_hermes_web.sh"
    ;;

  6)
    echo -e "${YELLOW}🛑 Stopping inference containers...${NC}"
    docker rm -f spark-cuda-server 2>/dev/null || true
    echo -e "${GREEN}✓ Inference engines stopped. GPU VRAM clean.${NC}"
    nvidia-smi
    ;;

  *)
    echo -e "${RED}Invalid choice.${NC}"
    exit 1
    ;;
esac
