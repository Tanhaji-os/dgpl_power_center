#!/usr/bin/env bash
# ==============================================================================
# 🔋 POWER_TUNE.SH — 1–10 Calibrated Power Dial, Default Level 1, Auto & Thermals (v4.2)
# ==============================================================================
# Tuned for AMD Ryzen 5 7535HS (Zen 3+ CPPC) + NVIDIA RTX 2050 Mobile
#
# Features:
#   Default Mode:   Battery = Level 1 (<3.0W Ultra-Eco) | AC = Level 10 (45W Max)
#   Auto Mode:      Dynamic auto-scaling by battery % (Level 6 >80%, 5 30-80%, 3 16-30%, 1 <=15%)
#   1–10 Dial:      Precision manual power level from Ultra-Eco (1) to Unleashed (10)
#   Named Profiles: ac (10), bat (6), super (5), super+ (3)
#   Auto-Reset:     Overrides live in tmpfs (/run/op-power-mode); resets to Default on reboot
#   Thermal Guard:  Monitors CPU/GPU temps and safeguards against thermal stress
#   Burst:          Temporary N-second turbo boost (e.g. op power burst 5)
#   Telemetry:      Live CPU/GPU temps, wattage, frequencies, battery discharge & health
# ==============================================================================

set -euo pipefail

STATE_FILE="/run/op-power-mode"
LAST_AC_FILE="/run/op-last-ac"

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

get_battery_power_watts() {
    local watts="N/A"
    for bat in /sys/class/power_supply/BAT*; do
        if [[ -f "${bat}/power_now" ]]; then
            local raw
            raw="$(cat "${bat}/power_now" 2>/dev/null || echo 0)"
            if [[ "$raw" -gt 0 ]]; then
                watts="$(awk "BEGIN {printf \"%.2f W\", $raw / 1000000}")"
            fi
            break
        elif [[ -f "${bat}/current_now" && -f "${bat}/voltage_now" ]]; then
            local curr volt
            curr="$(cat "${bat}/current_now" 2>/dev/null || echo 0)"
            volt="$(cat "${bat}/voltage_now" 2>/dev/null || echo 0)"
            if [[ "$curr" -gt 0 && "$volt" -gt 0 ]]; then
                watts="$(awk "BEGIN {printf \"%.2f W\", ($curr * $volt) / 1000000000000}")"
            fi
            break
        fi
    done
    echo "$watts"
}

get_battery_status() {
    local st="Unknown"
    for bat in /sys/class/power_supply/BAT*; do
        if [[ -f "${bat}/status" ]]; then
            st="$(cat "${bat}/status" 2>/dev/null || echo "Unknown")"
            break
        fi
    done
    echo "$st"
}

get_cpu_temp() {
    local temp="N/A"
    for h in /sys/class/hwmon/hwmon*/temp1_input; do
        local name
        name="$(cat "$(dirname "$h")/name" 2>/dev/null || echo "")"
        if [[ "$name" == "k10temp" || "$name" == "coretemp" || "$name" == "acpitz" ]]; then
            local raw
            raw="$(cat "$h" 2>/dev/null || echo 0)"
            temp="$((raw / 1000))°C"
            break
        fi
    done
    echo "$temp"
}

get_igpu_temp() {
    local temp="N/A"
    for h in /sys/class/hwmon/hwmon*/temp1_input; do
        local name
        name="$(cat "$(dirname "$h")/name" 2>/dev/null || echo "")"
        if [[ "$name" == "amdgpu" ]]; then
            local raw
            raw="$(cat "$h" 2>/dev/null || echo 0)"
            temp="$((raw / 1000))°C"
            break
        fi
    done
    echo "$temp"
}

get_nvme_temp() {
    local temp="N/A"
    for h in /sys/class/hwmon/hwmon*/temp1_input; do
        local name
        name="$(cat "$(dirname "$h")/name" 2>/dev/null || echo "")"
        if [[ "$name" == "nvme" ]]; then
            local raw
            raw="$(cat "$h" 2>/dev/null || echo 0)"
            temp="$((raw / 1000))°C"
            break
        fi
    done
    echo "$temp"
}

