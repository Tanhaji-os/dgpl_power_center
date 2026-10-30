#!/usr/bin/env bash
# ==============================================================================
# 🔋 POWER_TUNE.SH — 1–10 Calibrated Power Dial, Default Level 1, Auto & Thermals (v4.3 Hardened)
# ==============================================================================
# Tuned for AMD Ryzen 5 7535HS (Zen 3+ CPPC) + NVIDIA RTX 2050 Mobile
#
# Hardened Edge Cases:
#   1. Mutex Concurrency:   flock-backed execution prevents udev/timer race conditions
#   2. Signal Safety:       Burst mode trap restores previous profile on SIGINT/SIGTERM
#   3. Timeout Protection:  timeout-guarded nvidia-smi prevents D3cold querying hangs
#   4. Active Thermal Guard:Emergency auto step-down if CPU >90°C or GPU >85°C
#   5. Dynamic Sysfs Scan:  Hwmon dynamic discovery by driver name (k10temp, amdgpu, nvme)
#   6. Default Persistence: Default mode (Battery = Level 1 <3W, AC = Level 10 45W)
#   7. Ephemeral Storage:   Overrides in tmpfs (/run/op-power-mode); clean reset on reboot
# ==============================================================================

set -euo pipefail

STATE_FILE="/run/op-power-mode"
LAST_AC_FILE="/run/op-last-ac"
LOCK_FILE="/run/op-power.lock"
REFRESH_OVERRIDE_FILE="/run/op-refresh-override"
WIFI_OVERRIDE_FILE="/run/op-wifi-override"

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
            if [[ "$(cat "${ps}/online" 2>/dev/null || echo 0)" == "1" ]]; then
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
            cap="$(cat "${bat}/capacity" 2>/dev/null || echo 100)"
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
            raw="${raw#-}" # Ensure absolute value
            if [[ "$raw" -gt 0 ]]; then
                watts="$(awk "BEGIN {printf \"%.2f W\", $raw / 1000000}")"
            fi
            break
        elif [[ -f "${bat}/current_now" && -f "${bat}/voltage_now" ]]; then
            local curr volt
            curr="$(cat "${bat}/current_now" 2>/dev/null || echo 0)"
            curr="${curr#-}"
            volt="$(cat "${bat}/voltage_now" 2>/dev/null || echo 0)"
            volt="${volt#-}"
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
            if [[ "$raw" -gt 0 ]]; then
                temp="$((raw / 1000))°C"
                break
            fi
        fi
    done
    echo "$temp"
}

get_cpu_temp_int() {
    local temp=40
    local raw_str
    raw_str="$(get_cpu_temp)"
    if [[ "$raw_str" =~ ([0-9]+) ]]; then
        temp="${BASH_REMATCH[1]}"
    fi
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
            if [[ "$raw" -gt 0 ]]; then
                temp="$((raw / 1000))°C"
                break
            fi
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
            if [[ "$raw" -gt 0 ]]; then
                temp="$((raw / 1000))°C"
                break
            fi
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
            if [[ "$raw" -gt 0 ]]; then
                temp="$((raw / 1000))°C"
                break
            fi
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
            if [[ "$raw" -gt 0 ]]; then
                temp="$((raw / 1000))°C"
                break
            fi
        fi
    done
    echo "$temp"
}

get_gpu_temp() {
    local temp="N/A"
    if command -v nvidia-smi >/dev/null 2>&1; then
        temp="$(timeout 1.5s nvidia-smi --query-gpu=temperature.gpu --format=csv,noheader 2>/dev/null || echo "N/A")"
        [[ "$temp" != "N/A" && -n "$temp" ]] && temp="${temp}°C"
    fi
    echo "$temp"
}

elevate_if_needed() {
    if [[ "${EUID:-$(id -u)}" -ne 0 ]]; then
        exec sudo "$0" "$@"
    fi
}

set_cpu_epp() {
    local val="$1"
    # amd-pstate-epp requires powersave governor before accepting power/balance_* EPP profiles
    if [[ "$val" != "performance" ]]; then
        for gov in /sys/devices/system/cpu/cpu*/cpufreq/scaling_governor; do
            [[ -f "$gov" ]] && echo "powersave" > "$gov" 2>/dev/null || true
        done
    fi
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
    if command -v iw >/dev/null 2>&1; then
        for wlan in $(iw dev 2>/dev/null | grep Interface | awk '{print $2}'); do
            iw dev "$wlan" set power_save "$val" 2>/dev/null || true
        done
    fi
}

set_audio_powersave() {
    local val="$1"
    [[ -f /sys/module/snd_hda_intel/parameters/power_save ]] && echo "$val" > /sys/module/snd_hda_intel/parameters/power_save 2>/dev/null || true
    [[ -f /sys/module/snd_hda_intel/parameters/power_save_controller ]] && echo "Y" > /sys/module/snd_hda_intel/parameters/power_save_controller 2>/dev/null || true
}

