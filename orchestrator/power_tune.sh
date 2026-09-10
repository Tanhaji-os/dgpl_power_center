#!/usr/bin/env bash
# ==============================================================================
# 🔋 POWER_TUNE.SH — Dynamic AC vs Battery Power & Latency Optimizer (v1.2)
# ==============================================================================
# Tuned for AMD Ryzen 5 7535HS (Zen 3+ CPPC) + NVIDIA RTX 2050 Mobile
# Delivers full 45W compute on AC, and zero-freeze "Race-to-Sleep" on Battery.
# ==============================================================================

set -euo pipefail

# Elevate to root via sudo exec if not already running as root
if [[ "${EUID:-$(id -u)}" -ne 0 ]]; then
    exec sudo bash "$0" "$@"
fi

# ANSI Color Codes
BOLD='\033[1m'
GREEN='\033[0;32m'
BLUE='\033[0;34m'
YELLOW='\033[1;33m'
CYAN='\033[0;36m'
RED='\033[0;31m'
NC='\033[0m'

get_power_source() {
    local ac_online=0
    for ps in /sys/class/power_supply/A* /sys/class/power_supply/AC* /sys/class/power_supply/ADP*; do
        if [[ -f "${ps}/online" ]]; then
            if [[ "$(cat "${ps}/online")" == "1" ]]; then
                ac_online=1
                break
            fi
        fi
    done
    echo "$ac_online"
}

apply_ac_profile() {
    echo -e "${BOLD}${CYAN}===================================================================${NC}"
    echo -e "${BOLD}${CYAN}⚡ APPLYING AC FULL-POWER PERFORMANCE PROFILE (Plugged In)${NC}"
    echo -e "${BOLD}${CYAN}===================================================================${NC}"

    # 1. AMD P-State EPP Performance
    for epp in /sys/devices/system/cpu/cpu*/cpufreq/energy_performance_preference; do
        [[ -f "$epp" ]] && echo performance > "$epp" 2>/dev/null || true
    done

    # 2. CPU Boost Enabled
    [[ -f /sys/devices/system/cpu/cpufreq/boost ]] && echo 1 > /sys/devices/system/cpu/cpufreq/boost 2>/dev/null || true

    # 3. CPU Governor
    for gov in /sys/devices/system/cpu/cpu*/cpufreq/scaling_governor; do
        [[ -f "$gov" ]] && echo performance > "$gov" 2>/dev/null || echo powersave > "$gov" 2>/dev/null || true
    done

    # 4. GPU Power Limit to Max (45W)
    nvidia-smi -pl 45 >/dev/null 2>&1 || true
    echo on > /sys/bus/pci/devices/0000:01:00.0/power/control 2>/dev/null || true

    # 5. Audio: Zero pops/clicks on AC (keep codec always-on)
    echo 0 > /sys/module/snd_hda_intel/parameters/power_save 2>/dev/null || true

    echo -e "${GREEN}✅ AC Profile Active: AMD EPP=performance, Boost=1, GPU TGP=45W, Audio power_save=0.${NC}"
}

apply_battery_profile() {
    echo -e "${BOLD}${YELLOW}===================================================================${NC}"
    echo -e "${BOLD}${YELLOW}🔋 APPLYING BATTERY ZERO-LAG EFFICIENCY PROFILE (Portable Mode)${NC}"
    echo -e "${BOLD}${YELLOW}===================================================================${NC}"

    # 1. AMD P-State EPP Race-to-Sleep (balance_performance enables fast 50ms burst + deep idle C-states)
    for epp in /sys/devices/system/cpu/cpu*/cpufreq/energy_performance_preference; do
        [[ -f "$epp" ]] && echo balance_performance > "$epp" 2>/dev/null || true
    done

    # 2. CPU Boost Dynamic Enabled (Prevents "Not Responding" UI hangs)
    [[ -f /sys/devices/system/cpu/cpufreq/boost ]] && echo 1 > /sys/devices/system/cpu/cpufreq/boost 2>/dev/null || true

    # 3. CPU Governor to Powersave (With amd-pstate-epp, powersave handles dynamic frequency scaling)
    for gov in /sys/devices/system/cpu/cpu*/cpufreq/scaling_governor; do
        [[ -f "$gov" ]] && echo powersave > "$gov" 2>/dev/null || true
    done

    # 4. Intelligent GPU Management on Battery
    if docker ps --format "{{.Names}}" 2>/dev/null | grep -E -q "spark-cuda-server|ollama"; then
        # LLM active: Cap GPU to 30W for battery endurance
        nvidia-smi -pl 30 >/dev/null 2>&1 || true
        echo on > /sys/bus/pci/devices/0000:01:00.0/power/control 2>/dev/null || true
    else
        # No LLM running: Put dGPU into D3cold (0W)
        echo auto > /sys/bus/pci/devices/0000:01:00.0/power/control 2>/dev/null || true
    fi

    # 5. Audio: 10-second timeout on battery
    echo 10 > /sys/module/snd_hda_intel/parameters/power_save 2>/dev/null || true

    # 6. Priority Scheduling for Interactive UI
    HIGH_PRIO_APPS=("kwin_wayland" "plasmashell" "pipewire" "wireplumber" "pipewire-pulse" "brave" "brave-bin" "chrome" "google-chrome" "chromium" "firefox" "antigravity-ide" "code" "dolphin" "konsole" "alacritty" "kitty" "kate" "vlc" "mpv")
    for app in "${HIGH_PRIO_APPS[@]}"; do
        for pid in $(pgrep -f "$app" 2>/dev/null || true); do
            renice -n -5 -p "$pid" >/dev/null 2>&1 || true
            ionice -c 2 -n 0 -p "$pid" >/dev/null 2>&1 || true
        done
    done

    echo -e "${GREEN}✅ Battery Profile Active: AMD EPP=balance_performance (Race-to-Sleep), Zero UI Lag, dGPU Runtime PM, Audio power_save=10.${NC}"
}

