#!/usr/bin/env python3
"""
==============================================================================
👑 OP POWER TUI — Interactive Terminal Power & Workstation Dashboard
==============================================================================
Tuned for Arch Linux / KDE Plasma on AMD Ryzen 5 7535HS + NVIDIA RTX 2050.
Features:
  - Live ASCII gauges & telemetry stream (CPU/GPU/Battery/ASPM)
  - Single-key instant power dial switching (1-9, 0=Level 10)
  - Quick keys: [U] Ultra-Save, [A] Auto, [R] Refresh Rate, [W] Wi-Fi, [B] Bluetooth
  - Interactive [G] GPU Cleaner: scans processes and confirms kill
  - Signal-safe, non-blocking curses loop (1.5s refresh)
==============================================================================
"""

import curses
import os
import sys
import time
import json
import subprocess
from pathlib import Path

SCRIPT_DIR = Path(__file__).resolve().parent
POWER_TUNE = SCRIPT_DIR / "power_tune.sh"

def run_cmd(cmd_list):
    try:
        res = subprocess.run(cmd_list, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, timeout=3)
        return res.stdout.strip()
    except Exception:
        return ""

def run_sudo_tune(*args):
    cmd = ["sudo", "-n", str(POWER_TUNE)] + list(args)
    return run_cmd(cmd)

def get_telemetry():
    # 1. AC & Battery
    ac_online = False
    for ps in Path("/sys/class/power_supply").glob("A*"):
        f = ps / "online"
        if f.exists():
            ac_online = (f.read_text().strip() == "1")
            break

    bat_cap = 100
    p_watts = "0.0W"
    for bat in Path("/sys/class/power_supply").glob("BAT*"):
        cf = bat / "capacity"
        if cf.exists():
            bat_cap = int(cf.read_text().strip())
        pf = bat / "power_now"
        if pf.exists():
            v = int(pf.read_text().strip())
            if v > 0:
                p_watts = f"{v / 1000000:.1f}W"
        break

    # 2. CPU
    cpu_temp = "N/A"
    for h in Path("/sys/class/hwmon").glob("hwmon*/temp1_input"):
        nf = h.parent / "name"
        if nf.exists() and nf.read_text().strip() in ["k10temp", "coretemp"]:
            v = int(h.read_text().strip())
            cpu_temp = f"{v // 1000}°C"
            break

    freq_ghz = "N/A"
    ff = Path("/sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq")
    if ff.exists():
        freq_ghz = f"{int(ff.read_text().strip()) / 1000000:.2f} GHz"

    gov = "unknown"
    gf = Path("/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor")
    if gf.exists():
        gov = gf.read_text().strip()

    epp = "unknown"
    ef = Path("/sys/devices/system/cpu/cpu0/cpufreq/energy_performance_preference")
    if ef.exists():
        epp = ef.read_text().strip()

    boost = "0"
    bf = Path("/sys/devices/system/cpu/cpufreq/boost")
    if bf.exists():
        boost = bf.read_text().strip()

    # 3. GPU
    gpu_d3 = "unknown"
    gf = Path("/sys/bus/pci/devices/0000:01:00.0/power/runtime_status")
    if gf.exists():
        gpu_d3 = gf.read_text().strip()

    gpu_pwr = "0.0W" if gpu_d3 == "suspended" else "~4.1W"

    # 4. Refresh & Mode
    state_f = Path("/run/op-power-mode")
    active_mode = state_f.read_text().strip() if state_f.exists() else "auto"

    ref_over_f = Path("/run/op-refresh-override")
    ref_over = ref_over_f.read_text().strip() if ref_over_f.exists() else "auto"

    ref_rate_f = Path("/run/op-refresh-rate")
    cur_hz = ref_rate_f.read_text().strip() if ref_rate_f.exists() else "60"

    # 5. Radios
    wf_ps_f = Path("/run/op-wifi-override")
    wf_ps = wf_ps_f.read_text().strip() if wf_ps_f.exists() else "auto"

    bt_out = run_cmd(["rfkill", "list", "bluetooth"])
    bt_blocked = ("Soft blocked: yes" in bt_out)

    # 6. Dual Active Fans
    fan1_rpm = 0
    fan2_rpm = 0
    pwm_en = 2
    for p in Path("/sys/devices/platform/hp-wmi/hwmon").glob("hwmon*"):
        f1 = p / "fan1_input"
        if f1.exists():
            try:
                fan1_rpm = int(f1.read_text().strip())
                fan2_rpm = int((p / "fan2_input").read_text().strip())
                pwm_en = int((p / "pwm1_enable").read_text().strip())
            except Exception:
                pass
            break

    fan_over_f = Path("/run/op-fan-override")
    fan_over = fan_over_f.read_text().strip() if fan_over_f.exists() else ("max" if pwm_en == 0 else "auto")

    prof_f = Path("/sys/firmware/acpi/platform_profile")
    plat_prof = prof_f.read_text().strip() if prof_f.exists() else "balanced"

    return {
        "ac": ac_online, "bat_cap": bat_cap, "p_watts": p_watts,
        "cpu_temp": cpu_temp, "freq_ghz": freq_ghz, "gov": gov, "epp": epp, "boost": boost,
        "gpu_d3": gpu_d3, "gpu_pwr": gpu_pwr,
        "mode": active_mode, "ref_over": ref_over, "cur_hz": cur_hz,
        "wf_ps": wf_ps, "bt_blocked": bt_blocked,
        "fan1_rpm": fan1_rpm, "fan2_rpm": fan2_rpm, "fan_over": fan_over, "plat_prof": plat_prof
    }