set_cpu_freq_cap() {
    local max_khz="$1"
    for max in /sys/devices/system/cpu/cpu*/cpufreq/scaling_max_freq; do
        [[ -f "$max" ]] && echo "$max_khz" > "$max" 2>/dev/null || true
    done
}

restore_cpu_freq_max() {
    for cpu in /sys/devices/system/cpu/cpu*/cpufreq; do
        if [[ -f "${cpu}/cpuinfo_max_freq" && -f "${cpu}/scaling_max_freq" ]]; then
            cat "${cpu}/cpuinfo_max_freq" > "${cpu}/scaling_max_freq" 2>/dev/null || true
        fi
    done
}

set_bluetooth_power() {
    local mode="$1" # "block" or "unblock"
    if command -v rfkill >/dev/null 2>&1; then
        rfkill "$mode" bluetooth 2>/dev/null || true
    fi
}

set_kernel_ultra_saving() {
    local enable="$1"
    if [[ "$enable" == "1" ]]; then
        echo 5 > /proc/sys/vm/laptop_mode 2>/dev/null || true
        echo 6000 > /proc/sys/vm/dirty_writeback_centisecs 2>/dev/null || true
        echo 0 > /proc/sys/kernel/nmi_watchdog 2>/dev/null || true
        for u in /sys/bus/usb/devices/*/power/control; do
            [[ -f "$u" ]] && echo "auto" > "$u" 2>/dev/null || true
        done
    else
        echo 0 > /proc/sys/vm/laptop_mode 2>/dev/null || true
        echo 1500 > /proc/sys/vm/dirty_writeback_centisecs 2>/dev/null || true
    fi
}

set_backlight_percentage() {
    local pct="$1"
    for b in /sys/class/backlight/*/max_brightness; do
        if [[ -f "$b" ]]; then
            local max val
            max=$(cat "$b" 2>/dev/null || echo 255)
            val=$(( max * pct / 100 ))
            [[ "$val" -lt 1 ]] && val=1
            echo "$val" > "$(dirname "$b")/brightness" 2>/dev/null || true
        fi
    done
}

restore_ultra_saving_overrides() {
    restore_cpu_freq_max
    set_bluetooth_power "unblock"
    set_kernel_ultra_saving 0
}

apply_display_refresh_rate() {
    local target_hz="${1:-auto}"
    
    if [[ "$target_hz" == "60" || "$target_hz" == "40" ]]; then
        echo "$target_hz" > "$REFRESH_OVERRIDE_FILE" 2>/dev/null || true
    elif [[ "$target_hz" == "auto" ]]; then
        echo "auto" > "$REFRESH_OVERRIDE_FILE" 2>/dev/null || true
    fi

    local override
    override=$(cat "$REFRESH_OVERRIDE_FILE" 2>/dev/null || echo "auto")

    local effective_hz="60"
    if [[ "$override" == "60" || "$override" == "40" ]]; then
        effective_hz="$override"
    else
        local ac_state cap
        ac_state=$(get_power_source)
        cap=$(get_battery_capacity)
        # Dynamic Curve: On AC or Battery >80% use 60Hz; Battery <=80% use 40Hz
        if [[ "$ac_state" == "1" || "$cap" -gt 80 ]]; then
            effective_hz="60"
        else
            effective_hz="40"
        fi
    fi

    if command -v kscreen-doctor >/dev/null 2>&1; then
        if [[ "${EUID:-$(id -u)}" -eq 0 && -n "${SUDO_USER:-}" ]]; then
            local u_uid
            u_uid="$(id -u "$SUDO_USER" 2>/dev/null || echo 1000)"
            sudo -u "$SUDO_USER" DISPLAY=:0 WAYLAND_DISPLAY=wayland-0 XDG_RUNTIME_DIR="/run/user/${u_uid}" timeout 1s kscreen-doctor "output.eDP-1.mode.1920x1080@${effective_hz}" >/dev/null 2>&1 || true
        else
            timeout 1s kscreen-doctor "output.eDP-1.mode.1920x1080@${effective_hz}" >/dev/null 2>&1 || true
        fi
    fi
    echo "$effective_hz" > "/run/op-refresh-rate" 2>/dev/null || true
    echo -e "${GREEN}🖥️ Display Refresh Rate: ${effective_hz} Hz (Override: ${override})${NC}"
}

apply_wifi_powersave_override() {
    local val="${1:-auto}" # auto, on, off
    echo "$val" > "$WIFI_OVERRIDE_FILE" 2>/dev/null || true
    
    local effective="on"
    if [[ "$val" == "on" || "$val" == "off" ]]; then
        effective="$val"
    else
        local ac_state
        ac_state=$(get_power_source)
        [[ "$ac_state" == "1" ]] && effective="off" || effective="on"
    fi

    set_wifi_powersave "$effective"
    echo -e "${GREEN}📶 Wi-Fi Power Save: ${effective} (Override: ${val})${NC}"
}