show_status() {
    echo -e "${BOLD}${CYAN}===================================================================${NC}"
    echo -e "${BOLD}${CYAN}📊 POWER & ENERGY TELEMETRY STATUS${NC}"
    echo -e "${BOLD}${CYAN}===================================================================${NC}"

    local ac_state
    ac_state=$(get_power_source)
    if [[ "$ac_state" == "1" ]]; then
        echo -e "${BOLD}Power Source:${NC} ${GREEN}🔌 AC Power (Plugged In / Charging)${NC}"
    else
        echo -e "${BOLD}Power Source:${NC} ${YELLOW}🔋 Battery (Discharging / Portable)${NC}"
    fi

    # Battery Capacity & State
    for bat in /sys/class/power_supply/BAT*; do
        if [[ -d "$bat" ]]; then
            local capacity="N/A"
            local status="N/A"
            [[ -f "${bat}/capacity" ]] && capacity="$(cat "${bat}/capacity")%"
            [[ -f "${bat}/status" ]] && status="$(cat "${bat}/status")"
            echo -e "${BOLD}Battery Health:${NC} ${capacity} (${status})"
        fi
    done

    # CPU EPP and Governor
    local epp="unknown"
    local gov="unknown"
    [[ -f /sys/devices/system/cpu/cpu0/cpufreq/energy_performance_preference ]] && epp="$(cat /sys/devices/system/cpu/cpu0/cpufreq/energy_performance_preference)"
    [[ -f /sys/devices/system/cpu/cpu0/cpufreq/scaling_governor ]] && gov="$(cat /sys/devices/system/cpu/cpu0/cpufreq/scaling_governor)"
    echo -e "${BOLD}AMD CPU Policy:${NC} Governor=${gov}, EPP=${epp}, Driver=amd-pstate-epp"

    # CPU Frequencies Sample
    echo -e "${BOLD}CPU Core Freqs:${NC} $(grep "cpu MHz" /proc/cpuinfo 2>/dev/null | head -n 4 | awk '{printf "Core" NR-1 ": " $4 " MHz  "}') ..."

    # GPU Power State
    local gpu_pm="unknown"
    [[ -f /sys/bus/pci/devices/0000:01:00.0/power/runtime_status ]] && gpu_pm="$(cat /sys/bus/pci/devices/0000:01:00.0/power/runtime_status)"
    echo -e "${BOLD}NVIDIA RTX 2050:${NC} Runtime Status=${gpu_pm}"
    nvidia-smi --query-gpu=power.draw,power.limit,temperature.gpu,utilization.gpu --format=csv,noheader 2>/dev/null || true
}

MODE="${1:-auto}"

case "$MODE" in
    ac)
        apply_ac_profile
        ;;
    bat|battery)
        apply_battery_profile
        ;;
    auto)
        ac_state=$(get_power_source)
        if [[ "$ac_state" == "1" ]]; then
            apply_ac_profile
        else
            apply_battery_profile
        fi
        ;;
    status)
        show_status
        ;;
    *)
        echo -e "${RED}Usage: power_tune.sh [ac|bat|auto|status]${NC}"
        exit 1
        ;;
esac
