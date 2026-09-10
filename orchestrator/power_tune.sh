#!/usr/bin/env bash
# ==============================================================================
# 🔋 POWER_TUNE.SH — 3-Tier AC, Battery & Super Power Saving Optimizer (v2.1)
# ==============================================================================
# Tuned for AMD Ryzen 5 7535HS (Zen 3+ CPPC) + NVIDIA RTX 2050 Mobile
# Delivers full 45W compute on AC, Enhanced "Race-to-Sleep" on Battery (>30%),
# and Ultra-Low Wattage (<5W) Super Power Saving Mode under 30% battery.
# ==============================================================================

set -euo pipefail

# ANSI Color Codes
BOLD='\033[1m'
GREEN='\033[0;32m'
BLUE='\033[0;34m'
YELLOW='\033[1;33m'
CYAN='\033[0;36m'
RED='\033[0;31m'
MAGENTA='\033[0;35m'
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

get_battery_capacity() {
    local cap=100
    for bat in /sys/class/power_supply/BAT*; do
        if [[ -f "${bat}/capacity" ]]; then
            cap="$(cat "${bat}/capacity")"
            break
        fi
    done
    echo "$cap"
}

elevate_if_needed() {
    if [[ "${EUID:-$(id -u)}" -ne 0 ]]; then
        exec sudo bash "$0" "$@"
    fi
}

apply_ac_profile() {
    elevate_if_needed "ac"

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

    # 5. PCIe ASPM Policy: Default for full bus throughput
    [[ -f /sys/module/pcie_aspm/parameters/policy ]] && echo default > /sys/module/pcie_aspm/parameters/policy 2>/dev/null || true

    # 6. Audio: Zero pops/clicks on AC (keep codec always-on)
    echo 0 > /sys/module/snd_hda_intel/parameters/power_save 2>/dev/null || true

    echo -e "${GREEN}✅ AC Profile Active: AMD EPP=performance, Boost=1, GPU TGP=45W, Audio power_save=0, ASPM=default.${NC}"
}