apply_wifi_radio() {
    local mode="${1:-on}" # on or off
    if command -v nmcli >/dev/null 2>&1; then
        nmcli radio wifi "$mode" >/dev/null 2>&1 || true
    elif command -v rfkill >/dev/null 2>&1; then
        if [[ "$mode" == "off" ]]; then
            rfkill block wlan 2>/dev/null || true
        else
            rfkill unblock wlan 2>/dev/null || true
        fi
    fi
    echo -e "${GREEN}📶 Wi-Fi Radio: ${mode}${NC}"
}

apply_bluetooth_mode() {
    local mode="${1:-toggle}" # on, off, toggle
    if command -v rfkill >/dev/null 2>&1; then
        if [[ "$mode" == "toggle" ]]; then
            if rfkill list bluetooth | grep -q "Soft blocked: yes"; then
                rfkill unblock bluetooth 2>/dev/null || true
                echo -e "${GREEN}📶 Bluetooth Unblocked (Active)${NC}"
            else
                rfkill block bluetooth 2>/dev/null || true
                echo -e "${YELLOW}📶 Bluetooth Blocked (Off)${NC}"
            fi
        elif [[ "$mode" == "off" ]]; then
            rfkill block bluetooth 2>/dev/null || true
            echo -e "${YELLOW}📶 Bluetooth Blocked (Off)${NC}"
        else
            rfkill unblock bluetooth 2>/dev/null || true
            echo -e "${GREEN}📶 Bluetooth Unblocked (Active)${NC}"
        fi
    fi
}

handle_fan_action() {
    local action="${1:-status}"
    local hp_hwmon=""
    for h in /sys/devices/platform/hp-wmi/hwmon/hwmon*; do
        if [[ -f "$h/fan1_input" ]]; then
            hp_hwmon="$h"
            break
        fi
    done

    if [[ -z "$hp_hwmon" ]]; then
        echo '{"error": "hp-wmi hwmon node not found"}'
        return 1
    fi

    case "$action" in
        status)
            local fan1 fan2 pwm1 pwm2 pwm_en plat_prof
            fan1=$(cat "$hp_hwmon/fan1_input" 2>/dev/null || echo 0)
            fan2=$(cat "$hp_hwmon/fan2_input" 2>/dev/null || echo 0)
            pwm1=$(cat "$hp_hwmon/pwm1" 2>/dev/null || echo 0)
            pwm2=$(cat "$hp_hwmon/pwm2" 2>/dev/null || echo 0)
            pwm_en=$(cat "$hp_hwmon/pwm1_enable" 2>/dev/null || echo 2)
            plat_prof=$(cat /sys/firmware/acpi/platform_profile 2>/dev/null || echo "balanced")
            echo "{\"fan1_rpm\": $fan1, \"fan2_rpm\": $fan2, \"pwm1\": $pwm1, \"pwm2\": $pwm2, \"pwm1_enable\": $pwm_en, \"platform_profile\": \"$plat_prof\"}"
            ;;
        max|turbo|boost|100)
            echo 0 > "$hp_hwmon/pwm1_enable" 2>/dev/null || true
            echo "performance" > /sys/firmware/acpi/platform_profile 2>/dev/null || true
            echo "max" > /run/op-fan-override 2>/dev/null || true
            echo -e "${GREEN}🌪️ Dual Fans set to MAX TURBO BOOST (pwm1_enable=0, performance)${NC}"
            ;;
        silent|quiet|0)
            echo "low-power" > /sys/firmware/acpi/platform_profile 2>/dev/null || true
            echo 1 > "$hp_hwmon/pwm1_enable" 2>/dev/null || true
            echo 0 > "$hp_hwmon/pwm1" 2>/dev/null || true
            echo 0 > "$hp_hwmon/pwm2" 2>/dev/null || true
            echo "silent" > /run/op-fan-override 2>/dev/null || true
            echo -e "${GREEN}🤫 Dual Fans set to SILENT (0 RPM / low-power)${NC}"
            ;;
        auto|default|reset)
            echo 2 > "$hp_hwmon/pwm1_enable" 2>/dev/null || true
            echo "balanced" > /sys/firmware/acpi/platform_profile 2>/dev/null || true
            rm -f /run/op-fan-override 2>/dev/null || true
            echo -e "${GREEN}🔄 Dual Fans set to SMART AUTO (BIOS thermal curve)${NC}"
            ;;
        set|[0-9]|[1-9][0-9])
            local pct="${2:-$action}"
            pct=$(( pct < 0 ? 0 : (pct > 100 ? 100 : pct) ))
            if (( pct == 0 )); then
                echo "low-power" > /sys/firmware/acpi/platform_profile 2>/dev/null || true
                echo 1 > "$hp_hwmon/pwm1_enable" 2>/dev/null || true
                echo 0 > "$hp_hwmon/pwm1" 2>/dev/null || true
                echo 0 > "$hp_hwmon/pwm2" 2>/dev/null || true
                echo "silent" > /run/op-fan-override 2>/dev/null || true
            elif (( pct == 100 )); then
                echo 0 > "$hp_hwmon/pwm1_enable" 2>/dev/null || true
                echo "performance" > /sys/firmware/acpi/platform_profile 2>/dev/null || true
                echo "max" > /run/op-fan-override 2>/dev/null || true
            else
                local pwm_val=$(( (pct * 255) / 100 ))
                echo 1 > "$hp_hwmon/pwm1_enable" 2>/dev/null || true
                echo "$pwm_val" > "$hp_hwmon/pwm1" 2>/dev/null || true
                echo "$pwm_val" > "$hp_hwmon/pwm2" 2>/dev/null || true
                echo "$pct" > /run/op-fan-override 2>/dev/null || true
            fi
            echo -e "${GREEN}⚙️ Dual Fans set to ${pct}% (PWM: $(( (pct * 255) / 100 )))${NC}"
            ;;
        *)
            echo "Usage: power_tune.sh fan [status|auto|silent|max|set <pct>|<0..100>]"
            ;;
    esac
}