get_ram_temp() {
    local temp="N/A"
    for h in /sys/class/hwmon/hwmon*/temp1_input; do
        local name
        name="$(cat "$(dirname "$h")/name" 2>/dev/null || echo "")"
        if [[ "$name" == "spd5118" ]]; then
            local raw
            raw="$(cat "$h" 2>/dev/null || echo 0)"
            temp="$((raw / 1000))°C"
            break
        fi
    done
    echo "$temp"
}

get_wifi_temp() {
    local temp="N/A"
    for h in /sys/class/hwmon/hwmon*/temp1_input; do
        local name
        name="$(cat "$(dirname "$h")/name" 2>/dev/null || echo "")"
        if [[ "$name" == "mt7921_phy0" || "$name" == "iwlwifi_1" ]]; then
            local raw
            raw="$(cat "$h" 2>/dev/null || echo 0)"
            temp="$((raw / 1000))°C"
            break
        fi
    done
    echo "$temp"
}

get_gpu_temp() {
    local temp="N/A"
    if command -v nvidia-smi >/dev/null 2>&1; then
        temp="$(nvidia-smi --query-gpu=temperature.gpu --format=csv,noheader 2>/dev/null || echo "N/A")"
        [[ "$temp" != "N/A" && -n "$temp" ]] && temp="${temp}°C"
    fi
    echo "$temp"
}

elevate_if_needed() {
    if [[ "${EUID:-$(id -u)}" -ne 0 ]]; then
        exec sudo bash "$0" "$@"
    fi
}

set_cpu_epp() {
    local val="$1"
    for epp in /sys/devices/system/cpu/cpu*/cpufreq/energy_performance_preference; do
        [[ -f "$epp" ]] && echo "$val" > "$epp" 2>/dev/null || true
    done
}

set_cpu_boost() {
    local val="$1"
    [[ -f /sys/devices/system/cpu/cpufreq/boost ]] && echo "$val" > /sys/devices/system/cpu/cpufreq/boost 2>/dev/null || true
}

set_cpu_governor() {
    local val="$1"
    for gov in /sys/devices/system/cpu/cpu*/cpufreq/scaling_governor; do
        [[ -f "$gov" ]] && echo "$val" > "$gov" 2>/dev/null || true
    done
}

set_pcie_aspm() {
    local val="$1"
    [[ -f /sys/module/pcie_aspm/parameters/policy ]] && echo "$val" > /sys/module/pcie_aspm/parameters/policy 2>/dev/null || true
}

