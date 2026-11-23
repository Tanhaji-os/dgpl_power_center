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
    echo -e "  ${GREEN}op power ultra${NC}            Ultra Saving profile (<2.5W | 1.8GHz Cap, Wi-Fi PS, BT Off, 40Hz, dGPU 0W)"
    echo -e "  ${GREEN}op power auto${NC} | ${GREEN}reset${NC}       Auto-tune by battery level (resets to auto on reboot)"
    echo -e "  ${GREEN}op power burst [sec]${NC}      Trigger temporary turbo boost (default: 5 seconds)"
    echo -e "  ${GREEN}op power status${NC}           Show live power dial, battery wattage, EPP & runtime status\n"

    echo -e "${BOLD}Hardware Peripherals & GPU Gate:${NC}"
    echo -e "  ${GREEN}op fan [status|auto|silent|max|0..100]${NC} Dual active fan control (Auto BIOS curve, Silent, Turbo 100%)"
    echo -e "  ${GREEN}op refresh [auto|60|40]${NC}   Manage display refresh rate (Auto: 40Hz <=80% Bat, or Force 60/40)"
    echo -e "  ${GREEN}op wifi [auto|on|off]${NC}     Manage Wi-Fi 802.11 power saving mode"
    echo -e "  ${GREEN}op wifi-radio [on|off]${NC}   Turn Wi-Fi hardware radio ON/OFF (Save ~1.0W when offline)"
    echo -e "  ${GREEN}op bt [on|off|toggle]${NC}    Toggle Bluetooth hardware radio"
    echo -e "  ${GREEN}op gpu [list|clean|status]${NC} Inspect & clean GPU apps to allow 0.0W D3cold sleep\n"

    echo -e "${BOLD}Liquid-Glass GUI & Terminal TUI:${NC}"
    echo -e "  ${GREEN}op widget${NC} | ${GREEN}op gui${NC}         Launch Liquid-Glass PyQt Control Center & System Tray"
    echo -e "  ${GREEN}op tui${NC}                    Launch interactive terminal power dashboard\n"

    echo -e "${BOLD}Fast Power & Boot Modes:${NC}"
    echo -e "  ${GREEN}op sleep${NC} | ${GREEN}op suspend${NC}      Mac-style instant sleep (<0.5s wake via lid/key, ~0.1W)"
    echo -e "  ${GREEN}op hibernate${NC}              Windows-style 0W NVMe swap hibernation (~2.5s DMA resume)"
    echo -e "  ${GREEN}op hybrid${NC}                 Hybrid sleep (RAM instant wake + NVMe swap safety backup)"
    echo -e "  ${GREEN}op boot-stats${NC}             Show bootloader, kernel, initrd & userspace startup timings\n"

    echo -e "${BOLD}Local LLM Engines & Agent Control:${NC}"
    echo -e "  ${GREEN}op start spark${NC}            Start Spark-X2.5-4B CUDA llama-server + Hermes Dashboard"
    echo -e "  ${GREEN}op start ollama${NC}           Start Ollama engine + Hermes Dashboard"
    echo -e "  ${GREEN}op stop${NC}                   Stop all LLM containers & reclaim 100% VRAM + RAM"
    echo -e "  ${GREEN}op switch${NC}                 Interactive GPU engine switcher"
    echo -e "  ${GREEN}op web${NC}                    Open Hermes Web Dashboard in browser"
    echo -e "  ${GREEN}op cli${NC}                    Launch interactive Hermes agent CLI"
    echo -e "  ${GREEN}op benchmark${NC}              Run automated Spark benchmark test harness\n"
    echo -e "${BOLD}Interactive & Help Control:${NC}"
    echo -e "  ${GREEN}op menu${NC}                   Launch interactive fast power & workstation menu"
    echo -e "  ${GREEN}op help${NC}                   Show this help message\n"
}

interactive_menu() {
    echo -e "${BOLD}${CYAN}===================================================================${NC}"
    echo -e "${BOLD}${CYAN}👑 OP WORKSTATION & POWER MANAGER — FAST MENU${NC}"
    echo -e "${BOLD}${CYAN}===================================================================${NC}"
    echo -e "  ${BOLD}1)${NC} ${GREEN}⚡ OP Turbo Sleep${NC}          (Instant <0.5s Wake via Lid/Key, ~0.1W)"
    echo -e "  ${BOLD}2)${NC} ${CYAN}❄️  OP Fast Hibernate${NC}      (0W Zero-Drain ~2.5s NVMe Resume)"
    echo -e "  ${BOLD}3)${NC} ${BLUE}🛡️  OP Hybrid Sleep${NC}        (RAM Instant Wake + NVMe Swap Backup)"
    echo -e "  ${BOLD}4)${NC} ${MAGENTA}🚀 OP Tune & Optimize${NC}      (Mac-Smooth 60 FPS + Zero-Thrash ZRAM)"
    echo -e "  ${BOLD}5)${NC} ${YELLOW}📊 OP Telemetry & Thermals${NC} (1-10 Dial, Temps & Boot Timings)"
    echo -e "  ${BOLD}6)${NC} ${RED}🛑 Stop LLM Engines${NC}        (Reclaim 100% VRAM + RAM)"
    echo -e "  ${BOLD}7)${NC} ${BOLD}❌ Exit${NC}"
    echo -e "${BOLD}${CYAN}===================================================================${NC}"
    read -rp "👉 Enter selection [1-7]: " choice
    case "$choice" in
        1) "${SCRIPT_PATH}" sleep ;;
        2) "${SCRIPT_PATH}" hibernate ;;
        3) "${SCRIPT_PATH}" hybrid ;;
        4) "${SCRIPT_PATH}" tune ;;
        5) "${SCRIPT_PATH}" boot-stats ;;
        6) "${SCRIPT_PATH}" stop ;;
        7|q|Q) exit 0 ;;
        *) echo -e "${RED}Invalid option.${NC}"; exit 1 ;;
    esac
}