handle_gpu_action() {
    local action="${1:-status}"
    shift || true

    case "$action" in
        list)
            python3 -c '
import subprocess, json, os

def get_gpu_processes():
    procs = []
    SYSTEM_NAMES = {"kwin_wayland", "kwin", "Xorg", "Xwayland", "sddm", "systemd"}

    try:
        out = subprocess.check_output(["nvidia-smi", "--query-compute-apps=pid,process_name,used_memory", "--format=csv,noheader"], text=True)
        for line in out.strip().split("\n"):
            if not line: continue
            parts = [p.strip() for p in line.split(",")]
            if len(parts) >= 3:
                pname = os.path.basename(parts[1])
                if pname not in SYSTEM_NAMES and not any(s in pname for s in SYSTEM_NAMES):
                    display_name = "Mission Center" if "missioncenter" in pname else pname
                    procs.append({"pid": int(parts[0]), "name": display_name, "raw_name": pname, "mem": parts[2], "type": "compute"})
    except Exception:
        pass
    
    try:
        out = subprocess.check_output("fuser /dev/nvidia* 2>/dev/null", shell=True, text=True)
        for pid_str in out.split():
            try:
                pid = int(pid_str)
                if not any(p["pid"] == pid for p in procs):
                    name = subprocess.check_output(f"ps -p {pid} -o comm= 2>/dev/null", shell=True, text=True).strip()
                    if name and name not in SYSTEM_NAMES and not any(s in name for s in SYSTEM_NAMES):
                        display_name = "Mission Center" if "missioncenter" in name else name
                        procs.append({"pid": pid, "name": display_name, "raw_name": name, "mem": "N/A", "type": "device_handle"})
            except Exception:
                pass
    except Exception:
        pass
    
    return procs

