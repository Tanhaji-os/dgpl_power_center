#!/usr/bin/env bash
# ==============================================================================
# 👑 OP MASTER INSTALLER & SYSTEM DEPLOYMENT SUITE
# ==============================================================================
# Automated, cross-distribution installation and lifecycle management for
# OP Workstation Power, Thermal Guard, GPU Sleep Enforcer & LLM Runner.
#
# Supported Distros: Arch, Fedora, Debian/Ubuntu, openSUSE, Alpine, Void, NixOS
# Supported DEs: KDE Plasma, GNOME, Sway, Hyprland, XFCE, Headless
#
# Usage:
#   ./install.sh             # Auto-detects environment (User mode if non-root)
#   ./install.sh --user      # Install to ~/.local/bin (no root/sudo required)
#   ./install.sh --system    # Install to /usr/local/bin (requires sudo)
#   ./install.sh --uninstall # Remove all installed binaries, units & desktop files
#   ./install.sh --dry-run   # Preview actions without making changes
# ==============================================================================

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
CRATES_DIR="${SCRIPT_DIR}/crates"

# ANSI Colors
BOLD='\033[1m'
GREEN='\033[0;32m'
BLUE='\033[0;34m'
YELLOW='\033[1;33m'
CYAN='\033[0;36m'
RED='\033[0;31m'
NC='\033[0m'

# Mode defaults
INSTALL_MODE="auto"
DRY_RUN=false
DO_UNINSTALL=false

show_help() {
    cat << EOF
Usage: $(basename "$0") [OPTIONS]

Options:
  --user        Install to ~/.local/bin and user systemd (no root required)
  --system      Install to /usr/local/bin, /usr/share, and udev rules (requires sudo)
  --uninstall   Remove all installed OP binaries, desktop files, and systemd units
  --dry-run     Show planned installation actions without executing
  -h, --help    Show this help message
EOF
}

# Parse CLI options
while [[ $# -gt 0 ]]; do
    case "$1" in
        --user)
            INSTALL_MODE="user"
            shift
            ;;
        --system)
            INSTALL_MODE="system"
            shift
            ;;
        --dry-run)
            DRY_RUN=true
            shift
            ;;
        --uninstall)
            DO_UNINSTALL=true
            shift
            ;;
        -h|--help)
            show_help
            exit 0
            ;;
        *)
            echo -e "${RED}Unknown option: $1${NC}"
            show_help
            exit 1
            ;;
    esac
done

if [[ "${INSTALL_MODE}" == "auto" ]]; then
    if [[ $EUID -eq 0 ]]; then
        INSTALL_MODE="system"
    else
        INSTALL_MODE="user"
    fi
fi

if [[ "${INSTALL_MODE}" == "system" && $EUID -ne 0 && "${DO_UNINSTALL}" == false && "${DRY_RUN}" == false ]]; then
    if ! command -v sudo &>/dev/null; then
        echo -e "${RED}Error: System-wide install requires root privileges or sudo.${NC}"
        echo -e "Use ${CYAN}./install.sh --user${NC} to install without root privileges."
        exit 1
    fi
    SUDO="sudo"
else
    SUDO=""
fi

# Target Directories
if [[ "${INSTALL_MODE}" == "system" ]]; then
    BIN_DIR="/usr/local/bin"
    APPS_DIR="/usr/local/share/applications"
    SYSTEMD_DIR="/etc/systemd/user"
    UDEV_DIR="/etc/udev/rules.d"
else
    BIN_DIR="${HOME}/.local/bin"
    APPS_DIR="${HOME}/.local/share/applications"
    SYSTEMD_DIR="${HOME}/.config/systemd/user"
    AUTOSTART_DIR="${HOME}/.config/autostart"
    UDEV_DIR="/etc/udev/rules.d"
fi