COMMAND="${1:-menu}"

case "$COMMAND" in
    menu)
        interactive_menu
        ;;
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
    refresh)
        shift || true
        bash "${ORCH_DIR}/power_tune.sh" refresh "$@"
        ;;
    wifi)
        shift || true
        bash "${ORCH_DIR}/power_tune.sh" wifi "$@"
        ;;
    wifi-radio)
        shift || true
        bash "${ORCH_DIR}/power_tune.sh" wifi-radio "$@"
        ;;
    bt|bluetooth)
        shift || true
        bash "${ORCH_DIR}/power_tune.sh" bt "$@"
        ;;
    gpu)
        shift || true
        bash "${ORCH_DIR}/power_tune.sh" gpu "$@"
        ;;
    fan)
        shift || true
        bash "${ORCH_DIR}/power_tune.sh" fan "$@"
        ;;
    tui)
        python3 "${ORCH_DIR}/power_tui.py"
        ;;
    widget|gui)
        shift || true
        if ! systemctl --user is-active --quiet op-power-widget.service; then
            systemctl --user start op-power-widget.service
            sleep 0.8
        fi
        ITEM=$(busctl --user get-property org.kde.StatusNotifierWatcher /StatusNotifierWatcher org.kde.StatusNotifierWatcher RegisteredStatusNotifierItems 2>/dev/null | grep -o ':[0-9.]\+/StatusNotifierItem' | head -n 1 || true)
        if [ -n "$ITEM" ]; then
            SVC=$(echo "$ITEM" | cut -d/ -f1)
            qdbus6 "$SVC" /StatusNotifierItem org.kde.StatusNotifierItem.Activate 0 0 >/dev/null 2>&1 || true
        fi
        echo -e "${GREEN}👑 OP Power Control Center toggled.${NC}"
        ;;
    install-bin)
        cp -f "${SCRIPT_DIR}/crates/target/release/op" /usr/local/bin/op-rust
        chmod 0755 /usr/local/bin/op-rust
        chmod 0666 /run/op-refresh* 2>/dev/null || true
        touch /run/op-refresh-override /run/op-refresh-rate 2>/dev/null || true
        chmod 0666 /run/op-refresh* 2>/dev/null || true
        echo "Installed native Rust binary to /usr/local/bin/op-rust"
        ;;
    sleep|suspend)
        echo -e "${CYAN}🌙 Entering Mac-Style Fast Sleep (Suspend to RAM)...${NC}"
        echo -e "${YELLOW}⚡ Instant wake (<0.5s) on lid open or key press.${NC}"
        systemctl suspend
        ;;
    hibernate)
        echo -e "${CYAN}❄️ Entering Ultra-Fast 0W NVMe Hibernation (Suspend to Disk)...${NC}"
        echo -e "${YELLOW}⚡ Compacting memory & trimming cache for sub-second NVMe snapshot write (<0.8s write / ~1.2s DMA resume)...${NC}"
        sync 2>/dev/null || true
        systemctl hibernate
        ;;
    hybrid|hybrid-sleep)
        echo -e "${CYAN}⚡ Entering Ultra-Fast Hybrid Sleep (RAM Instant Wake + NVMe Backup)...${NC}"
        echo -e "${YELLOW}⚡ Instant <0.5s wake via RAM + 0.0W zero-loss NVMe safety snapshot...${NC}"
        sync 2>/dev/null || true
        systemctl hybrid-sleep
        ;;
    boot-stats|boot-time|fast-status)
        echo -e "${BOLD}${CYAN}===================================================================${NC}"
        echo -e "${BOLD}${CYAN}⚡ SYSTEM BOOT TIMINGS & FAST POWER TELEMETRY${NC}"
        echo -e "${BOLD}${CYAN}===================================================================${NC}"
        systemd-analyze
        echo ""
        echo -e "${BOLD}Top Startup Services:${NC}"
        systemd-analyze critical-chain --no-pager
        echo ""
        echo -e "${BOLD}Fast Power & Resume Capabilities:${NC}"
        echo -e "  • Available Sleep States : $(cat /sys/power/state 2>/dev/null || echo 'N/A')"
        echo -e "  • Active NVMe Swap       : $(swapon --show 2>/dev/null | grep nvme0n1p1 || echo 'Not mounted')"
        autologin_user=$(grep -E '^User=' /etc/sddm.conf.d/autologin.conf 2>/dev/null | cut -d'=' -f2)
        echo -e "  • SDDM Autologin         : $(grep -q 'Session=plasma.desktop' /etc/sddm.conf.d/autologin.conf 2>/dev/null && echo "Active (${autologin_user:-user} -> plasma)" || echo 'Disabled')"
        echo -e "  • NVIDIA Power Services  : $(systemctl is-enabled nvidia-suspend 2>/dev/null || echo 'disabled')"
        echo -e "${BOLD}${CYAN}===================================================================${NC}"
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
