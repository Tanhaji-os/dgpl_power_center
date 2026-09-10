#!/usr/bin/env bash
# ==============================================================================
# op_llm_run: Telemetry, Thermal & Status Reporter
# ==============================================================================
set -e

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
CYAN='\033[0;36m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
BOLD='\033[1m'
NC='\033[0m'

echo -e "${CYAN}${BOLD}=== 1–10 Power Dial & Workstation Telemetry ===${NC}"
bash "${SCRIPT_DIR}/power_tune.sh" status

echo ""
echo -e "${CYAN}${BOLD}=== GPU VRAM Allocation (NVIDIA RTX 2050) ===${NC}"
if command -v nvidia-smi >/dev/null 2>&1; then
    nvidia-smi --query-gpu=name,temperature.gpu,utilization.gpu,memory.used,memory.total,power.draw --format=table 2>/dev/null || nvidia-smi
fi

echo ""
echo -e "${CYAN}${BOLD}=== Docker Container Resources & RAM Usage ===${NC}"
docker stats --no-stream 2>/dev/null || echo "No active docker containers."

echo ""
echo -e "${CYAN}${BOLD}=== Inference Endpoints Health ===${NC}"
echo -n "Spark-X2.5-4B (Port 8085): "
curl -s -o /dev/null -w "%{http_code}\n" http://127.0.0.1:8085/health 2>/dev/null || echo "Offline"

echo -n "Ollama Fleet (Port 11434):  "
curl -s -o /dev/null -w "%{http_code}\n" http://127.0.0.1:11434/api/tags 2>/dev/null || echo "Offline"

echo -n "Hermes Dashboard (Port 9119): "
curl -s -o /dev/null -w "%{http_code}\n" http://127.0.0.1:9119/ 2>/dev/null || echo "Offline"