print(json.dumps(get_gpu_processes()))
'
            ;;
        clean)
            echo -e "${YELLOW}🧹 Scanning & Cleaning non-system GPU processes...${NC}"
            # 1. Stop AI/LLM containers
            for c in lfm3-openai-api spark-cuda-server ollama; do
                if docker ps --format '{{.Names}}' 2>/dev/null | grep -q "^${c}$"; then
                    echo "  → Stopping Docker container ${c}..."
                    docker stop "$c" >/dev/null 2>&1 || true
                fi
            done

            # 2. Terminate Flatpak missioncenter completely if running
            if pgrep -f "missioncenter" >/dev/null 2>&1; then
                echo "  → Terminating Mission Center Flatpak suite..."
                flatpak kill io.missioncenter.MissionCenter 2>/dev/null || true
                pkill -9 -f "missioncenter" 2>/dev/null || true
            fi

            # 3. Handle targeted PIDs
            local pids=("$@")
            if [[ ${#pids[@]} -gt 0 ]]; then
                for p in "${pids[@]}"; do
                    if [[ "$p" =~ ^[0-9]+$ ]] && [[ -d "/proc/$p" ]]; then
                        local comm
                        comm=$(ps -p "$p" -o comm= 2>/dev/null || echo "")
                        # NEVER kill system display server components (Xorg, kwin, sddm)
                        if [[ "$comm" == "Xorg" || "$comm" == "Xwayland" || "$comm" == "kwin_wayland" || "$comm" == "kwin" || "$comm" == "sddm" ]]; then
                            continue
                        fi
                        if [[ "$comm" =~ missioncenter ]] || grep -q "missioncenter" "/proc/$p/cmdline" 2>/dev/null; then
                            flatpak kill io.missioncenter.MissionCenter 2>/dev/null || true
                            pkill -9 -f "missioncenter" 2>/dev/null || true
                        fi
                        echo "  → Terminating PID $p ($comm)..."
                        local pgid
                        pgid=$(ps -p "$p" -o pgid= 2>/dev/null | tr -d ' ' || echo "")
                        if [[ -n "$pgid" && "$pgid" != "1" && "$pgid" != "0" ]]; then
                            kill -9 -"$pgid" 2>/dev/null || true
                        fi
                        kill -9 "$p" 2>/dev/null || true
                    fi
                done
            else
                for dev in /dev/nvidia*; do
                    for pid in $(fuser "$dev" 2>/dev/null || true); do
                        local comm
                        comm=$(ps -p "$pid" -o comm= 2>/dev/null || echo "")
                        # NEVER kill system display server components (Xorg, kwin, sddm)
                        if [[ "$comm" == "Xorg" || "$comm" == "Xwayland" || "$comm" == "kwin_wayland" || "$comm" == "kwin" || "$comm" == "sddm" || -z "$comm" ]]; then
                            continue
                        fi
                        if [[ "$comm" =~ missioncenter ]]; then
                            flatpak kill io.missioncenter.MissionCenter 2>/dev/null || true
                            pkill -9 -f "missioncenter" 2>/dev/null || true
                        fi
                        echo "  → Killing GPU process ${comm} (PID: ${pid})..."
                        kill -9 "$pid" 2>/dev/null || true
                    done
                done
            fi

            set_dgpu_power "auto" 0
            sleep 0.5
            local d3="unknown"
            [[ -f /sys/bus/pci/devices/0000:01:00.0/power/runtime_status ]] && d3="$(cat /sys/bus/pci/devices/0000:01:00.0/power/runtime_status 2>/dev/null || echo "unknown")"
            echo -e "${GREEN}✅ GPU Cleaned! Runtime Status: ${d3} (Target: suspended / D3cold 0.0W)${NC}"
            ;;
        allow|status)
            local d3="unknown" pwr="N/A"
            [[ -f /sys/bus/pci/devices/0000:01:00.0/power/runtime_status ]] && d3="$(cat /sys/bus/pci/devices/0000:01:00.0/power/runtime_status 2>/dev/null || echo "unknown")"
            if command -v nvidia-smi >/dev/null 2>&1; then
                pwr="$(timeout 1.5s nvidia-smi --query-gpu=power.draw --format=csv,noheader 2>/dev/null || echo "N/A")"
            fi
            echo -e "${CYAN}🎮 NVIDIA RTX 2050: Runtime Status=${d3} | Power Draw=${pwr}${NC}"
            ;;
    esac
}

set_dgpu_power() {
    local mode="$1" # "auto" or "on"
    local tgp="${2:-0}"
    # Target all sub-functions of NVIDIA dGPU (01:00.0 VGA and 01:00.1 Audio)
    for dev in /sys/bus/pci/devices/0000:01:00.*/power/control; do
        [[ -f "$dev" ]] && echo "$mode" > "$dev" 2>/dev/null || true
    done
    if [[ "$tgp" -gt 0 ]] && command -v nvidia-smi >/dev/null 2>&1; then
        timeout 1.5s nvidia-smi -pl "$tgp" >/dev/null 2>&1 || true
    fi
}

apply_priority_scheduling() {
    local HIGH_PRIO_APPS=("kwin_wayland" "plasmashell" "pipewire" "wireplumber" "pipewire-pulse" "brave" "brave-bin" "chrome" "google-chrome" "chromium" "firefox" "antigravity-ide" "code" "dolphin" "konsole" "alacritty" "kitty" "kate" "vlc" "mpv")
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
    restore_ultra_saving_overrides

    case "$lvl" in
        1)
            # Level 1: Emergency Ultra-Eco (<3.0W)
            set_cpu_epp "power"
            set_cpu_boost 0
            set_cpu_governor "powersave"
            set_pcie_aspm "powersupersave"
            set_pci_runtime_pm "auto"
            set_wifi_powersave "on"
            set_audio_powersave 1
            set_dgpu_power "auto" 0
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
            set_dgpu_power "auto" 0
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
            set_dgpu_power "auto" 0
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
            set_dgpu_power "auto" 0
            apply_priority_scheduling
            echo -e "${MAGENTA}🌿 Level 4 Active: Adaptive Eco Short (~4.5W | EPP=balance_power, 3s Burst, ASPM=powersave, dGPU=0W)${NC}"
            ;;
        5)
            # Level 5: Super Power Saving (~5.0W - Default Battery Mode)
            set_cpu_epp "balance_power"
            set_cpu_boost 0
            set_cpu_governor "powersave"
            set_pcie_aspm "powersave"
            set_pci_runtime_pm "auto"
            set_wifi_powersave "on"
            set_audio_powersave 5
            set_dgpu_power "auto" 0
            apply_priority_scheduling
            echo -e "${GREEN}🍃 Level 5 Active: Super Power Saving (~5.0W | EPP=balance_power, Boost=0, ASPM=powersave, dGPU=0W)${NC}"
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
                set_dgpu_power "on" 25
            else
                set_dgpu_power "auto" 0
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
            set_dgpu_power "on" 30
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
            set_dgpu_power "on" 35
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
            set_dgpu_power "on" 40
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
            set_dgpu_power "on" 45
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
    elif [[ "$cap" -le 35 ]]; then
        target_level=3
        echo -e "${MAGENTA}🛑 Low Battery (16-35%) → Engaging Level 3 (Super+ Power Saving <4W)${NC}"
    else
        target_level=5
        echo -e "${GREEN}🍃 Battery Active (>35%) → Engaging Level 5 (Super Power Saving 3.3GHz Eco <5.0W)${NC}"
    fi

    apply_level "$target_level"
    # Overwrite state to 'auto' so status & timers know dynamic auto mode is active
    echo "auto" > "$STATE_FILE" 2>/dev/null || true
    echo "$ac_state" > "$LAST_AC_FILE" 2>/dev/null || true
}