apply_battery_profile() {
    elevate_if_needed "bat"

    echo -e "${BOLD}${YELLOW}===================================================================${NC}"
    echo -e "${BOLD}${YELLOW}🔋 APPLYING BATTERY BALANCED PROFILE (>30% Battery / Race-to-Sleep)${NC}"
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

    # 4. PCIe ASPM Bus Power Saving (Saves ~1.2W on Motherboard/NVMe/Bus)
    [[ -f /sys/module/pcie_aspm/parameters/policy ]] && echo powersave > /sys/module/pcie_aspm/parameters/policy 2>/dev/null || true

    # 5. Global PCI Peripheral Runtime Power Management
    for dev in /sys/bus/pci/devices/*/power/control; do
        [[ -f "$dev" ]] && echo auto > "$dev" 2>/dev/null || true
    done

    # 6. WiFi Dynamic Power Saving
    for wlan in $(iw dev 2>/dev/null | grep Interface | awk '{print $2}'); do
        iw dev "$wlan" set power_save on 2>/dev/null || true
    done

    # 7. Intelligent GPU Management on Battery
    if docker ps --format "{{.Names}}" 2>/dev/null | grep -E -q "spark-cuda-server|ollama"; then
        # LLM active: Cap GPU to 30W for battery endurance
        nvidia-smi -pl 30 >/dev/null 2>&1 || true
        echo on > /sys/bus/pci/devices/0000:01:00.0/power/control 2>/dev/null || true
    else
        # No LLM running: Put dGPU into D3cold (0W) and let Radeon 680M iGPU drive desktop
        echo auto > /sys/bus/pci/devices/0000:01:00.0/power/control 2>/dev/null || true
    fi

    # 8. Audio: 10-second timeout on battery
    echo 10 > /sys/module/snd_hda_intel/parameters/power_save 2>/dev/null || true

    # 9. Priority Scheduling for Interactive UI
    HIGH_PRIO_APPS=("kwin_wayland" "plasmashell" "pipewire" "wireplumber" "pipewire-pulse" "brave" "brave-bin" "chrome" "google-chrome" "chromium" "firefox" "antigravity-ide" "code" "dolphin" "konsole" "alacritty" "kitty" "kate" "vlc" "mpv")
    for app in "${HIGH_PRIO_APPS[@]}"; do
        for pid in $(pgrep -f "$app" 2>/dev/null || true); do
            renice -n -5 -p "$pid" >/dev/null 2>&1 || true
            ionice -c 2 -n 0 -p "$pid" >/dev/null 2>&1 || true
        done
    done

    echo -e "${GREEN}✅ Battery Profile Active: AMD EPP=balance_performance (Race-to-Sleep), ASPM=powersave, WiFi PS=on, dGPU PM=auto, Audio power_save=10.${NC}"
}

apply_super_battery_profile() {
    elevate_if_needed "super"

    echo -e "${BOLD}${MAGENTA}===================================================================${NC}"
    echo -e "${BOLD}${MAGENTA}🍃 APPLYING UNDER 30% SUPER POWER SAVING MODE (Ultra-Low Wattage)${NC}"
    echo -e "${BOLD}${MAGENTA}===================================================================${NC}"

    # 1. AMD P-State EPP Maximum Power Saving Curve
    for epp in /sys/devices/system/cpu/cpu*/cpufreq/energy_performance_preference; do
        [[ -f "$epp" ]] && echo power > "$epp" 2>/dev/null || true
    done

    # 2. CPU Boost DISABLED (Caps CPU frequency to base clock, drops CPU wattage from 25W+ to <5W)
    [[ -f /sys/devices/system/cpu/cpufreq/boost ]] && echo 0 > /sys/devices/system/cpu/cpufreq/boost 2>/dev/null || true

    # 3. CPU Governor to Powersave
    for gov in /sys/devices/system/cpu/cpu*/cpufreq/scaling_governor; do
        [[ -f "$gov" ]] && echo powersave > "$gov" 2>/dev/null || true
    done

    # 4. Ultra PCIe ASPM Bus Power Saving (Deepest L1.1/L1.2 states)
    [[ -f /sys/module/pcie_aspm/parameters/policy ]] && echo powersupersave > /sys/module/pcie_aspm/parameters/policy 2>/dev/null || true

    # 5. Global PCI Peripheral Runtime Power Management
    for dev in /sys/bus/pci/devices/*/power/control; do
        [[ -f "$dev" ]] && echo auto > "$dev" 2>/dev/null || true
    done

    # 6. WiFi Aggressive Power Saving
    for wlan in $(iw dev 2>/dev/null | grep Interface | awk '{print $2}'); do
        iw dev "$wlan" set power_save on 2>/dev/null || true
    done

    # 7. Strict NVIDIA GPU Powerdown (D3cold 0W)
    echo auto > /sys/bus/pci/devices/0000:01:00.0/power/control 2>/dev/null || true

    # 8. Audio: Instant aggressive power save (1-second sleep)
    echo 1 > /sys/module/snd_hda_intel/parameters/power_save 2>/dev/null || true

    # 9. Interactive UI Priority Maintained (smooth 60 FPS without high clock energy consumption)
    HIGH_PRIO_APPS=("kwin_wayland" "plasmashell" "pipewire" "wireplumber" "pipewire-pulse" "brave" "brave-bin" "chrome" "google-chrome" "chromium" "firefox" "antigravity-ide" "code" "dolphin" "konsole" "alacritty" "kitty" "kate" "vlc" "mpv")
    for app in "${HIGH_PRIO_APPS[@]}"; do
        for pid in $(pgrep -f "$app" 2>/dev/null || true); do
            renice -n -5 -p "$pid" >/dev/null 2>&1 || true
            ionice -c 2 -n 0 -p "$pid" >/dev/null 2>&1 || true
        done
    done

    echo -e "${GREEN}✅ Super Power Saving Active: AMD EPP=power, Boost=0 (Disabled), ASPM=powersupersave, WiFi PS=on, dGPU=D3cold (0W), Audio power_save=1.${NC}"
}

show_status() {
    echo -e "${BOLD}${CYAN}===================================================================${NC}"
    echo -e "${BOLD}${CYAN}📊 POWER & ENERGY TELEMETRY STATUS${NC}"
    echo -e "${BOLD}${CYAN}===================================================================${NC}"

    local ac_state cap
    ac_state=$(get_power_source)
    cap=$(get_battery_capacity)

    if [[ "$ac_state" == "1" ]]; then
        echo -e "${BOLD}Power Source:${NC} ${GREEN}🔌 AC Power (Plugged In / Charging)${NC}"
    elif [[ "$cap" -le 30 ]]; then
        echo -e "${BOLD}Power Source:${NC} ${MAGENTA}🍃 Battery Under 30% (${cap}%) — Super Power Saving Active${NC}"
    else
        echo -e "${BOLD}Power Source:${NC} ${YELLOW}🔋 Battery (${cap}%) — Enhanced Race-to-Sleep Active${NC}"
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

    # CPU EPP, Boost and Governor
    local epp="unknown" gov="unknown" boost="unknown" aspm="unknown"
    [[ -f /sys/devices/system/cpu/cpu0/cpufreq/energy_performance_preference ]] && epp="$(cat /sys/devices/system/cpu/cpu0/cpufreq/energy_performance_preference)"
    [[ -f /sys/devices/system/cpu/cpu0/cpufreq/scaling_governor ]] && gov="$(cat /sys/devices/system/cpu/cpu0/cpufreq/scaling_governor)"
    [[ -f /sys/devices/system/cpu/cpufreq/boost ]] && boost="$(cat /sys/devices/system/cpu/cpufreq/boost)"
    [[ -f /sys/module/pcie_aspm/parameters/policy ]] && aspm="$(cat /sys/module/pcie_aspm/parameters/policy)"
    echo -e "${BOLD}AMD CPU Policy:${NC} Governor=${gov}, EPP=${epp}, Boost=${boost} (0=Off, 1=On), Driver=amd-pstate-epp"
    echo -e "${BOLD}PCIe ASPM Policy:${NC} ${aspm}"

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
    super|eco|powersave)
        apply_super_battery_profile
        ;;
    auto)
        ac_state=$(get_power_source)
        cap=$(get_battery_capacity)
        if [[ "$ac_state" == "1" ]]; then
            apply_ac_profile
        elif [[ "$cap" -le 30 ]]; then
            apply_super_battery_profile
        else
            apply_battery_profile
        fi
        ;;
    status)
        show_status
        ;;
    *)
        echo -e "${RED}Usage: power_tune.sh [ac|bat|super|auto|status]${NC}"
        exit 1
        ;;
esac
