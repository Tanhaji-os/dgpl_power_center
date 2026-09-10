#!/usr/bin/env bash
# ==============================================================================
# 👑 OP MASTER CLI — Unified Workstation Performance & LLM Control
# ==============================================================================
# Single-command interface for Mac-smooth Linux desktop performance,
# 1–10 Calibrated Power Scaling, Thermal Guard, GPU VRAM switching, and local LLMs.
#
# Usage:
#   op tune                  Optimize host RAM, ZRAM, and process priorities (Mac-smooth 60 FPS)
#   op power <level>         1–10 Dial (1=Ultra-Eco <3W, 10=Max Unleashed 45W)
#   op power auto|reset      Auto-scaling with battery/charger detection & reboot auto-reset
#   op power burst [sec]     Temporary turbo boost burst (default 5s)
#   op power status          Show live power mode, battery discharge, frequencies
#   op temp | op thermal     Show real-time CPU, GPU, NVMe, RAM, Wi-Fi thermals & TjMax
#   op start spark|ollama    Start local LLM engine + Hermes Dashboard
#   op stop                  Stop all LLM engines & reclaim 100% GPU VRAM + host RAM
#   op switch                Interactive GPU engine switcher
#   op status                Show real-time telemetry (CPU, GPU, RAM, ZRAM, Power, Containers)
#   op web                   Open Hermes Web Dashboard (http://localhost:9119)
#   op cli                   Launch interactive Hermes terminal agent
#   op benchmark             Run automated Spark benchmark suite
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
MAGENTA='\033[0;35m'
NC='\033[0m'

show_help() {
    echo -e "${BOLD}${CYAN}===================================================================${NC}"
    echo -e "${BOLD}${CYAN}👑 OP MASTER CLI — WORKSTATION & LOCAL LLM RUNNER${NC}"
    echo -e "${BOLD}${CYAN}===================================================================${NC}"
    echo -e "${BOLD}Workstation Performance & Thermals:${NC}"
    echo -e "  ${GREEN}op tune${NC} | ${GREEN}op optimize${NC}     Apply Mac-smooth 60 FPS desktop tuning & zero-thrash ZRAM"
    echo -e "  ${GREEN}op temp${NC} | ${GREEN}op thermal${NC}      Show real-time CPU, GPU, NVMe, RAM & Wi-Fi temperatures"
    echo -e "  ${GREEN}op status${NC}                 Show comprehensive system, VRAM, ZRAM, and power status\n"

    echo -e "${BOLD}1–10 Power Scaling Dial & Profiles:${NC}"
    echo -e "  ${GREEN}op power 1..10${NC}            Precision power dial (1=Ultra-Eco <3W → 10=Max Unleashed 45W)"
    echo -e "  ${GREEN}op power ac${NC}               Level 10: AC full-performance profile (45W GPU, Max Boost)"
    echo -e "  ${GREEN}op power bat${NC}              Level 6: Battery balanced profile (>80% Race-to-Sleep)"
    echo -e "  ${GREEN}op power super${NC}            Level 5: Super Power Saving profile (30-80% / 5s burst)"
    echo -e "  ${GREEN}op power super+${NC}           Level 3: Super+ Ultra Eco profile (<30% / <3.5W)"
    echo -e "  ${GREEN}op power auto${NC} | ${GREEN}reset${NC}       Auto-tune by battery level (resets to auto on reboot)"
    echo -e "  ${GREEN}op power burst [sec]${NC}      Trigger temporary turbo boost (default: 5 seconds)"
    echo -e "  ${GREEN}op power status${NC}           Show live power dial, battery wattage, EPP & runtime status\n"

    echo -e "${BOLD}Local LLM Engines & Agent Control:${NC}"
    echo -e "  ${GREEN}op start spark${NC}            Start Spark-X2.5-4B CUDA llama-server + Hermes Dashboard"
    echo -e "  ${GREEN}op start ollama${NC}           Start Ollama engine + Hermes Dashboard"
    echo -e "  ${GREEN}op stop${NC}                   Stop all LLM containers & reclaim 100% VRAM + RAM"
    echo -e "  ${GREEN}op switch${NC}                 Interactive GPU engine switcher"
    echo -e "  ${GREEN}op web${NC}                    Open Hermes Web Dashboard in browser"
    echo -e "  ${GREEN}op cli${NC}                    Launch interactive Hermes agent CLI"
    echo -e "  ${GREEN}op benchmark${NC}              Run automated Spark benchmark test harness"
    echo -e "  ${GREEN}op help${NC}                   Show this help message\n"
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
    temp|thermal|thermals)
        bash "${ORCH_DIR}/power_tune.sh" temp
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