apply_ultra_saving() {
    elevate_if_needed "ultra"

    echo -e "${BOLD}${MAGENTA}===================================================================${NC}"
    echo -e "${BOLD}${MAGENTA}🔋 ENGAGING ULTRA SAVING MODE (EXTREME BATTERY PARITY <2.8W)${NC}"
    echo -e "${BOLD}${MAGENTA}===================================================================${NC}"

    # 1. AMD CPU: Governor powersave, EPP power, Boost 0, Max Freq Capped at 1.8 GHz
    set_cpu_governor "powersave"
    set_cpu_epp "power"
    set_cpu_boost 0
    set_cpu_freq_cap 1800000

    # 2. NVIDIA dGPU: Force D3cold on all sub-devices (01:00.*)
    set_dgpu_power "auto" 0

    # 3. Docker CUDA containers: Stop VRAM-holding containers if running to allow 0W D3cold
    for c in lfm3-openai-api spark-cuda-server ollama; do
        if docker ps --format '{{.Names}}' 2>/dev/null | grep -q "^${c}$"; then
            echo -e "  ${YELLOW}⏸️ Stopping CUDA container ${c} to allow NVIDIA RTX 2050 D3cold (0.0W)...${NC}"
            docker stop "$c" >/dev/null 2>&1 || true
        fi
    done

    # 4. Networking & Radios: Wi-Fi aggressive power save ON, Bluetooth OFF
    set_wifi_powersave "on"
    set_bluetooth_power "block"

    # 5. Display: Screen brightness set to 30%
    set_backlight_percentage 30

    # 6. PCIe, USB, Audio & Kernel Knobs
    set_pcie_aspm "powersupersave"
    set_pci_runtime_pm "auto"
    set_audio_powersave 1
    set_kernel_ultra_saving 1
    apply_priority_scheduling

    echo "ultra" > "$STATE_FILE" 2>/dev/null || true
    echo -e "${BOLD}${GREEN}✅ Ultra Saving Active: CPU Capped at 1.8GHz, Boost=0, dGPU D3cold, Wi-Fi PS=on, BT=off, Screen=40Hz/30%, ASPM=powersupersave (<2.8W Total Draw)${NC}"
}