# ==============================================================================
# UNINSTALLATION WORKFLOW
# ==============================================================================
if [[ "${DO_UNINSTALL}" == true ]]; then
    echo -e "${BOLD}${YELLOW}Uninstalling OP Workstation Suite...${NC}"

    # Stop user service if active
    if command -v systemctl &>/dev/null; then
        systemctl --user stop op-power-widget.service 2>/dev/null || true
        systemctl --user disable op-power-widget.service 2>/dev/null || true
    fi

    # Remove user binaries & files
    rm -f "${HOME}/.local/bin/op" "${HOME}/.local/bin/op-gui"
    rm -f "${HOME}/.local/share/applications/op-gui.desktop"
    rm -f "${HOME}/.config/systemd/user/op-power-widget.service"
    rm -f "${HOME}/.config/autostart/op-tray.desktop"

    # Remove system binaries if present
    if [[ $EUID -eq 0 || -n "${SUDO}" ]]; then
        ${SUDO} rm -f "/usr/local/bin/op" "/usr/local/bin/op-gui"
        ${SUDO} rm -f "/usr/local/share/applications/op-gui.desktop"
        ${SUDO} rm -f "/etc/udev/rules.d/99-op-power.rules"
        if command -v udevadm &>/dev/null; then
            ${SUDO} udevadm control --reload-rules 2>/dev/null || true
        fi
    fi

    echo -e "${GREEN}✓ OP Workstation Suite successfully uninstalled.${NC}"
    exit 0
fi

# ==============================================================================
# ENVIRONMENT & PACKAGE MANAGER DETECTION
# ==============================================================================
echo -e "${BOLD}${CYAN}===================================================================${NC}"
echo -e "${BOLD}${CYAN}👑 OP WORKSTATION SUITE — LINUX INSTALLER${NC}"
echo -e "${BOLD}${CYAN}===================================================================${NC}"
echo -e "Mode: ${BOLD}${INSTALL_MODE}${NC} (Binaries: ${BIN_DIR})"

# Detect Package Manager
PKG_MGR="unknown"
if command -v pacman &>/dev/null; then
    PKG_MGR="pacman"
elif command -v apt-get &>/dev/null; then
    PKG_MGR="apt-get"
elif command -v dnf &>/dev/null; then
    PKG_MGR="dnf"
elif command -v zypper &>/dev/null; then
    PKG_MGR="zypper"
elif command -v apk &>/dev/null; then
    PKG_MGR="apk"
fi
echo -e "Detected Package Manager: ${BOLD}${PKG_MGR}${NC}"

# Check Rust Toolchain
if ! command -v cargo &>/dev/null || ! command -v rustc &>/dev/null; then
    echo -e "${YELLOW}Rust toolchain (cargo/rustc) was not found in PATH.${NC}"
    echo -e "To install Rust, run:"
    echo -e "  ${CYAN}curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh${NC}"
    exit 1
fi
echo -e "Rust Toolchain: ${GREEN}$(rustc --version)${NC}"

# Check Desktop Environment & Backends
DE="${XDG_CURRENT_DESKTOP:-Unknown}"
SESSION_TYPE="${XDG_SESSION_TYPE:-Unknown}"
echo -e "Desktop Environment: ${BOLD}${DE}${NC} (${SESSION_TYPE})"

if command -v kscreen-doctor &>/dev/null; then
    echo -e "Display Switcher: ${GREEN}kscreen-doctor (KDE Plasma)${NC}"
elif command -v wlr-randr &>/dev/null; then
    echo -e "Display Switcher: ${GREEN}wlr-randr (Wayland / wlroots)${NC}"
elif command -v xrandr &>/dev/null; then
    echo -e "Display Switcher: ${GREEN}xrandr (X11 / XWayland)${NC}"
else
    echo -e "Display Switcher: ${YELLOW}Generic Fallback (no dynamic Hz tool detected)${NC}"
fi

if command -v wpctl &>/dev/null; then
    echo -e "Audio Privacy Subsystem: ${GREEN}PipeWire / WirePlumber (wpctl)${NC}"
else
    echo -e "Audio Privacy Subsystem: ${YELLOW}ALSA / Generic (wpctl optional)${NC}"
fi

