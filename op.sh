#!/usr/bin/env bash
# ==============================================================================
# 👑 OP MASTER CLI — Unified Workstation Performance & LLM Control
# ==============================================================================
# Single-command interface for Mac-smooth Linux desktop performance,
# GPU VRAM switching, and local LLM agent execution.
#
# Usage:
#   op tune            Optimize host RAM, ZRAM, and process priorities (Mac-smooth 60 FPS)
#   op start spark     Start Spark-X2.5-4B CUDA engine + Hermes Dashboard
#   op start ollama    Start Ollama engine + Hermes Dashboard
#   op stop            Stop all LLM engines & reclaim 100% GPU VRAM + host RAM
#   op switch          Interactive GPU engine switcher
#   op status          Show real-time telemetry (CPU, GPU VRAM, RAM, ZRAM, Swap)
#   op web             Open Hermes Web Dashboard (http://localhost:9119)
#   op cli             Launch interactive Hermes terminal agent
#   op benchmark       Run automated Spark benchmark suite
# ==============================================================================

set -euo pipefail

SCRIPT_PATH="$(readlink -f "${BASH_SOURCE[0]}")"
SCRIPT_DIR="$(cd "$(dirname "${SCRIPT_PATH}")" && pwd)"
ORCH_DIR="${SCRIPT_DIR}/orchestrator"

# Color Codes
BOLD='\033[1m'
GREEN='\033[0;32m'
BLUE='\033[0;34m'
YELLOW='\033[1;33m'
CYAN='\033[0;36m'
RED='\033[0;31m'
NC='\033[0m'

show_help() {
    echo -e "${BOLD}${CYAN}===================================================================${NC}"
    echo -e "${BOLD}${CYAN}👑 OP MASTER CLI — WORKSTATION & LOCAL LLM RUNNER${NC}"
    echo -e "${BOLD}${CYAN}===================================================================${NC}"
    echo -e "${BOLD}Commands:${NC}"
    echo -e "  ${GREEN}op tune${NC} | ${GREEN}op optimize${NC}   Apply Mac-smooth 60 FPS desktop tuning & zero-thrash ZRAM"
    echo -e "  ${GREEN}op start spark${NC}          Start Spark-X2.5-4B CUDA llama-server + Hermes Dashboard"
    echo -e "  ${GREEN}op start ollama${NC}         Start Ollama engine + Hermes Dashboard"
    echo -e "  ${GREEN}op stop${NC}                 Stop all LLM containers & reclaim 100% VRAM + RAM"
    echo -e "  ${GREEN}op switch${NC}               Interactive GPU engine switcher"
    echo -e "  ${GREEN}op status${NC}               Show real-time CPU, GPU VRAM, RAM, ZRAM & container health"
    echo -e "  ${GREEN}op web${NC}                  Open Hermes Web Dashboard in browser"
    echo -e "  ${GREEN}op cli${NC}                  Launch interactive Hermes agent CLI"
    echo -e "  ${GREEN}op benchmark${NC}            Run automated Spark benchmark test harness"
    echo -e "  ${GREEN}op power ac${NC}                Switch to AC full-performance profile (45W GPU, Max Boost)"
    echo -e "  ${GREEN}op power bat${NC}               Switch to Battery balanced profile (>80% Race-to-Sleep)"
    echo -e "  ${GREEN}op power super${NC}             Switch to Under 80% Super Power Saving profile (30-80% / 5s burst)"
    echo -e "  ${GREEN}op power super+${NC}            Switch to Under 30% Super+ Ultra Eco profile (<30% / <3.5W)"
    echo -e "  ${GREEN}op power burst [sec]${NC}       Trigger temporary turbo burst (default: 5 seconds)"
    echo -e "  ${GREEN}op power auto${NC}              Auto-detect optimal tier based on charger and battery level"
    echo -e "  ${GREEN}op power status${NC}            Show live 4-tier power source, battery health, CPU EPP & wattage"
    echo -e "  ${GREEN}op help${NC}                 Show this help message\n"
}

COMMAND="${1:-help}"

case "$COMMAND" in
    tune|optimize)
        bash "${ORCH_DIR}/system_tune.sh"
        ;;
    power)
        shift || true
        bash "${ORCH_DIR}/power_tune.sh" "$@"
        ;;
    start)
        TARGET="${2:-spark}"
        if [[ "$TARGET" == "spark" ]]; then
            echo -e "${CYAN}🚀 Launching Spark-X2.5-4B CUDA engine (Port 8085) + Dashboard (Port 9119)...${NC}"
            # Stop ollama to free VRAM
            docker stop ollama 2>/dev/null || true
            bash "${SCRIPT_DIR}/engines/llama-cpp/run_spark_server.sh"
            bash "${SCRIPT_DIR}/agents/hermes-agent/launch_dashboard.sh"
            bash "${ORCH_DIR}/system_tune.sh"
        elif [[ "$TARGET" == "ollama" ]]; then
            echo -e "${CYAN}🚀 Launching Ollama engine (Port 11434) + Dashboard (Port 9119)...${NC}"
            # Stop spark to free VRAM
            docker stop spark-cuda-server 2>/dev/null || true
            bash "${SCRIPT_DIR}/engines/ollama/run_ollama.sh"
            bash "${SCRIPT_DIR}/agents/hermes-agent/launch_dashboard.sh"
            bash "${ORCH_DIR}/system_tune.sh"
        else
            echo -e "${RED}Unknown start target: $TARGET. Choose 'spark' or 'ollama'.${NC}"
            exit 1
        fi
        ;;
    stop)
        echo -e "${YELLOW}🛑 Stopping all LLM containers and reclaiming host resources...${NC}"
        bash "${ORCH_DIR}/stop_all.sh"
        bash "${ORCH_DIR}/system_tune.sh"
        ;;
    switch)
        bash "${ORCH_DIR}/switch_gpu_mode.sh"
        ;;
    status)
        bash "${ORCH_DIR}/status.sh"
        ;;
    web)
        echo -e "${CYAN}🌐 Opening Hermes Web Dashboard (http://127.0.0.1:9119)...${NC}"
        xdg-open "http://127.0.0.1:9119" 2>/dev/null || echo -e "Dashboard URL: http://127.0.0.1:9119"
        ;;
    cli)
        echo -e "${CYAN}💻 Launching Hermes Agent Terminal CLI...${NC}"
        bash "${SCRIPT_DIR}/agents/hermes-agent/run_hermes.sh"
        ;;
    benchmark)
        echo -e "${CYAN}⚡ Running Spark Benchmark Suite...${NC}"
        python3 "${SCRIPT_DIR}/benchmarks/benchmark_spark.py"
        ;;
    help|--help|-h)
        show_help
        ;;
    *)
        echo -e "${RED}Unknown command: $COMMAND${NC}\n"
        show_help
        exit 1
        ;;
esac