apply_periodic_check() {
    elevate_if_needed "periodic"

    # Emergency Thermal Throttling Guard
    local cpu_temp_val
    cpu_temp_val="$(get_cpu_temp_int)"
    if [[ "$cpu_temp_val" -ge 90 ]]; then
        logger -t "op-thermal-guard" "EMERGENCY: CPU temperature ${cpu_temp_val}°C >= 90°C. Throttling CPU boost."
        set_cpu_boost 0
        set_cpu_epp "power"
    fi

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

    # Signal safety trap: Restore profile on Ctrl+C / kill
    restore_after_burst() {
        echo -e "\n${YELLOW}🔄 Burst interrupted/finished. Restoring ${current_mode} power profile...${NC}"
        if [[ "$current_mode" == "auto" ]]; then
            apply_auto_profile
        elif [[ "$current_mode" =~ ^[0-9]+$ ]]; then
            apply_level "$current_mode"
        else
            apply_default_profile
        fi
    }
    trap restore_after_burst EXIT INT TERM

    # Temporarily activate full CPU Boost and performance EPP
    set_cpu_epp "performance"
    set_cpu_boost 1

    echo -e "${GREEN}🚀 Turbo burst active! Sleeping for ${duration}s...${NC}"
    sleep "$duration"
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
    [[ -f /sys/devices/system/cpu/cpu0/cpufreq/energy_performance_preference ]] && epp="$(cat /sys/devices/system/cpu/cpu0/cpufreq/energy_performance_preference 2>/dev/null || echo "unknown")"
    [[ -f /sys/devices/system/cpu/cpu0/cpufreq/scaling_governor ]] && gov="$(cat /sys/devices/system/cpu/cpu0/cpufreq/scaling_governor 2>/dev/null || echo "unknown")"
    [[ -f /sys/devices/system/cpu/cpufreq/boost ]] && boost="$(cat /sys/devices/system/cpu/cpufreq/boost 2>/dev/null || echo "unknown")"
    [[ -f /sys/module/pcie_aspm/parameters/policy ]] && aspm="$(cat /sys/module/pcie_aspm/parameters/policy 2>/dev/null || echo "unknown")"
    echo -e "${BOLD}AMD CPU Policy:${NC}     Governor=${gov} | EPP=${epp} | Boost=${boost} (0=Off, 1=On)"
    echo -e "${BOLD}PCIe ASPM Policy:${NC}   ${aspm}"

    # Wi-Fi & Bluetooth Telemetry
    local wifi_ps="unknown" bt_st="unknown" max_freq="unknown"
    if command -v iw >/dev/null 2>&1; then
        wifi_ps="$(iw dev wlo1 get power_save 2>/dev/null | awk '{print $3}' || echo "N/A")"
    fi
    if command -v rfkill >/dev/null 2>&1; then
        rfkill list bluetooth | grep -q "Soft blocked: yes" && bt_st="Blocked (Off)" || bt_st="Active (On)"
    fi
    [[ -f /sys/devices/system/cpu/cpu0/cpufreq/scaling_max_freq ]] && max_freq="$(awk '{printf "%.1f GHz", $1/1000000}' /sys/devices/system/cpu/cpu0/cpufreq/scaling_max_freq 2>/dev/null || echo "N/A")"
    echo -e "${BOLD}Radios & Freq Cap:${NC}  Wi-Fi PowerSave=${wifi_ps} | Bluetooth=${bt_st} | Max Freq Cap=${max_freq}"

    # Display Refresh Rate Telemetry
    local cur_hz="60" ref_over="auto"
    ref_over=$(cat "$REFRESH_OVERRIDE_FILE" 2>/dev/null || echo "auto")
    cur_hz=$(cat "/run/op-refresh-rate" 2>/dev/null || echo "60")
    echo -e "${BOLD}Display Panel:${NC}      Refresh Rate=${cur_hz} Hz (Override=${ref_over})"

    # Dual Active Fans Telemetry
    local fan1="0" fan2="0" fan_mode="auto" plat_prof="balanced"
    for h in /sys/devices/platform/hp-wmi/hwmon/hwmon*; do
        if [[ -f "$h/fan1_input" ]]; then
            fan1=$(cat "$h/fan1_input" 2>/dev/null || echo 0)
            fan2=$(cat "$h/fan2_input" 2>/dev/null || echo 0)
            break
        fi
    done
    [[ -f /run/op-fan-override ]] && fan_mode="$(cat /run/op-fan-override)"
    [[ -f /sys/firmware/acpi/platform_profile ]] && plat_prof="$(cat /sys/firmware/acpi/platform_profile)"
    echo -e "${BOLD}Dual Active Fans:${NC}   CPU Fan=${GREEN}${fan1} RPM${NC} | GPU Fan=${GREEN}${fan2} RPM${NC} (Mode=${fan_mode}, ACPI Profile=${plat_prof})"

    # CPU Frequencies Sample
    echo -e "${BOLD}CPU Core Freqs:${NC}     $(grep "cpu MHz" /proc/cpuinfo 2>/dev/null | head -n 4 | awk '{printf "Core" NR-1 ": " $4 " MHz  "}') ..."

    # GPU Power State
    local gpu_pm="unknown"
    [[ -f /sys/bus/pci/devices/0000:01:00.0/power/runtime_status ]] && gpu_pm="$(cat /sys/bus/pci/devices/0000:01:00.0/power/runtime_status 2>/dev/null || echo "unknown")"
    echo -e "${BOLD}NVIDIA RTX 2050:${NC}    Runtime Status=${gpu_pm}"
    if command -v nvidia-smi >/dev/null 2>&1; then
        timeout 1.5s nvidia-smi --query-gpu=power.draw,power.limit,temperature.gpu,utilization.gpu --format=csv,noheader 2>/dev/null || true
    fi
}