# ==============================================================================
# COMPILATION
# ==============================================================================
echo -e "\n${BOLD}${BLUE}==> Building release binaries via Cargo...${NC}"
if [[ "${DRY_RUN}" == true ]]; then
    echo "[DRY-RUN] cargo build --release --manifest-path ${CRATES_DIR}/Cargo.toml"
else
    cargo build --release --manifest-path "${CRATES_DIR}/Cargo.toml"
fi

OP_BIN="${CRATES_DIR}/target/release/op"
OP_GUI_BIN="${CRATES_DIR}/target/release/op-gui"

if [[ "${DRY_RUN}" == false ]]; then
    if [[ ! -f "${OP_BIN}" || ! -f "${OP_GUI_BIN}" ]]; then
        echo -e "${RED}Error: Build failed to produce expected binaries.${NC}"
        exit 1
    fi
fi

# ==============================================================================
# DEPLOYMENT
# ==============================================================================
echo -e "\n${BOLD}${BLUE}==> Installing binaries and assets...${NC}"

if [[ "${DRY_RUN}" == true ]]; then
    echo "[DRY-RUN] mkdir -p ${BIN_DIR} ${APPS_DIR}"
    echo "[DRY-RUN] install -m 755 ${OP_BIN} ${BIN_DIR}/op"
    echo "[DRY-RUN] install -m 755 ${OP_GUI_BIN} ${BIN_DIR}/op-gui"
else
    if [[ "${INSTALL_MODE}" == "system" ]]; then
        ${SUDO} mkdir -p "${BIN_DIR}" "${APPS_DIR}"
        ${SUDO} install -m 755 "${OP_BIN}" "${BIN_DIR}/op"
        ${SUDO} install -m 755 "${OP_GUI_BIN}" "${BIN_DIR}/op-gui"
    else
        mkdir -p "${BIN_DIR}" "${APPS_DIR}" "${SYSTEMD_DIR}" "${AUTOSTART_DIR}"
        install -m 755 "${OP_BIN}" "${BIN_DIR}/op"
        install -m 755 "${OP_GUI_BIN}" "${BIN_DIR}/op-gui"
    fi
fi

# Auto-probe hardware and generate profile cache during installation
echo -e "\n${BOLD}${BLUE}==> Probing & caching system hardware profile...${NC}"
if [[ "${DRY_RUN}" == true ]]; then
    echo "[DRY-RUN] ${BIN_DIR}/op hardware probe --save"
else
    "${BIN_DIR}/op" hardware probe --save || true
fi

# Install Desktop Application Entry
DESKTOP_ENTRY="${APPS_DIR}/op-gui.desktop"
echo -e "Installing desktop application launcher: ${CYAN}${DESKTOP_ENTRY}${NC}"
if [[ "${DRY_RUN}" == true ]]; then
    echo "[DRY-RUN] Write ${DESKTOP_ENTRY}"
else
    DESKTOP_CONTENT="[Desktop Entry]
Name=OP Workstation Performance
Comment=Workstation Power Scaling, Thermal Guard, GPU Sleep & LLM Control
Exec=${BIN_DIR}/op-gui
Icon=preferences-system-power
Terminal=false
Type=Application
Categories=System;Settings;HardwareSettings;
Keywords=power;battery;gpu;fan;thermal;performance;
StartupNotify=true
"
    if [[ "${INSTALL_MODE}" == "system" ]]; then
        echo "${DESKTOP_CONTENT}" | ${SUDO} tee "${DESKTOP_ENTRY}" >/dev/null
    else
        echo "${DESKTOP_CONTENT}" > "${DESKTOP_ENTRY}"
    fi
fi

# Install Systemd User Service & Autostart
if [[ "${INSTALL_MODE}" == "user" ]]; then
    SERVICE_FILE="${SYSTEMD_DIR}/op-power-widget.service"
    echo -e "Installing user systemd service: ${CYAN}${SERVICE_FILE}${NC}"
    if [[ "${DRY_RUN}" == true ]]; then
        echo "[DRY-RUN] Write ${SERVICE_FILE}"
        echo "[DRY-RUN] systemctl --user daemon-reload && systemctl --user enable op-power-widget.service"
    else
        cat << EOF > "${SERVICE_FILE}"
