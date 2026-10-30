#!/usr/bin/env bash
# ==============================================================================
# op_llm_run: Stop All Running Inference Engines & Agent Services
# ==============================================================================
set -e

GREEN='\033[0;32m'
YELLOW='\033[1;33m'
CYAN='\033[0;36m'
NC='\033[0m'

echo -e "${YELLOW}🛑 Stopping all local LLM engines and Hermes services...${NC}"

# Stop Spark llama-server container
if docker ps -a --format '{{.Names}}' | grep -q "^spark-cuda-server$"; then
  echo "  → Stopping spark-cuda-server..."
  docker rm -f spark-cuda-server 2>/dev/null || true
fi

# Stop Hermes Dashboard container
if docker ps -a --format '{{.Names}}' | grep -q "^hermes-dashboard$"; then
  echo "  → Stopping hermes-dashboard..."
  docker rm -f hermes-dashboard 2>/dev/null || true
fi

# Stop Ollama container to release all GPU VRAM
if docker ps -a --format '{{.Names}}' | grep -q "^ollama$"; then
  echo "  → Stopping ollama..."
  docker stop ollama 2>/dev/null || true
fi

# Stop LFM3 CUDA container to release all GPU VRAM
if docker ps -a --format '{{.Names}}' | grep -q "^lfm3-openai-api$"; then
  echo "  → Stopping lfm3-openai-api..."
  docker stop lfm3-openai-api 2>/dev/null || true
fi

echo -e "${GREEN}✓ All services stopped successfully.${NC}"
echo ""
echo -e "${CYAN}=== Final GPU Memory State ===${NC}"
nvidia-smi
