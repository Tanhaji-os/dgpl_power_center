#!/usr/bin/env bash
# ==============================================================================
# op_llm_run: Telemetry & Status Reporter
# ==============================================================================
set -e

CYAN='\033[0;36m'
BOLD='\033[1m'
NC='\033[0m'

echo -e "${CYAN}${BOLD}=== GPU VRAM Allocation (NVIDIA RTX 2050) ===${NC}"
nvidia-smi

echo ""
echo -e "${CYAN}${BOLD}=== Docker Container Resources & RAM Usage (1GB Caps) ===${NC}"
docker stats --no-stream

echo ""
echo -e "${CYAN}${BOLD}=== Inference Endpoints Health ===${NC}"
echo -n "Spark-X2.5-4B (Port 8085): "
curl -s -o /dev/null -w "%{http_code}\n" http://127.0.0.1:8085/health 2>/dev/null || echo "Offline"

echo -n "Ollama Fleet (Port 11434):  "
curl -s -o /dev/null -w "%{http_code}\n" http://127.0.0.1:11434/api/tags 2>/dev/null || echo "Offline"

echo -n "Hermes Dashboard (Port 9119): "
curl -s -o /dev/null -w "%{http_code}\n" http://127.0.0.1:9119/ 2>/dev/null || echo "Offline"