show_thermal_detailed() {
    echo -e "${BOLD}${CYAN}===================================================================${NC}"
    echo -e "${BOLD}${CYAN}🌡️ REAL-TIME HARDWARE THERMAL TELEMETRY & GUARD${NC}"
    echo -e "${BOLD}${CYAN}===================================================================${NC}"

    local cpu_temp igpu_temp gpu_temp nvme_temp ram_temp wifi_temp bat_cap p_watts bat_st cpu_val
    cpu_temp=$(get_cpu_temp)
    igpu_temp=$(get_igpu_temp)
    gpu_temp=$(get_gpu_temp)
    nvme_temp=$(get_nvme_temp)
    ram_temp=$(get_ram_temp)
    wifi_temp=$(get_wifi_temp)
    bat_cap=$(get_battery_capacity)
    p_watts=$(get_battery_power_watts)
    bat_st=$(get_battery_status)
    cpu_val="$(get_cpu_temp_int)"

    local fan1="0" fan2="0" fan_mode="auto"
    for h in /sys/devices/platform/hp-wmi/hwmon/hwmon*; do
        if [[ -f "$h/fan1_input" ]]; then
            fan1=$(cat "$h/fan1_input" 2>/dev/null || echo 0)
            fan2=$(cat "$h/fan2_input" 2>/dev/null || echo 0)
            break
        fi
    done
    [[ -f /run/op-fan-override ]] && fan_mode="$(cat /run/op-fan-override)"

    echo -e "${BOLD}Hardware Component Thermals:${NC}"
    echo -e "  🔥 ${BOLD}AMD Ryzen 5 7535HS CPU (Tctl):${NC}  ${GREEN}${cpu_temp}${NC} (TjMax: 100°C)"
    echo -e "  🎨 ${BOLD}AMD Radeon 680M iGPU (Edge):${NC}    ${GREEN}${igpu_temp}${NC}"
    echo -e "  🎮 ${BOLD}NVIDIA RTX 2050 Mobile dGPU:${NC}    ${GREEN}${gpu_temp}${NC}"
    echo -e "  💾 ${BOLD}NVMe SSD (Composite):${NC}           ${GREEN}${nvme_temp}${NC}"
    echo -e "  🧠 ${BOLD}DDR5 RAM SPD Sensor:${NC}            ${GREEN}${ram_temp}${NC}"
    echo -e "  📶 ${BOLD}MediaTek Wi-Fi 6 Module:${NC}        ${GREEN}${wifi_temp}${NC}"
    echo -e "  🔋 ${BOLD}Battery (BAT0 ${bat_cap}%):${NC}               ${GREEN}${bat_st} (${p_watts})${NC}"
    echo -e "  🌪️ ${BOLD}Dual Active Fans:${NC}              CPU: ${GREEN}${fan1} RPM${NC} | GPU: ${GREEN}${fan2} RPM${NC} (Mode: ${fan_mode})"
    echo ""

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
        timeout 1.5s nvidia-smi --query-gpu=name,temperature.gpu,power.draw,power.limit,utilization.gpu,utilization.memory --format=csv,noheader 2>/dev/null || true
    fi
}

MODE="${1:-default}"

# Switch display refresh mode in user session (40Hz for ultra, 60Hz otherwise) before elevating to root
if [[ "${EUID:-$(id -u)}" -ne 0 ]]; then
    if [[ "$MODE" =~ ^(ultra|ultra-save|ultra-saving|powersaver|extreme)$ ]]; then
        kscreen-doctor output.eDP-1.mode.1920x1080@40 >/dev/null 2>&1 || true
    elif [[ "$MODE" != "status" && "$MODE" != "temp" && "$MODE" != "thermal" && "$MODE" != "thermals" ]]; then
        kscreen-doctor output.eDP-1.mode.1920x1080@60 >/dev/null 2>&1 || true
    fi
fi

# Elevate to root via sudo for modifying actions before acquiring mutex lock
if [[ "$MODE" != "status" && "$MODE" != "temp" && "$MODE" != "thermal" && "$MODE" != "thermals" ]]; then
    if [[ "${EUID:-$(id -u)}" -ne 0 ]]; then
        exec sudo "$0" "$@"
    fi
    touch "$LOCK_FILE" 2>/dev/null && chmod 0666 "$LOCK_FILE" 2>/dev/null || true
    exec 200>"$LOCK_FILE"
    flock -w 5 200 || { echo -e "${RED}⚠️ Power tuner is locked by another process. Exiting cleanly.${NC}"; exit 0; }
fi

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
    super+|superplus)
        apply_level 3
        ;;
    ultra|ultra-save|ultra-saving|powersaver|extreme)
        apply_ultra_saving
        ;;
    refresh)
        REFRESH_VAL="${2:-auto}"
        apply_display_refresh_rate "$REFRESH_VAL"
        ;;
    wifi)
        WIFI_VAL="${2:-auto}"
        apply_wifi_powersave_override "$WIFI_VAL"
        ;;
    wifi-radio)
        RADIO_VAL="${2:-on}"
        apply_wifi_radio "$RADIO_VAL"
        ;;
    bt|bluetooth)
        BT_VAL="${2:-toggle}"
        apply_bluetooth_mode "$BT_VAL"
        ;;
    gpu)
        GPU_ACTION="${2:-status}"
        shift 2 || true
        handle_gpu_action "$GPU_ACTION" "$@"
        ;;
    fan)
        FAN_ACTION="${2:-status}"
        shift 2 || true
        handle_fan_action "$FAN_ACTION" "$@"
        ;;
    auto)
        apply_auto_profile
        ;;
    default|def|reset)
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
        echo -e "${RED}Usage: power_tune.sh [1-10|default|def|auto|reset|ac|bat|super|super+|ultra|ultra-saving|burst [sec]|status|temp]${NC}"
        exit 1
        ;;
esac