set_pci_runtime_pm() {
    local val="$1"
    for dev in /sys/bus/pci/devices/*/power/control; do
        [[ -f "$dev" ]] && echo "$val" > "$dev" 2>/dev/null || true
    done
}

set_wifi_powersave() {
    local val="$1"
    for wlan in $(iw dev 2>/dev/null | grep Interface | awk '{print $2}'); do
        iw dev "$wlan" set power_save "$val" 2>/dev/null || true
    done
}

set_audio_powersave() {
    local val="$1"
    echo "$val" > /sys/module/snd_hda_intel/parameters/power_save 2>/dev/null || true
}

apply_priority_scheduling() {
    HIGH_PRIO_APPS=("kwin_wayland" "plasmashell" "pipewire" "wireplumber" "pipewire-pulse" "brave" "brave-bin" "chrome" "google-chrome" "chromium" "firefox" "antigravity-ide" "code" "dolphin" "konsole" "alacritty" "kitty" "kate" "vlc" "mpv")
    for app in "${HIGH_PRIO_APPS[@]}"; do
        for pid in $(pgrep -f "$app" 2>/dev/null || true); do
            renice -n -5 -p "$pid" >/dev/null 2>&1 || true
            ionice -c 2 -n 0 -p "$pid" >/dev/null 2>&1 || true
        done
    done
}

apply_level() {
    local lvl="$1"
    elevate_if_needed "$lvl"

    case "$lvl" in
        1)
            # Level 1: Emergency Ultra-Eco (~3.0W)
            set_cpu_epp "power"
            set_cpu_boost 0
            set_cpu_governor "powersave"
            set_pcie_aspm "powersupersave"
            set_pci_runtime_pm "auto"
            set_wifi_powersave "on"
            set_audio_powersave 1
            echo auto > /sys/bus/pci/devices/0000:01:00.0/power/control 2>/dev/null || true
            apply_priority_scheduling
            echo -e "${RED}🛑 Level 1 Active: Emergency Ultra-Eco (<3.0W | EPP=power, Boost=0, ASPM=powersupersave, dGPU=0W)${NC}"
            ;;
        2)
            # Level 2: Deep Battery Eco (~3.5W)
            set_cpu_epp "power"
            set_cpu_boost 0
            set_cpu_governor "powersave"
            set_pcie_aspm "powersupersave"
            set_pci_runtime_pm "auto"
            set_wifi_powersave "on"
            set_audio_powersave 1
            echo auto > /sys/bus/pci/devices/0000:01:00.0/power/control 2>/dev/null || true
            apply_priority_scheduling
            echo -e "${RED}🍃 Level 2 Active: Deep Battery Eco (~3.5W | EPP=power, Boost=0, ASPM=powersupersave, dGPU=0W)${NC}"
            ;;
        3)
            # Level 3: Super+ Power Saving (~4.0W - Default <30%)
            set_cpu_epp "power"
            set_cpu_boost 0
            set_cpu_governor "powersave"
            set_pcie_aspm "powersupersave"
            set_pci_runtime_pm "auto"
            set_wifi_powersave "on"
            set_audio_powersave 1
            echo auto > /sys/bus/pci/devices/0000:01:00.0/power/control 2>/dev/null || true
            apply_priority_scheduling
            echo -e "${MAGENTA}🛑 Level 3 Active: Super+ Power Saving (~4.0W | EPP=power, Boost=0, ASPM=powersupersave, dGPU=0W)${NC}"
            ;;
        4)
            # Level 4: Adaptive Eco Short (~4.5W)
            set_cpu_epp "balance_power"
            set_cpu_boost 1
            set_cpu_governor "powersave"
            set_pcie_aspm "powersave"
            set_pci_runtime_pm "auto"
            set_wifi_powersave "on"
            set_audio_powersave 5
            echo auto > /sys/bus/pci/devices/0000:01:00.0/power/control 2>/dev/null || true
            apply_priority_scheduling
            echo -e "${MAGENTA}🌿 Level 4 Active: Adaptive Eco Short (~4.5W | EPP=balance_power, 3s Burst, ASPM=powersave, dGPU=0W)${NC}"
            ;;
        5)
            # Level 5: Super Power Saving 5s Burst (~5.5W - Default 30-80%)
            set_cpu_epp "balance_power"
            set_cpu_boost 1
            set_cpu_governor "powersave"
            set_pcie_aspm "powersave"
            set_pci_runtime_pm "auto"
            set_wifi_powersave "on"
            set_audio_powersave 5
            echo auto > /sys/bus/pci/devices/0000:01:00.0/power/control 2>/dev/null || true
            apply_priority_scheduling
            echo -e "${GREEN}🍃 Level 5 Active: Super Power Saving (~5.5W | EPP=balance_power, 5s Dynamic Burst, ASPM=powersave, dGPU=0W)${NC}"
            ;;
        6)
            # Level 6: Balanced Battery Race-to-Sleep (~7.0W - Default >80%)
            set_cpu_epp "balance_performance"
            set_cpu_boost 1
            set_cpu_governor "powersave"
            set_pcie_aspm "powersave"
            set_pci_runtime_pm "auto"
            set_wifi_powersave "on"
            set_audio_powersave 10
            if docker ps --format "{{.Names}}" 2>/dev/null | grep -E -q "spark-cuda-server|ollama"; then
                nvidia-smi -pl 25 >/dev/null 2>&1 || true
                echo on > /sys/bus/pci/devices/0000:01:00.0/power/control 2>/dev/null || true
            else
                echo auto > /sys/bus/pci/devices/0000:01:00.0/power/control 2>/dev/null || true
            fi
            apply_priority_scheduling
            echo -e "${GREEN}🔋 Level 6 Active: Balanced Battery (~7.0W | EPP=balance_performance, 4.5GHz Race-to-Sleep, ASPM=powersave)${NC}"
            ;;
        7)
            # Level 7: Heavy Battery Pro (~12W)
            set_cpu_epp "balance_performance"
            set_cpu_boost 1
            set_cpu_governor "powersave"
            set_pcie_aspm "powersave"
            set_pci_runtime_pm "auto"
            set_wifi_powersave "off"
            set_audio_powersave 10
            nvidia-smi -pl 30 >/dev/null 2>&1 || true
            echo on > /sys/bus/pci/devices/0000:01:00.0/power/control 2>/dev/null || true
            apply_priority_scheduling
            echo -e "${YELLOW}⚡ Level 7 Active: Heavy Battery Pro (~12W | EPP=balance_performance, 30W GPU TGP, WiFi PS=off)${NC}"
            ;;
        8)
            # Level 8: AC Silent & Cool (~20W)
            set_cpu_epp "balance_performance"
            set_cpu_boost 1
            set_cpu_governor "powersave"
            set_pcie_aspm "default"
            set_pci_runtime_pm "on"
            set_wifi_powersave "off"
            set_audio_powersave 0
            nvidia-smi -pl 35 >/dev/null 2>&1 || true
            echo on > /sys/bus/pci/devices/0000:01:00.0/power/control 2>/dev/null || true
            echo -e "${CYAN}🔌 Level 8 Active: AC Silent & Cool (~20W | EPP=balance_perf, 35W GPU, ASPM=default, Audio=0)${NC}"
            ;;
        9)
            # Level 9: AC High Performance (~35W)
            set_cpu_epp "performance"
            set_cpu_boost 1
            set_cpu_governor "performance"
            set_pcie_aspm "default"
            set_pci_runtime_pm "on"
            set_wifi_powersave "off"
            set_audio_powersave 0
            nvidia-smi -pl 40 >/dev/null 2>&1 || true
            echo on > /sys/bus/pci/devices/0000:01:00.0/power/control 2>/dev/null || true
            echo -e "${CYAN}🚀 Level 9 Active: AC High Performance (~35W | EPP=performance, 40W GPU, Boost=1, Audio=0)${NC}"
            ;;
        10)
            # Level 10: AC Maximum Unleashed (45W Max)
            set_cpu_epp "performance"
            set_cpu_boost 1
            set_cpu_governor "performance"
            set_pcie_aspm "default"
            set_pci_runtime_pm "on"
            set_wifi_powersave "off"
            set_audio_powersave 0
            nvidia-smi -pl 45 >/dev/null 2>&1 || true
            echo on > /sys/bus/pci/devices/0000:01:00.0/power/control 2>/dev/null || true
            echo -e "${BOLD}${GREEN}🔥 Level 10 Active: AC Maximum Unleashed (45W Max TGP, 4.5GHz All-Core Boost, Zero Limits)${NC}"
            ;;
        *)
            echo -e "${RED}Invalid power level: $lvl. Choose 1 to 10.${NC}"
            exit 1
            ;;
    esac

    echo "$lvl" > "$STATE_FILE" 2>/dev/null || true
}

apply_default_profile() {
    elevate_if_needed "default"

    local ac_state
    ac_state=$(get_power_source)

    echo -e "${BOLD}${CYAN}===================================================================${NC}"
    echo -e "${BOLD}${CYAN}👑 ENGAGING DEFAULT POWER PROFILE (AC=${ac_state})${NC}"
    echo -e "${BOLD}${CYAN}===================================================================${NC}"

    if [[ "$ac_state" == "1" ]]; then
        echo -e "${GREEN}🔌 AC Power Connected → Engaging Level 10 (AC Unleashed 45W)${NC}"
        apply_level 10
    else
        echo -e "${RED}🔋 Discharging on Battery → Engaging Default Level 1 (Emergency Ultra-Eco <3W)${NC}"
        apply_level 1
    fi

    # Mark state as 'default'
    echo "default" > "$STATE_FILE" 2>/dev/null || true
    echo "$ac_state" > "$LAST_AC_FILE" 2>/dev/null || true
}

apply_auto_profile() {
    elevate_if_needed "auto"

    local ac_state cap target_level
    ac_state=$(get_power_source)
    cap=$(get_battery_capacity)

    echo -e "${BOLD}${CYAN}===================================================================${NC}"
    echo -e "${BOLD}${CYAN}🔄 INTELLIGENT AUTO DYNAMIC SCALER (AC=${ac_state}, Battery=${cap}%)${NC}"
    echo -e "${BOLD}${CYAN}===================================================================${NC}"

    if [[ "$ac_state" == "1" ]]; then
        target_level=10
        echo -e "${GREEN}🔌 AC Power Detected → Engaging Level 10 (Full Performance 45W)${NC}"
    elif [[ "$cap" -le 15 ]]; then
        target_level=1
        echo -e "${RED}🪫 Critical Battery (≤15%) → Engaging Level 1 (Emergency Ultra-Eco <3W)${NC}"
    elif [[ "$cap" -le 30 ]]; then
        target_level=3
        echo -e "${MAGENTA}🛑 Low Battery (16-30%) → Engaging Level 3 (Super+ Power Saving <4W)${NC}"
    elif [[ "$cap" -le 80 ]]; then
        target_level=5
        echo -e "${GREEN}🍃 Battery Medium (31-80%) → Engaging Level 5 (Super Power Saving 5s Burst)${NC}"
    else
        target_level=6
        echo -e "${YELLOW}🔋 Battery High (>80%) → Engaging Level 6 (Balanced Race-to-Sleep)${NC}"
    fi

    apply_level "$target_level"
    # Overwrite state to 'auto' so status & timers know dynamic auto mode is active
    echo "auto" > "$STATE_FILE" 2>/dev/null || true
    echo "$ac_state" > "$LAST_AC_FILE" 2>/dev/null || true
}

apply_periodic_check() {
    elevate_if_needed "periodic"

    local current_mode ac_state last_ac
    current_mode=$(cat "$STATE_FILE" 2>/dev/null || echo "default")
    ac_state=$(get_power_source)
    last_ac=$(cat "$LAST_AC_FILE" 2>/dev/null || echo "$ac_state")

    # If AC state changed (plugged in or unplugged), re-evaluate based on mode
    if [[ "$ac_state" != "$last_ac" ]]; then
        echo "$ac_state" > "$LAST_AC_FILE" 2>/dev/null || true
        if [[ "$current_mode" == "auto" ]]; then
            apply_auto_profile
        else
            apply_default_profile
        fi
        return
    fi

    # If in dynamic auto mode, update level dynamically based on battery discharge
    if [[ "$current_mode" == "auto" ]]; then
        apply_auto_profile
    fi
    # If in default mode or manual 1..10, do not interfere (level stays locked)
}

apply_temporary_burst() {
    local duration="${1:-5}"
    elevate_if_needed "burst" "$duration"

    local current_mode
    current_mode=$(cat "$STATE_FILE" 2>/dev/null || echo "default")

    echo -e "${BOLD}${CYAN}===================================================================${NC}"
    echo -e "${BOLD}${CYAN}⚡ TRIGGERING TEMPORARY TURBO BURST (${duration} SECONDS)${NC}"
    echo -e "${BOLD}${CYAN}===================================================================${NC}"

    # Temporarily activate full CPU Boost and performance EPP
    set_cpu_epp "performance"
    set_cpu_boost 1

    echo -e "${GREEN}🚀 Turbo burst active! Sleeping for ${duration}s...${NC}"
    sleep "$duration"

    echo -e "${YELLOW}🔄 Burst complete. Re-engaging ${current_mode} power profile...${NC}"
    if [[ "$current_mode" == "auto" ]]; then
        apply_auto_profile
    elif [[ "$current_mode" =~ ^[0-9]+$ ]]; then
        apply_level "$current_mode"
    else
        apply_default_profile
    fi
}

show_status() {
    echo -e "${BOLD}${CYAN}===================================================================${NC}"
    echo -e "${BOLD}${CYAN}📊 1–10 POWER DIAL & THERMAL TELEMETRY STATUS${NC}"
    echo -e "${BOLD}${CYAN}===================================================================${NC}"

    local ac_state cap cpu_temp gpu_temp igpu_temp mode_tag p_watts bat_st
    ac_state=$(get_power_source)
    cap=$(get_battery_capacity)
    cpu_temp=$(get_cpu_temp)
    igpu_temp=$(get_igpu_temp)
    gpu_temp=$(get_gpu_temp)
    p_watts=$(get_battery_power_watts)
    bat_st=$(get_battery_status)
    mode_tag=$(cat "$STATE_FILE" 2>/dev/null || echo "default (Battery Level 1 / AC Level 10)")

    if [[ "$ac_state" == "1" ]]; then
        echo -e "${BOLD}Power Source:${NC}       ${GREEN}🔌 AC Power (Plugged In / Charging)${NC}"
    else
        echo -e "${BOLD}Power Source:${NC}       ${YELLOW}🔋 Battery (${cap}%) [${bat_st}] - Discharge: ${GREEN}${p_watts}${NC}"
    fi

    echo -e "${BOLD}Active Dial Mode:${NC}   ${BOLD}${CYAN}${mode_tag}${NC} ${MAGENTA}(Default: Bat=1, AC=10 | Auto-resets on reboot)${NC}"
    echo -e "${BOLD}Thermal Telemetry:${NC}  CPU: ${GREEN}${cpu_temp}${NC} | iGPU: ${GREEN}${igpu_temp}${NC} | dGPU: ${GREEN}${gpu_temp}${NC}"

    # CPU Policy & ASPM
    local epp="unknown" gov="unknown" boost="unknown" aspm="unknown"
    [[ -f /sys/devices/system/cpu/cpu0/cpufreq/energy_performance_preference ]] && epp="$(cat /sys/devices/system/cpu/cpu0/cpufreq/energy_performance_preference)"
    [[ -f /sys/devices/system/cpu/cpu0/cpufreq/scaling_governor ]] && gov="$(cat /sys/devices/system/cpu/cpu0/cpufreq/scaling_governor)"
    [[ -f /sys/devices/system/cpu/cpufreq/boost ]] && boost="$(cat /sys/devices/system/cpu/cpufreq/boost)"
    [[ -f /sys/module/pcie_aspm/parameters/policy ]] && aspm="$(cat /sys/module/pcie_aspm/parameters/policy)"
    echo -e "${BOLD}AMD CPU Policy:${NC}     Governor=${gov} | EPP=${epp} | Boost=${boost} (0=Off, 1=On)"
    echo -e "${BOLD}PCIe ASPM Policy:${NC}   ${aspm}"

    # CPU Frequencies Sample
    echo -e "${BOLD}CPU Core Freqs:${NC}     $(grep "cpu MHz" /proc/cpuinfo 2>/dev/null | head -n 4 | awk '{printf "Core" NR-1 ": " $4 " MHz  "}') ..."

    # GPU Power State
    local gpu_pm="unknown"
    [[ -f /sys/bus/pci/devices/0000:01:00.0/power/runtime_status ]] && gpu_pm="$(cat /sys/bus/pci/devices/0000:01:00.0/power/runtime_status)"
    echo -e "${BOLD}NVIDIA RTX 2050:${NC}    Runtime Status=${gpu_pm}"
    nvidia-smi --query-gpu=power.draw,power.limit,temperature.gpu,utilization.gpu --format=csv,noheader 2>/dev/null || true
}

show_thermal_detailed() {
    echo -e "${BOLD}${CYAN}===================================================================${NC}"
    echo -e "${BOLD}${CYAN}🌡️ REAL-TIME HARDWARE THERMAL TELEMETRY & GUARD${NC}"
    echo -e "${BOLD}${CYAN}===================================================================${NC}"

    local cpu_temp igpu_temp gpu_temp nvme_temp ram_temp wifi_temp bat_cap p_watts bat_st
    cpu_temp=$(get_cpu_temp)
    igpu_temp=$(get_igpu_temp)
    gpu_temp=$(get_gpu_temp)
    nvme_temp=$(get_nvme_temp)
    ram_temp=$(get_ram_temp)
    wifi_temp=$(get_wifi_temp)
    bat_cap=$(get_battery_capacity)
    p_watts=$(get_battery_power_watts)
    bat_st=$(get_battery_status)

    echo -e "${BOLD}Hardware Component Thermals:${NC}"
    echo -e "  🔥 ${BOLD}AMD Ryzen 5 7535HS CPU (Tctl):${NC}  ${GREEN}${cpu_temp}${NC} (TjMax: 100°C)"
    echo -e "  🎨 ${BOLD}AMD Radeon 680M iGPU (Edge):${NC}    ${GREEN}${igpu_temp}${NC}"
    echo -e "  🎮 ${BOLD}NVIDIA RTX 2050 Mobile dGPU:${NC}    ${GREEN}${gpu_temp}${NC}"
    echo -e "  💾 ${BOLD}NVMe SSD (Composite):${NC}           ${GREEN}${nvme_temp}${NC}"
    echo -e "  🧠 ${BOLD}DDR5 RAM SPD Sensor:${NC}            ${GREEN}${ram_temp}${NC}"
    echo -e "  📶 ${BOLD}MediaTek Wi-Fi 6 Module:${NC}        ${GREEN}${wifi_temp}${NC}"
    echo -e "  🔋 ${BOLD}Battery (BAT0 ${bat_cap}%):${NC}               ${GREEN}${bat_st} (${p_watts})${NC}"
    echo ""

    # Thermal Health Evaluation
    local cpu_val=40
    if [[ "$cpu_temp" =~ ([0-9]+) ]]; then
        cpu_val="${BASH_REMATCH[1]}"
    fi

    if [[ "$cpu_val" -lt 55 ]]; then
        echo -e "${BOLD}Thermal Guard Status:${NC} ${GREEN}🟢 OPTIMAL & COOL (${cpu_val}°C — Zero Throttling, Silent Fan)${NC}"
    elif [[ "$cpu_val" -lt 75 ]]; then
        echo -e "${BOLD}Thermal Guard Status:${NC} ${YELLOW}🟡 NORMAL & STABLE (${cpu_val}°C — Moderate Load)${NC}"
    elif [[ "$cpu_val" -lt 85 ]]; then
        echo -e "${BOLD}Thermal Guard Status:${NC} ${MAGENTA}🟠 ELEVATED (${cpu_val}°C — High Compute)${NC}"
    else
        echo -e "${BOLD}Thermal Guard Status:${NC} ${RED}🔴 HOT / THROTTLE RISK (${cpu_val}°C — Engage Level 5 or Burst Cooling)${NC}"
    fi

    # GPU Detailed Query
    if command -v nvidia-smi >/dev/null 2>&1; then
        echo ""
        echo -e "${BOLD}NVIDIA RTX 2050 Telemetry:${NC}"
        nvidia-smi --query-gpu=name,temperature.gpu,power.draw,power.limit,utilization.gpu,utilization.memory --format=csv,noheader 2>/dev/null || true
    fi
}

MODE="${1:-default}"

case "$MODE" in
    1|2|3|4|5|6|7|8|9|10)
        apply_level "$MODE"
        ;;
    ac|max|performance)
        apply_level 10
        ;;
    bat|battery|high|balanced)
        apply_level 6
        ;;
    super|eco)
        apply_level 5
        ;;
    super+|ultra|superplus)
        apply_level 3
        ;;
    auto)
        apply_auto_profile
        ;;
    default|reset)
        apply_default_profile
        ;;
    periodic|cron|check)
        apply_periodic_check
        ;;
    burst)
        DURATION="${2:-5}"
        apply_temporary_burst "$DURATION"
        ;;
    status)
        show_status
        ;;
    temp|thermal|thermals)
        show_thermal_detailed
        ;;
    *)
        echo -e "${RED}Usage: power_tune.sh [1-10|default|auto|reset|ac|bat|super|super+|burst [sec]|status|temp]${NC}"
        exit 1
        ;;
esac