[Unit]
Description=OP Workstation Hardware Power & Tray Orchestrator
After=graphical-session.target

[Service]
Type=simple
ExecStart=${BIN_DIR}/op tray
Restart=on-failure
RestartSec=5s
Environment=PATH=${BIN_DIR}:/usr/bin:/bin

[Install]
WantedBy=graphical-session.target
EOF
        if command -v systemctl &>/dev/null; then
            systemctl --user daemon-reload 2>/dev/null || true
        fi
    fi

    # Autostart entry
    AUTOSTART_ENTRY="${AUTOSTART_DIR}/op-gui.desktop"
    if [[ "${DRY_RUN}" == true ]]; then
        echo "[DRY-RUN] cp ${DESKTOP_ENTRY} ${AUTOSTART_ENTRY}"
    else
        cp "${DESKTOP_ENTRY}" "${AUTOSTART_ENTRY}"
    fi
fi

# Install Udev Rules for Non-Root Sysfs Control (if system or sudo available)
if [[ -n "${SUDO}" || $EUID -eq 0 ]]; then
    UDEV_RULE="${UDEV_DIR}/99-op-power.rules"
    echo -e "Deploying hardware udev permission rules: ${CYAN}${UDEV_RULE}${NC}"
    if [[ "${DRY_RUN}" == true ]]; then
        echo "[DRY-RUN] Write ${UDEV_RULE}"
    else
        ${SUDO} tee "${UDEV_RULE}" >/dev/null << 'EOF'
# OP Workstation Hardware Power & Thermal Rules
# Grants wheel/sudo members permission to write CPU cpufreq scaling and thermal governors
SUBSYSTEM=="cpu", ATTR{cpufreq/scaling_max_freq}="/bin/chmod 0666 %N"
SUBSYSTEM=="cpu", ATTR{cpufreq/scaling_governor}="/bin/chmod 0666 %N"
SUBSYSTEM=="cpu", ATTR{cpufreq/energy_performance_preference}="/bin/chmod 0666 %N"
SUBSYSTEM=="power_supply", ATTR{power/control}="/bin/chmod 0666 %N"
EOF
        if command -v udevadm &>/dev/null; then
            ${SUDO} udevadm control --reload-rules 2>/dev/null || true
        fi
    fi
fi

# Ensure ~/.local/bin is in PATH for user mode
if [[ "${INSTALL_MODE}" == "user" ]]; then
    if [[ ":$PATH:" != *":${HOME}/.local/bin:"* ]]; then
        echo -e "\n${YELLOW}Notice: ${HOME}/.local/bin is not in your current PATH.${NC}"
        echo -e "Add it by adding this line to your ~/.bashrc or ~/.zshrc:"
        echo -e "  ${CYAN}export PATH=\"\$HOME/.local/bin:\$PATH\"${NC}"
    fi
fi

echo -e "\n${BOLD}${GREEN}===================================================================${NC}"
echo -e "${BOLD}${GREEN}✓ OP WORKSTATION SUITE INSTALLED SUCCESSFULLY!${NC}"
echo -e "${BOLD}${GREEN}===================================================================${NC}"
echo -e "Commands available:"
echo -e "  • CLI Orchestrator : ${CYAN}${BIN_DIR}/op${NC} (or simply ${BOLD}op${NC})"
echo -e "  • Desktop GUI      : ${CYAN}${BIN_DIR}/op-gui${NC} (or launch via Application Menu)"
echo -e "\nTry running:"
echo -e "  ${BOLD}op power status${NC}     - View active CPU dial level & battery power draw"
echo -e "  ${BOLD}op temp${NC}             - View live CPU and hardware thermals"
echo -e "  ${BOLD}op pcie list${NC}        - View PCIe peripheral plug states"
echo -e "  ${BOLD}op-gui${NC}              - Launch Liquid-Glass Desktop GUI"