def draw_tui(stdscr):
    curses.curs_set(0)
    stdscr.nodelay(True)
    curses.use_default_colors()

    # Color pairs
    curses.init_pair(1, curses.COLOR_CYAN, -1)
    curses.init_pair(2, curses.COLOR_GREEN, -1)
    curses.init_pair(3, curses.COLOR_YELLOW, -1)
    curses.init_pair(4, curses.COLOR_MAGENTA, -1)
    curses.init_pair(5, curses.COLOR_RED, -1)

    msg_banner = ""
    banner_timer = 0

    while True:
        h, w = stdscr.getmaxyx()
        stdscr.erase()

        tele = get_telemetry()

        # 1. Header
        header_text = "👑 OP WORKSTATION & POWER TUI DASHBOARD"
        stdscr.addstr(1, max(2, (w - len(header_text)) // 2), header_text, curses.color_pair(1) | curses.A_BOLD)
        stdscr.addstr(2, 2, "─" * (w - 4), curses.color_pair(1))

        # 2. Power & Battery Banner
        pwr_str = f"🔌 POWER SOURCE: {'AC ADAPTER (Unleashed 45W)' if tele['ac'] else f'BATTERY ({tele["bat_cap"]}%) · Discharge: {tele["p_watts"]}'}"
        pwr_color = curses.color_pair(2) if tele['ac'] else (curses.color_pair(3) if tele['bat_cap'] > 30 else curses.color_pair(5))
        stdscr.addstr(3, 4, pwr_str, pwr_color | curses.A_BOLD)

        mode_str = f"⚡ ACTIVE MODE: [{tele['mode'].upper()}]"
        stdscr.addstr(4, 4, mode_str, curses.color_pair(4) | curses.A_BOLD)

        # 3. CPU Telemetry Box
        stdscr.addstr(6, 4, "┌─ ⚡ AMD RYZEN 5 7535HS (6C/12T Zen 3+) " + "─" * max(0, w - 46) + "┐", curses.color_pair(1))
        stdscr.addstr(7, 6, f"Temp: {tele['cpu_temp']}  |  Clock: {tele['freq_ghz']}  |  Gov: {tele['gov']}  |  EPP: {tele['epp']}  |  Boost: {tele['boost']}", curses.A_BOLD)
        stdscr.addstr(8, 4, "└" + "─" * max(0, w - 10) + "┘", curses.color_pair(1))

        # 4. GPU Telemetry Box
        d3_badge = "🟢 SUSPENDED (0.0W D3cold)" if tele['gpu_d3'] == "suspended" else "🟠 ACTIVE (~4.1W P8)"
        d3_color = curses.color_pair(2) if tele['gpu_d3'] == "suspended" else curses.color_pair(3)
        stdscr.addstr(10, 4, "┌─ 🎮 NVIDIA GEFORCE RTX 2050 MOBILE " + "─" * max(0, w - 43) + "┐", curses.color_pair(1))
        stdscr.addstr(11, 6, f"Runtime State: ", curses.A_BOLD)
        stdscr.addstr(11, 21, d3_badge, d3_color | curses.A_BOLD)
        stdscr.addstr(11, 52, f"| Power Draw: {tele['gpu_pwr']}", curses.A_BOLD)
        stdscr.addstr(12, 4, "└" + "─" * max(0, w - 10) + "┘", curses.color_pair(1))

        # 5. Display & Radios Box
        stdscr.addstr(14, 4, "┌─ 🖥️ DISPLAY & WIRELESS RADIOS " + "─" * max(0, w - 37) + "┐", curses.color_pair(1))
        disp_info = f"Refresh Rate: {tele['cur_hz']} Hz (Override: {tele['ref_over']})  |  Wi-Fi PS: {tele['wf_ps']}  |  Bluetooth: {'OFF' if tele['bt_blocked'] else 'ON'}"
        stdscr.addstr(15, 6, disp_info, curses.A_BOLD)
        stdscr.addstr(16, 4, "└" + "─" * max(0, w - 10) + "┘", curses.color_pair(1))

        # 6. Dual Active Fans Box
        fan_mode_desc = "Auto (BIOS)" if tele['fan_over'] == "auto" else ("Max Turbo (100%)" if tele['fan_over'] == "max" else ("Silent (0 RPM)" if tele['fan_over'] == "silent" else f"Manual {tele['fan_over']}%"))
        fan_color = curses.color_pair(2) if tele['fan_over'] == "silent" else (curses.color_pair(5) if tele['fan_over'] == "max" else curses.color_pair(1))
        stdscr.addstr(18, 4, "┌─ 🌪️ DUAL ACTIVE FANS & COOLING " + "─" * max(0, w - 40) + "┐", curses.color_pair(1))
        stdscr.addstr(19, 6, f"CPU Fan: {tele['fan1_rpm']} RPM  |  GPU Fan: {tele['fan2_rpm']} RPM  |  Mode: ", curses.A_BOLD)
        stdscr.addstr(19, 53, f"[{fan_mode_desc}]", fan_color | curses.A_BOLD)
        stdscr.addstr(19, 74, f"|  ACPI Profile: {tele['plat_prof']}", curses.A_BOLD)
        stdscr.addstr(20, 4, "└" + "─" * max(0, w - 10) + "┘", curses.color_pair(1))

        # 7. Interactive Command Bar
        stdscr.addstr(22, 4, "┌─ ⌨️ QUICK INTERACTIVE CONTROLS " + "─" * max(0, w - 38) + "┐", curses.color_pair(3))
        stdscr.addstr(23, 6, "[1-9, 0] Set Power Dial 1-10    [U] Ultra-Saving (<2.5W)      [A] Auto Profile", curses.color_pair(2))
        stdscr.addstr(24, 6, "[F] Cycle Fan (Auto/Max/Silent) [R] Cycle Refresh (Auto/60/40)[W] Wi-Fi PS (Auto/ON/OFF)", curses.color_pair(2))
        stdscr.addstr(25, 6, "[B] Toggle Bluetooth            [G] Clean GPU & Sleep (0W)    [Q] Exit Dashboard", curses.color_pair(2))
        stdscr.addstr(26, 4, "└" + "─" * max(0, w - 10) + "┘", curses.color_pair(3))

        # Status / Feedback Message
        if msg_banner and time.time() < banner_timer:
            stdscr.addstr(28, 6, f"🔔 {msg_banner}", curses.color_pair(4) | curses.A_BOLD)

        stdscr.refresh()

        # Keyboard Input with 1.5s non-blocking tick
        try:
            ch = stdscr.getch()
        except Exception:
            ch = -1

        if ch in [ord('q'), ord('Q'), 27]: # 'q' or ESC
            break
        elif ch in [ord('1'), ord('2'), ord('3'), ord('4'), ord('5'), ord('6'), ord('7'), ord('8'), ord('9')]:
            lvl = chr(ch)
            run_sudo_tune(lvl)
            msg_banner = f"Applied Power Dial Level {lvl}"
            banner_timer = time.time() + 3
        elif ch == ord('0'):
            run_sudo_tune("10")
            msg_banner = "Engaged Level 10 (AC Maximum Unleashed 45W)"
            banner_timer = time.time() + 3
        elif ch in [ord('u'), ord('U')]:
            run_sudo_tune("ultra")
            msg_banner = "Engaged Ultra-Saving Mode (<2.5W, 1.8GHz, 40Hz, BT Off)"
            banner_timer = time.time() + 3
        elif ch in [ord('a'), ord('A')]:
            run_sudo_tune("auto")
            msg_banner = "Engaged Dynamic Intelligent Auto Profile"
            banner_timer = time.time() + 3
        elif ch in [ord('f'), ord('F')]:
            cur = tele['fan_over']
            nxt = "max" if cur == "auto" else ("silent" if cur == "max" else "auto")
            run_sudo_tune("fan", nxt)
            msg_banner = f"Dual Fan Mode set to: {nxt.upper()}"
            banner_timer = time.time() + 3
        elif ch in [ord('r'), ord('R')]:
            cur = tele['ref_over']
            nxt = "60" if cur == "auto" else ("40" if cur == "60" else "auto")
            run_sudo_tune("refresh", nxt)
            msg_banner = f"Display Refresh set to: {nxt}"
            banner_timer = time.time() + 3
        elif ch in [ord('w'), ord('W')]:
            cur = tele['wf_ps']
            nxt = "on" if cur == "auto" else ("off" if cur == "on" else "auto")
            run_sudo_tune("wifi", nxt)
            msg_banner = f"Wi-Fi Power Save set to: {nxt}"
            banner_timer = time.time() + 3
        elif ch in [ord('b'), ord('B')]:
            run_sudo_tune("bt", "toggle")
            msg_banner = "Toggled Bluetooth Radio"
            banner_timer = time.time() + 3
        elif ch in [ord('g'), ord('G')]:
            # GPU Clean Action
            raw_apps = run_cmd(["sudo", "-n", str(POWER_TUNE), "gpu", "list"])
            try:
                apps = json.loads(raw_apps)
            except Exception:
                apps = []
            
            if len(apps) > 0:
                app_names = ", ".join([f"{a['name']}({a['pid']})" for a in apps])
                stdscr.addstr(24, 6, f"⚠️ Terminate GPU apps ({app_names})? [Y/N]: ", curses.color_pair(5) | curses.A_BOLD)
                stdscr.refresh()
                stdscr.nodelay(False)
                confirm = stdscr.getch()
                stdscr.nodelay(True)
                if confirm in [ord('y'), ord('Y')]:
                    run_sudo_tune("gpu", "clean")
                    msg_banner = "Cleaned GPU processes & forced D3cold sleep!"
                else:
                    msg_banner = "GPU Clean cancelled."
            else:
                run_sudo_tune("gpu", "clean")
                msg_banner = "GPU Clean executed (Already 0 compute apps)"
            banner_timer = time.time() + 3
        elif ch in [ord('t'), ord('T')]:
            run_sudo_tune("burst", "5")
            msg_banner = "Executed 5-second Turbo Boost"
            banner_timer = time.time() + 3

        time.sleep(0.3)

def main():
    curses.wrapper(draw_tui)

if __name__ == "__main__":
    main()
