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
    pub display_name: String,      // Human-readable device name
    pub bdf: String,               // Bus Device Function (PCIe BDF)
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
    // Dynamic Device Probers (0 hardcoded BDFs/names)
    // ==========================================

    /// Discover physical Ethernet device: (iface_name, bdf, driver, pci_path)
    pub fn find_eth_device() -> Option<(String, String, String, PathBuf)> {
        if let Ok(entries) = fs::read_dir("/sys/class/net") {
            for entry in entries.flatten() {
                let iface = entry.file_name().to_string_lossy().to_string();
                if iface == "lo" || iface.starts_with("docker") || iface.starts_with("br-") || iface.starts_with("veth") {
                    continue;
                }
                let p = entry.path();
                if p.join("wireless").exists() || p.join("phy80211").exists() {
                    continue;
                }
                let dev_link = p.join("device");
                if let Ok(pci_path) = fs::canonicalize(&dev_link) {
                    let bdf = pci_path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    let driver = fs::canonicalize(pci_path.join("driver"))
                        .ok()
                        .and_then(|d| d.file_name().map(|n| n.to_string_lossy().to_string()))
                        .unwrap_or_else(|| "unknown".to_string());
                    return Some((iface, bdf, driver, pci_path));
                }
            }
        }
        None
    }

    /// Discover physical Wi-Fi device: (iface_name, bdf, driver, pci_path)
    pub fn find_wifi_device() -> Option<(String, String, String, PathBuf)> {
        if let Ok(entries) = fs::read_dir("/sys/class/net") {
            for entry in entries.flatten() {
                let iface = entry.file_name().to_string_lossy().to_string();
                let p = entry.path();
                if p.join("wireless").exists() || p.join("phy80211").exists() {
                    let dev_link = p.join("device");
                    if let Ok(pci_path) = fs::canonicalize(&dev_link) {
                        let bdf = pci_path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                        let driver = fs::canonicalize(pci_path.join("driver"))
                            .ok()
                            .and_then(|d| d.file_name().map(|n| n.to_string_lossy().to_string()))
                            .unwrap_or_else(|| "unknown".to_string());
                        return Some((iface, bdf, driver, pci_path));
                    }
                }
            }
        }
        None
    }

    /// Discover SD card reader: (bdf, driver, pci_path)
    pub fn find_sd_device() -> Option<(String, String, PathBuf)> {
        if let Ok(entries) = fs::read_dir("/sys/bus/pci/devices") {
            for entry in entries.flatten() {
                let p = entry.path();
                if let Ok(class_str) = fs::read_to_string(p.join("class")) {
                    let trimmed = class_str.trim();
                    if trimmed.starts_with("0xff00") || trimmed.starts_with("0x0805") {
                        let bdf = entry.file_name().to_string_lossy().to_string();
                        let driver = fs::canonicalize(p.join("driver"))
                            .ok()
                            .and_then(|d| d.file_name().map(|n| n.to_string_lossy().to_string()))
                            .unwrap_or_else(|| "rtsx_pci".to_string());
                        return Some((bdf, driver, p));
                    }
                }
            }
        }
        None
    }

    /// Discover USB host controllers: Vec<(bdf, pci_path)>
    pub fn find_usb_controllers() -> Vec<(String, PathBuf)> {
        let mut ctrls = Vec::new();
        if let Ok(entries) = fs::read_dir("/sys/bus/pci/devices") {
            for entry in entries.flatten() {
                let p = entry.path();
                if let Ok(class_str) = fs::read_to_string(p.join("class")) {
                    if class_str.trim().starts_with("0x0c03") {
                        let bdf = entry.file_name().to_string_lossy().to_string();
                        ctrls.push((bdf, p));
                    }
                }
            }
        }
        ctrls
    }

    // ==========================================
    // 1. Dynamic Ethernet
    // ==========================================
    pub fn get_eth_carrier() -> bool {
        if let Some((iface, _, _, _)) = Self::find_eth_device() {
            fs::read_to_string(format!("/sys/class/net/{}/carrier", iface))
                .map(|s| s.trim() == "1")
                .unwrap_or(false)
        } else {
            false
        }
    }

    pub fn is_eth_bound() -> bool {
        if let Some((_, _, _, pci_path)) = Self::find_eth_device() {
            pci_path.join("driver").exists()
        } else {
            false
        }
    }

    pub fn set_eth_policy(policy: &str) -> Result<(), String> {
        if let Some((_, bdf, driver, pci_path)) = Self::find_eth_device() {
            match policy {
                "disabled" | "off" => {
                    Self::write_policy("eth", "disabled");
                    if pci_path.join("driver").exists() {
                        let _ = fs::write(format!("/sys/bus/pci/drivers/{}/unbind", driver), &bdf);
                    }
                    Ok(())
                }
                "full_power" | "full" | "enabled" => {
                    Self::write_policy("eth", "full_power");
                    if !pci_path.join("driver").exists() {
                        let _ = fs::write(format!("/sys/bus/pci/drivers/{}/bind", driver), &bdf);
                    }
                    let _ = fs::write(pci_path.join("power/control"), "on");
                    Ok(())
                }
                "auto_plug" | "auto" | "eco" => {
                    Self::write_policy("eth", policy);
                    if !pci_path.join("driver").exists() {
                        let _ = fs::write(format!("/sys/bus/pci/drivers/{}/bind", driver), &bdf);
                    }
                    let _ = fs::write(pci_path.join("power/control"), "auto");
                    Ok(())
                }
                _ => Err("Invalid ethernet policy. Use 'auto_plug', 'full_power', 'eco', or 'disabled'".to_string()),
            }
        } else {
            Ok(())
        }
    }

    // ==========================================
    // 2. Dynamic SD Card Reader
    // ==========================================
    pub fn is_sd_bound() -> bool {
        if let Some((_, _, pci_path)) = Self::find_sd_device() {
            pci_path.join("driver").exists()
        } else {
            false
        }
    }

    pub fn set_sd_policy(policy: &str) -> Result<(), String> {
        if let Some((bdf, driver, pci_path)) = Self::find_sd_device() {
            match policy {
                "disabled" | "off" => {
                    Self::write_policy("sd", "disabled");
                    if pci_path.join("driver").exists() {
                        let _ = fs::write(format!("/sys/bus/pci/drivers/{}/unbind", driver), &bdf);
                    }
                    Ok(())
                }
                "full_power" | "full" | "enabled" => {
                    Self::write_policy("sd", "full_power");
                    if !pci_path.join("driver").exists() {
                        let _ = fs::write(format!("/sys/bus/pci/drivers/{}/bind", driver), &bdf);
                    }
                    let _ = fs::write(pci_path.join("power/control"), "on");
                    Ok(())
                }
                "auto_plug" | "auto" => {
                    Self::write_policy("sd", "auto_plug");
                    if !pci_path.join("driver").exists() {
                        let _ = fs::write(format!("/sys/bus/pci/drivers/{}/bind", driver), &bdf);
                    }
                    let _ = fs::write(pci_path.join("power/control"), "auto");
                    Ok(())
                }
                _ => Err("Invalid SD card policy. Use 'auto_plug', 'full_power', or 'disabled'".to_string()),
            }
        } else {
            Ok(())
        }
    }

    // ==========================================
    // 3. Dynamic Wi-Fi
    // ==========================================
    pub fn is_wifi_powersave_on() -> bool {
        if let Some((iface, _, _, _)) = Self::find_wifi_device() {
            if let Ok(output) = Command::new("iw").args(["dev", &iface, "get", "power_save"]).output() {
                let s = String::from_utf8_lossy(&output.stdout);
                return s.contains("Power save: on");
            }
        }
        false
    }

    pub fn set_wifi_policy(policy: &str) -> Result<(), String> {
        if let Some((iface, _, _, _)) = Self::find_wifi_device() {
            match policy {
                "disabled" | "off" => {
                    Self::write_policy("wifi", "disabled");
                    let _ = Command::new("rfkill").args(["block", "wifi"]).status();
                    Ok(())
                }
                "full_power" | "full" => {
                    Self::write_policy("wifi", "full_power");
                    let _ = Command::new("rfkill").args(["unblock", "wifi"]).status();
                    let _ = Command::new("iw").args(["dev", &iface, "set", "power_save", "off"]).status();
                    Ok(())
                }
                "auto_plug" | "auto" | "eco" => {
                    Self::write_policy("wifi", "auto_plug");
                    let _ = Command::new("rfkill").args(["unblock", "wifi"]).status();
                    let _ = Command::new("iw").args(["dev", &iface, "set", "power_save", "on"]).status();
                    Ok(())
                }
                _ => Err("Invalid Wi-Fi policy. Use 'auto_plug', 'full_power', or 'disabled'".to_string()),
            }
        } else {
            Ok(())
        }
    }

    // ==========================================
    // 4. Dynamic GPU Power Policy
    // ==========================================
    pub fn set_gpu_policy(policy: &str) -> Result<(), String> {
        let profile = crate::hardware::HardwareProber::get_or_probe();
        if !profile.has_dgpu {
            return Ok(());
        }

        let vga_dir = profile.dgpu_pci_path
            .map(PathBuf::from)
            .unwrap_or_else(crate::gpu::GpuController::find_nvidia_pci_dir);
        let audio_dir = crate::gpu::GpuController::find_nvidia_audio_pci_dir();

        match policy {
            "disabled" | "force_sleep" | "0w" => {
                Self::write_policy("gpu", "disabled");
                if vga_dir.exists() {
                    let _ = fs::write(vga_dir.join("power/control"), "auto");
                }
                if audio_dir.exists() {
                    let _ = fs::write(audio_dir.join("power/control"), "auto");
                }
                let _ = crate::gpu::GpuController::clean_sleep();
                Ok(())
            }
            "full_power" | "d0" => {
                Self::write_policy("gpu", "full_power");
                if vga_dir.exists() {
                    let _ = fs::write(vga_dir.join("power/control"), "on");
                }
                if audio_dir.exists() {
                    let _ = fs::write(audio_dir.join("power/control"), "on");
                }
                Ok(())
            }
            "auto_plug" | "auto" => {
                Self::write_policy("gpu", "auto_plug");
                if vga_dir.exists() {
                    let _ = fs::write(vga_dir.join("power/control"), "auto");
                }
                if audio_dir.exists() {
                    let _ = fs::write(audio_dir.join("power/control"), "auto");
                }
                Ok(())
            }
            _ => Err("Invalid GPU policy. Use 'auto_plug', 'full_power', or 'disabled'".to_string()),
        }
    }

    // ==========================================
    // 5. Dynamic USB Controllers & Autosuspend
    // ==========================================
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
        if let Ok(entries) = fs::read_dir("/sys/bus/usb/devices") {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with("usb") {
                    if let Ok(val) = fs::read_to_string(entry.path().join("power/control")) {
                        if val.trim() == "auto" {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }

    pub fn set_usb_policy(policy: &str) -> Result<(), String> {
        let ctrls = Self::find_usb_controllers();
        match policy {
            "disabled" | "off" => {
                Self::write_policy("usb", "disabled");
                for (_, p) in &ctrls {
                    let _ = fs::write(p.join("power/control"), "auto");
                }
                if let Ok(entries) = fs::read_dir("/sys/bus/usb/devices") {
                    for entry in entries.flatten() {
                        let p = entry.path();
                        let name = entry.file_name().to_string_lossy().to_string();
                        if name.starts_with("usb") {
                            let _ = fs::write(p.join("power/control"), "auto");
                            let _ = fs::write(p.join("power/autosuspend_delay_ms"), "0");
                        }
                    }
                }
                Ok(())
            }
            "full_power" | "full" | "on" => {
                Self::write_policy("usb", "full_power");
                for (_, p) in &ctrls {
                    let _ = fs::write(p.join("power/control"), "on");
                }
                if let Ok(entries) = fs::read_dir("/sys/bus/usb/devices") {
                    for entry in entries.flatten() {
                        let p = entry.path();
                        let name = entry.file_name().to_string_lossy().to_string();
                        if name.starts_with("usb") {
                            let _ = fs::write(p.join("power/control"), "on");
                        }
                    }
                }
                Ok(())
            }
            "auto_plug" | "auto" | "eco" => {
                Self::write_policy("usb", "auto_plug");
                for (_, p) in &ctrls {
                    let _ = fs::write(p.join("power/control"), "auto");
                }
                if let Ok(entries) = fs::read_dir("/sys/bus/usb/devices") {
                    for entry in entries.flatten() {
                        let p = entry.path();
                        let name = entry.file_name().to_string_lossy().to_string();
                        if name.starts_with("usb") {
                            let _ = fs::write(p.join("power/control"), "auto");
                            let _ = fs::write(p.join("power/autosuspend_delay_ms"), "2000");
                        }
                    }
                }
                Ok(())
            }
            _ => Err("Invalid USB policy. Use 'auto_plug', 'full_power', or 'disabled'".to_string()),
        }
    }

    // ==========================================
    // Dynamic Device Enumeration List (0 Phantom Devices)
    // ==========================================
    pub fn list_devices() -> Vec<PcieDeviceStatus> {
        let mut devices = Vec::new();

        // 1. Physical Ethernet (if present)
        if let Some((iface, bdf, driver, pci_path)) = Self::find_eth_device() {
            let eth_bound = pci_path.join("driver").exists();
            let eth_carrier = Self::get_eth_carrier();
            let eth_runtime = if !eth_bound {
                "disabled".to_string()
            } else {
                fs::read_to_string(pci_path.join("power/runtime_status"))
                    .map(|s| s.trim().to_string())
                    .unwrap_or_else(|_| "active".to_string())
            };
            let eth_extra = if !eth_bound {
                "Disabled (0.0W)".to_string()
            } else if eth_carrier {
                "Gigabit Connected (Full Power)".to_string()
            } else {
                "No Cable (D3hot 0.0W)".to_string()
            };

            devices.push(PcieDeviceStatus {
                id: "eth".to_string(),
                display_name: format!("Ethernet ({})", iface),
                bdf,
                driver,
                runtime_status: eth_runtime,
                policy: Self::read_policy("eth", "auto_plug"),
                is_plugged: eth_carrier,
                extra_info: eth_extra,
            });
        }

        // 2. Physical SD Card Reader (if present)
        if let Some((bdf, driver, pci_path)) = Self::find_sd_device() {
            let sd_bound = pci_path.join("driver").exists();
            let sd_runtime = if !sd_bound {
                "disabled".to_string()
            } else {
                fs::read_to_string(pci_path.join("power/runtime_status"))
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
                display_name: "SD Card Reader".to_string(),
                bdf,
                driver,
                runtime_status: sd_runtime,
                policy: Self::read_policy("sd", "auto_plug"),
                is_plugged: false,
                extra_info: sd_extra,
            });
        }

        // 3. Physical Wi-Fi (if present)
        if let Some((iface, bdf, driver, pci_path)) = Self::find_wifi_device() {
            let wifi_ps = Self::is_wifi_powersave_on();
            let wifi_runtime = fs::read_to_string(pci_path.join("power/runtime_status"))
                .map(|s| s.trim().to_string())
                .unwrap_or_else(|_| "active".to_string());
            let wifi_extra = if wifi_ps {
                "Wi-Fi PowerSave: On".to_string()
            } else {
                "Low-Ping Performance (No PS)".to_string()
            };

            devices.push(PcieDeviceStatus {
                id: "wifi".to_string(),
                display_name: format!("Wi-Fi ({})", iface),
                bdf,
                driver,
                runtime_status: wifi_runtime,
                policy: Self::read_policy("wifi", "auto_plug"),
                is_plugged: true,
                extra_info: wifi_extra,
            });
        }

        // 4. Discrete GPU (if present)
        let profile = crate::hardware::HardwareProber::get_or_probe();
        if profile.has_dgpu {
            let gpu_status = crate::gpu::GpuController::get_status();
            let gpu_extra = if gpu_status.is_d3cold {
                "D3cold 0.0W Sleep (Power Cut)".to_string()
            } else {
                format!("D0 Active ({:.1}W)", gpu_status.est_power_watts)
            };

            let bdf = profile.dgpu_pci_path.as_ref()
                .and_then(|p| Path::new(p).file_name())
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "PCIe Device".to_string());

            devices.push(PcieDeviceStatus {
                id: "gpu".to_string(),
                display_name: profile.dgpu_model.clone(),
                bdf,
                driver: profile.dgpu_vendor.clone(),
                runtime_status: if gpu_status.is_d3cold { "suspended".to_string() } else { "active".to_string() },
                policy: Self::read_policy("gpu", "auto_plug"),
                is_plugged: !gpu_status.is_d3cold,
                extra_info: gpu_extra,
            });
        }

        // 5. USB Host Controllers (if present)
        let ctrls = Self::find_usb_controllers();
        if !ctrls.is_empty() {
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

            let summary_bdf = if ctrls.len() == 1 {
                ctrls[0].0.clone()
            } else {
                format!("{} Controllers", ctrls.len())
            };

            devices.push(PcieDeviceStatus {
                id: "usb".to_string(),
                display_name: "USB Host Controllers & Hubs".to_string(),
                bdf: summary_bdf,
                driver: "xhci_hcd".to_string(),
                runtime_status: if ext_usb.is_empty() && (usb_ps || usb_policy == "disabled") { "suspended".to_string() } else { "active".to_string() },
                policy: usb_policy,
                is_plugged: !ext_usb.is_empty(),
                extra_info: usb_extra,
            });
        }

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
            if let Some((_, bdf, driver, pci_path)) = Self::find_eth_device() {
                let carrier = Self::get_eth_carrier();
                if carrier {
                    if !pci_path.join("driver").exists() {
                        let _ = fs::write(format!("/sys/bus/pci/drivers/{}/bind", driver), &bdf);
                    }
                    let _ = fs::write(pci_path.join("power/control"), "on");
                } else {
                    let _ = fs::write(pci_path.join("power/control"), "auto");
                }
            }
        }

        // 2. Wi-Fi Smart PowerSave
        let wifi_pol = Self::read_policy("wifi", "auto_plug");
        if wifi_pol == "auto_plug" {
            if let Some((iface, _, _, _)) = Self::find_wifi_device() {
                let target_ps = if is_ac { "off" } else { "on" };
                let _ = Command::new("iw").args(["dev", &iface, "set", "power_save", target_ps]).status();
            }
        }

        // 3. GPU Runtime Control
        let profile = crate::hardware::HardwareProber::get_or_probe();
        if profile.has_dgpu {
            let gpu_pol = Self::read_policy("gpu", "auto_plug");
            if gpu_pol == "auto_plug" {
                if let Some(ref p) = profile.dgpu_pci_path {
                    let _ = fs::write(Path::new(p).join("power/control"), "auto");
                }
            }
        }

        // 4. USB Autosuspend Sync
        let usb_pol = Self::read_policy("usb", "auto_plug");
        if usb_pol == "auto_plug" {
            let _ = Self::set_usb_policy("auto_plug");
        }

        Ok(())
    }
}
