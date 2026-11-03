// crates/op-core/src/pcie.rs
// Granular Per-Device PCIe Slot Manager & Smart Plug-and-Play Power Orchestrator

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub fn pcie_policy_dir() -> PathBuf {
    crate::get_runtime_dir()
}

pub fn perm_pcie_policy_dir() -> PathBuf {
    crate::get_config_dir().join("policies")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PcieDeviceStatus {
    pub id: String,                // "eth", "sd", "wifi", "gpu", "usb"
    pub display_name: String,      // "Realtek Gigabit Ethernet (eno1)"
    pub bdf: String,               // "0000:02:00.0"
    pub driver: String,            // "r8169"
    pub runtime_status: String,    // "active", "suspended", "disabled"
    pub policy: String,            // "auto_plug", "full_power", "eco", "disabled"
    pub is_plugged: bool,          // Cable connected or SD card present
    pub extra_info: String,        // "1000 Mbps Full Power" or "No Carrier (D3hot 0W)"
}

pub struct PcieController;

impl PcieController {
    // ==========================================
    // Policy Persistence Helpers (2-Tier: tmpfs + ~/.config/op)
    // ==========================================
    pub fn read_policy(name: &str, default_val: &str) -> String {
        let runtime_path = pcie_policy_dir().join(format!("op-policy-pcie-{}", name));
        if let Ok(s) = fs::read_to_string(&runtime_path) {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
        let perm_path = perm_pcie_policy_dir().join(format!("op-policy-pcie-{}", name));
        if let Ok(s) = fs::read_to_string(&perm_path) {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
        default_val.to_string()
    }

    pub fn write_policy(name: &str, val: &str) {
        let rt = pcie_policy_dir();
        let _ = fs::create_dir_all(&rt);
        let _ = fs::write(rt.join(format!("op-policy-pcie-{}", name)), val);

        let perm = perm_pcie_policy_dir();
        let _ = fs::create_dir_all(&perm);
        let _ = fs::write(perm.join(format!("op-policy-pcie-{}", name)), val);
    }

    pub fn enforce_saved_policies() -> Result<(), String> {
        let eth_pol = Self::read_policy("eth", "auto_plug");
        let _ = Self::set_eth_policy(&eth_pol);

        let sd_pol = Self::read_policy("sd", "auto_plug");
        let _ = Self::set_sd_policy(&sd_pol);

        let wifi_pol = Self::read_policy("wifi", "auto_plug");
        let _ = Self::set_wifi_policy(&wifi_pol);

        let gpu_pol = Self::read_policy("gpu", "disabled");
        let _ = Self::set_gpu_policy(&gpu_pol);

        let usb_pol = Self::read_policy("usb", "auto_plug");
        let _ = Self::set_usb_policy(&usb_pol);

        Ok(())
    }

    // ==========================================
    // 1. Realtek Gigabit Ethernet (eno1)
    // ==========================================
    pub fn get_eth_carrier() -> bool {
        fs::read_to_string("/sys/class/net/eno1/carrier")
            .map(|s| s.trim() == "1")
            .unwrap_or(false)
    }

    pub fn is_eth_bound() -> bool {
        Path::new("/sys/bus/pci/devices/0000:02:00.0/driver").exists()
    }

    pub fn set_eth_policy(policy: &str) -> Result<(), String> {
        match policy {
            "disabled" | "off" => {
                Self::write_policy("eth", "disabled");
                // Unbind driver to completely power down hardware
                if Self::is_eth_bound() {
                    let _ = fs::write("/sys/bus/pci/drivers/r8169/unbind", "0000:02:00.0");
                }
                Ok(())
            }
            "full_power" | "full" | "enabled" => {
                Self::write_policy("eth", "full_power");
                // Ensure driver is bound and forced active
                if !Self::is_eth_bound() {
                    let _ = fs::write("/sys/bus/pci/drivers/r8169/bind", "0000:02:00.0");
                }
                let _ = fs::write("/sys/bus/pci/devices/0000:02:00.0/power/control", "on");
                Ok(())
            }
            "auto_plug" | "auto" => {
                Self::write_policy("eth", "auto_plug");
                // Ensure driver bound with auto power control
                if !Self::is_eth_bound() {
                    let _ = fs::write("/sys/bus/pci/drivers/r8169/bind", "0000:02:00.0");
                }
                let _ = fs::write("/sys/bus/pci/devices/0000:02:00.0/power/control", "auto");
                Ok(())
            }
            "eco" => {
                Self::write_policy("eth", "eco");
                if !Self::is_eth_bound() {
                    let _ = fs::write("/sys/bus/pci/drivers/r8169/bind", "0000:02:00.0");
                }
                let _ = fs::write("/sys/bus/pci/devices/0000:02:00.0/power/control", "auto");
                Ok(())
            }
            _ => Err("Invalid ethernet policy. Use 'auto_plug', 'full_power', 'eco', or 'disabled'".to_string()),
        }
    }

    // ==========================================
    // 2. Realtek PCIe SD Card Reader (rtsx_pci)
    // ==========================================
    pub fn is_sd_bound() -> bool {
        Path::new("/sys/bus/pci/devices/0000:04:00.0/driver").exists()
    }

    pub fn set_sd_policy(policy: &str) -> Result<(), String> {
        match policy {
            "disabled" | "off" => {
                Self::write_policy("sd", "disabled");
                if Self::is_sd_bound() {
                    let _ = fs::write("/sys/bus/pci/drivers/rtsx_pci/unbind", "0000:04:00.0");
                }
                Ok(())
            }
            "full_power" | "full" | "enabled" => {
                Self::write_policy("sd", "full_power");
                if !Self::is_sd_bound() {
                    let _ = fs::write("/sys/bus/pci/drivers/rtsx_pci/bind", "0000:04:00.0");
                }
                let _ = fs::write("/sys/bus/pci/devices/0000:04:00.0/power/control", "on");
                Ok(())
            }
            "auto_plug" | "auto" => {
                Self::write_policy("sd", "auto_plug");
                if !Self::is_sd_bound() {
                    let _ = fs::write("/sys/bus/pci/drivers/rtsx_pci/bind", "0000:04:00.0");
                }
                let _ = fs::write("/sys/bus/pci/devices/0000:04:00.0/power/control", "auto");
                Ok(())
            }
            _ => Err("Invalid SD card policy. Use 'auto_plug', 'full_power', or 'disabled'".to_string()),
        }
    }

    // ==========================================
    // 3. MediaTek MT7921 Wi-Fi 6 (wlo1)
    // ==========================================
    pub fn is_wifi_powersave_on() -> bool {
        if let Ok(output) = Command::new("iw").args(["dev", "wlo1", "get", "power_save"]).output() {
            let s = String::from_utf8_lossy(&output.stdout);
            return s.contains("Power save: on");
        }
        false
    }

    pub fn set_wifi_policy(policy: &str) -> Result<(), String> {
        match policy {
            "disabled" | "off" => {
                Self::write_policy("wifi", "disabled");
                let _ = Command::new("rfkill").args(["block", "wifi"]).status();
                Ok(())
            }
            "full_power" | "full" => {
                Self::write_policy("wifi", "full_power");
                let _ = Command::new("rfkill").args(["unblock", "wifi"]).status();
                let _ = Command::new("iw").args(["dev", "wlo1", "set", "power_save", "off"]).status();
                Ok(())
            }
            "auto_plug" | "auto" | "eco" => {
                Self::write_policy("wifi", "auto_plug");
                let _ = Command::new("rfkill").args(["unblock", "wifi"]).status();
                let _ = Command::new("iw").args(["dev", "wlo1", "set", "power_save", "on"]).status();
                Ok(())
            }
            _ => Err("Invalid Wi-Fi policy. Use 'auto_plug', 'full_power', or 'disabled'".to_string()),
        }
    }

    // ==========================================
    // 4. NVIDIA RTX 2050 Mobile (0000:01:00.0)
    // ==========================================
    pub fn set_gpu_policy(policy: &str) -> Result<(), String> {
        let vga_dir = crate::gpu::GpuController::find_nvidia_pci_dir();
        let audio_dir = crate::gpu::GpuController::find_nvidia_audio_pci_dir();

        match policy {
            "disabled" | "force_sleep" | "0w" => {
                Self::write_policy("gpu", "disabled");
                let _ = fs::write(vga_dir.join("power/control"), "auto");
                let _ = fs::write(audio_dir.join("power/control"), "auto");
                let _ = crate::gpu::GpuController::clean_sleep();
                Ok(())
            }
            "full_power" | "d0" => {
                Self::write_policy("gpu", "full_power");
                let _ = fs::write(vga_dir.join("power/control"), "on");
                let _ = fs::write(audio_dir.join("power/control"), "on");
                Ok(())
            }
            "auto_plug" | "auto" => {
                Self::write_policy("gpu", "auto_plug");
                let _ = fs::write(vga_dir.join("power/control"), "auto");
                let _ = fs::write(audio_dir.join("power/control"), "auto");
                Ok(())
            }
            _ => Err("Invalid GPU policy. Use 'auto_plug', 'full_power', or 'disabled'".to_string()),
        }
    }

    // ==========================================
    // 5. AMD USB4 / xHCI Host Controllers & Autosuspend
    // ==========================================
    pub const USB_PCIE_CONTROLLERS: &[&str] = &[
        "0000:06:00.3",
        "0000:06:00.4",
        "0000:07:00.0",
        "0000:07:00.3",
        "0000:07:00.4",
    ];

    pub fn get_external_usb_devices() -> Vec<String> {
        let mut list = Vec::new();
        let usb_dev_dir = Path::new("/sys/bus/usb/devices");
        if let Ok(entries) = fs::read_dir(usb_dev_dir) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let name_str = name.to_string_lossy();
                // Exclude root hubs (usb1..usb9) and internal camera (1-3) & bluetooth (1-4)
                if !name_str.starts_with("usb") && name_str != "1-3" && name_str != "1-4" {
                    let prod_path = entry.path().join("product");
                    if let Ok(prod) = fs::read_to_string(prod_path) {
                        let trimmed = prod.trim();
                        if !trimmed.is_empty() {
                            list.push(format!("{}: {}", name_str, trimmed));
                        }
                    }
                }
            }
        }
        list
    }

    pub fn is_usb_autosuspend_on() -> bool {
        // Check power/control on external hub usb3
        fs::read_to_string("/sys/bus/usb/devices/usb3/power/control")
            .map(|s| s.trim() == "auto")
            .unwrap_or(false)
    }

    pub fn set_usb_policy(policy: &str) -> Result<(), String> {
        match policy {
            "disabled" | "off" => {
                Self::write_policy("usb", "disabled");
                // For external USB controllers (06:00.4, 07:00.0, 07:00.3, 07:00.4), force auto suspend with 0ms delay
                for bdf in &Self::USB_PCIE_CONTROLLERS[1..] {
                    let _ = fs::write(format!("/sys/bus/pci/devices/{}/power/control", bdf), "auto");
                }
                for i in 3..=9 {
                    let _ = fs::write(format!("/sys/bus/usb/devices/usb{}/power/control", i), "auto");
                    let _ = fs::write(format!("/sys/bus/usb/devices/usb{}/power/autosuspend_delay_ms", i), "0");
                }
                Ok(())
            }
            "full_power" | "full" | "on" => {
                Self::write_policy("usb", "full_power");
                // Force controllers and hubs active
                for bdf in Self::USB_PCIE_CONTROLLERS {
                    let _ = fs::write(format!("/sys/bus/pci/devices/{}/power/control", bdf), "on");
                }
                for i in 1..=9 {
                    let _ = fs::write(format!("/sys/bus/usb/devices/usb{}/power/control", i), "on");
                }
                Ok(())
            }
            "auto_plug" | "auto" | "eco" => {
                Self::write_policy("usb", "auto_plug");
                // Allow dynamic autosuspend on all controllers and hubs (2s timeout)
                for bdf in Self::USB_PCIE_CONTROLLERS {
                    let _ = fs::write(format!("/sys/bus/pci/devices/{}/power/control", bdf), "auto");
                }
                for i in 1..=9 {
                    let _ = fs::write(format!("/sys/bus/usb/devices/usb{}/power/control", i), "auto");
                    let _ = fs::write(format!("/sys/bus/usb/devices/usb{}/power/autosuspend_delay_ms", i), "2000");
                }
                Ok(())
            }
            _ => Err("Invalid USB policy. Use 'auto_plug', 'full_power', or 'disabled'".to_string()),
        }
    }

    // ==========================================
    // Device Enumeration List
    // ==========================================
    pub fn list_devices() -> Vec<PcieDeviceStatus> {
        let mut devices = Vec::new();

        // 1. Realtek Gigabit Ethernet
        let eth_bound = Self::is_eth_bound();
        let eth_carrier = Self::get_eth_carrier();
        let eth_runtime = if !eth_bound {
            "disabled".to_string()
        } else {
            fs::read_to_string("/sys/bus/pci/devices/0000:02:00.0/power/runtime_status")
                .map(|s| s.trim().to_string())
                .unwrap_or_else(|_| "active".to_string())
        };
        let eth_extra = if !eth_bound {
            "Disabled (0.0W)".to_string()
        } else if eth_carrier {
            "1000 Mbps Full Gigabit (Connected)".to_string()
        } else {
            "No Cable (D3hot 0.0W)".to_string()
        };

        devices.push(PcieDeviceStatus {
            id: "eth".to_string(),
            display_name: "Realtek Gigabit Ethernet (eno1)".to_string(),
            bdf: "0000:02:00.0".to_string(),
            driver: "r8169".to_string(),
            runtime_status: eth_runtime,
            policy: Self::read_policy("eth", "auto_plug"),
            is_plugged: eth_carrier,
            extra_info: eth_extra,
        });

        // 2. Realtek SD Card Reader
        let sd_bound = Self::is_sd_bound();
        let sd_runtime = if !sd_bound {
            "disabled".to_string()
        } else {
            fs::read_to_string("/sys/bus/pci/devices/0000:04:00.0/power/runtime_status")
                .map(|s| s.trim().to_string())
                .unwrap_or_else(|_| "suspended".to_string())
        };
        let sd_extra = if !sd_bound {
            "Disabled (0.0W)".to_string()
        } else {
            "Auto Standby (Active on Insert)".to_string()
        };

        devices.push(PcieDeviceStatus {
            id: "sd".to_string(),
            display_name: "Realtek SD Card Reader".to_string(),
            bdf: "0000:04:00.0".to_string(),
            driver: "rtsx_pci".to_string(),
            runtime_status: sd_runtime,
            policy: Self::read_policy("sd", "auto_plug"),
            is_plugged: false,
            extra_info: sd_extra,
        });

        // 3. MediaTek Wi-Fi 6
        let wifi_ps = Self::is_wifi_powersave_on();
        let wifi_runtime = fs::read_to_string("/sys/bus/pci/devices/0000:03:00.0/power/runtime_status")
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|_| "active".to_string());
        let wifi_extra = if wifi_ps {
            "802.11ax PowerSave: On".to_string()
        } else {
            "Low-Ping Performance (No PS)".to_string()
        };

        devices.push(PcieDeviceStatus {
            id: "wifi".to_string(),
            display_name: "MediaTek MT7921 Wi-Fi 6 (wlo1)".to_string(),
            bdf: "0000:03:00.0".to_string(),
            driver: "mt7921e".to_string(),
            runtime_status: wifi_runtime,
            policy: Self::read_policy("wifi", "auto_plug"),
            is_plugged: true,
            extra_info: wifi_extra,
        });

        // 4. NVIDIA RTX 2050
        let gpu_status = crate::gpu::GpuController::get_status();
        let gpu_extra = if gpu_status.is_d3cold {
            "D3cold 0.0W Sleep (Power Cut)".to_string()
        } else {
            format!("D0 Active ({:.1}W)", gpu_status.est_power_watts)
        };

        devices.push(PcieDeviceStatus {
            id: "gpu".to_string(),
            display_name: "NVIDIA GeForce RTX 2050 Mobile".to_string(),
            bdf: "0000:01:00.0".to_string(),
            driver: "nvidia".to_string(),
            runtime_status: if gpu_status.is_d3cold { "suspended".to_string() } else { "active".to_string() },
            policy: Self::read_policy("gpu", "auto_plug"),
            is_plugged: !gpu_status.is_d3cold,
            extra_info: gpu_extra,
        });

        // 5. AMD Rembrandt USB4 / xHCI Host Controllers
        let ext_usb = Self::get_external_usb_devices();
        let usb_ps = Self::is_usb_autosuspend_on();
        let usb_policy = Self::read_policy("usb", "auto_plug");
        let usb_extra = if !ext_usb.is_empty() {
            format!("{} Active Device(s) Plugged", ext_usb.len())
        } else if usb_policy == "disabled" {
            "Disabled (0.0W External)".to_string()
        } else if usb_ps {
            "Smart Autosuspend (0.0W Standby)".to_string()
        } else {
            "Full Power (Always Awake)".to_string()
        };

        devices.push(PcieDeviceStatus {
            id: "usb".to_string(),
            display_name: "AMD Rembrandt USB4 / xHCI".to_string(),
            bdf: "0000:06:00.3..07:00.4".to_string(),
            driver: "xhci_hcd".to_string(),
            runtime_status: if ext_usb.is_empty() && (usb_ps || usb_policy == "disabled") { "suspended".to_string() } else { "active".to_string() },
            policy: usb_policy,
            is_plugged: !ext_usb.is_empty(),
            extra_info: usb_extra,
        });

        devices
    }

    pub fn set_device_policy(device: &str, policy: &str) -> Result<(), String> {
        match device {
            "eth" => Self::set_eth_policy(policy),
            "sd" => Self::set_sd_policy(policy),
            "wifi" => Self::set_wifi_policy(policy),
            "gpu" => Self::set_gpu_policy(policy),
            "usb" => Self::set_usb_policy(policy),
            _ => Err(format!("Unknown PCIe device: {}", device)),
        }
    }

    // ==========================================
    // Synchronize All Devices on Charger / State Changes
    // ==========================================
    pub fn sync_all_pcie(is_ac: bool) -> Result<(), String> {
        // 1. Ethernet Smart Plug-and-Play
        let eth_pol = Self::read_policy("eth", "auto_plug");
        if eth_pol == "auto_plug" {
            let carrier = Self::get_eth_carrier();
            if carrier {
                // Cable connected: give full 1000Mbps gigabit power even on battery!
                if !Self::is_eth_bound() {
                    let _ = fs::write("/sys/bus/pci/drivers/r8169/bind", "0000:02:00.0");
                }
                let _ = fs::write("/sys/bus/pci/devices/0000:02:00.0/power/control", "on");
            } else {
                // No cable: ensure runtime auto sleep
                let _ = fs::write("/sys/bus/pci/devices/0000:02:00.0/power/control", "auto");
            }
        }

        // 2. Wi-Fi Smart PowerSave
        let wifi_pol = Self::read_policy("wifi", "auto_plug");
        if wifi_pol == "auto_plug" {
            let target_ps = if is_ac { "off" } else { "on" };
            let _ = Command::new("iw").args(["dev", "wlo1", "set", "power_save", target_ps]).status();
        }

        // 3. GPU Runtime Control
        let gpu_pol = Self::read_policy("gpu", "auto_plug");
        if gpu_pol == "auto_plug" {
            let _ = fs::write("/sys/bus/pci/devices/0000:01:00.0/power/control", "auto");
        }

        // 4. USB Autosuspend Sync
        let usb_pol = Self::read_policy("usb", "auto_plug");
        if usb_pol == "auto_plug" {
            let _ = Self::set_usb_policy("auto_plug");
        }

        Ok(())
    }
}
