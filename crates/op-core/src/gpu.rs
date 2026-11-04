use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuStatus {
    pub runtime_status: String,
    pub is_d3cold: bool,
    pub est_power_watts: f32,
    pub active_processes: Vec<String>,
}

pub struct GpuController;

impl GpuController {
    /// Discover NVIDIA discrete GPU PCI device directory dynamically
    pub fn find_nvidia_pci_dir() -> PathBuf {
        let default_path = PathBuf::from("/sys/bus/pci/devices/0000:01:00.0");
        if default_path.exists() {
            return default_path;
        }

        let pci_dir = Path::new("/sys/bus/pci/devices");
        if let Ok(entries) = fs::read_dir(pci_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if let Ok(v) = fs::read_to_string(p.join("vendor")) {
                    if v.trim().eq_ignore_ascii_case("0x10de") {
                        if let Ok(c) = fs::read_to_string(p.join("class")) {
                            if c.trim().starts_with("0x03") {
                                return p;
                            }
                        }
                    }
                }
            }
        }
        default_path
    }

    /// Discover NVIDIA discrete GPU High Definition Audio PCI device directory dynamically
    pub fn find_nvidia_audio_pci_dir() -> PathBuf {
        let default_path = PathBuf::from("/sys/bus/pci/devices/0000:01:00.1");
        if default_path.exists() {
            return default_path;
        }

        let pci_dir = Path::new("/sys/bus/pci/devices");
        if let Ok(entries) = fs::read_dir(pci_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if let Ok(v) = fs::read_to_string(p.join("vendor")) {
                    if v.trim().eq_ignore_ascii_case("0x10de") {
                        if let Ok(c) = fs::read_to_string(p.join("class")) {
                            if c.trim().starts_with("0x0403") {
                                return p;
                            }
                        }
                    }
                }
            }
        }
        default_path
    }

    /// Check if a discrete GPU is physically present on the PCI bus
    pub fn is_device_present() -> bool {
        let profile = crate::hardware::HardwareProber::get_or_probe();
        if !profile.has_dgpu {
            return false;
        }
        if let Some(ref pci_path) = profile.dgpu_pci_path {
            Path::new(pci_path).exists()
        } else {
            Self::find_nvidia_pci_dir().exists()
        }
    }

    /// Read raw PCIe runtime power status without waking the GPU
    pub fn get_runtime_status() -> String {
        let profile = crate::hardware::HardwareProber::get_or_probe();
        if !profile.has_dgpu {
            return "iGPU Only".to_string();
        }

        let pci_dir = profile.dgpu_pci_path
            .map(PathBuf::from)
            .unwrap_or_else(Self::find_nvidia_pci_dir);

        if !pci_dir.exists() {
            return "offline".to_string();
        }
        fs::read_to_string(pci_dir.join("power/runtime_status"))
            .unwrap_or_else(|_| "unknown".to_string())
            .trim()
            .to_string()
    }

    /// Read raw PCIe audio runtime power status without waking the GPU
    pub fn get_audio_runtime_status() -> String {
        let profile = crate::hardware::HardwareProber::get_or_probe();
        if !profile.has_dgpu {
            return "offline".to_string();
        }

        let pci_dir = Self::find_nvidia_audio_pci_dir();
        if !pci_dir.exists() {
            return "offline".to_string();
        }
        fs::read_to_string(pci_dir.join("power/runtime_status"))
            .unwrap_or_else(|_| "unknown".to_string())
            .trim()
            .to_string()
    }

    /// Read full GPU status
    pub fn get_status() -> GpuStatus {
        let profile = crate::hardware::HardwareProber::get_or_probe();
        if !profile.has_dgpu {
            return GpuStatus {
                runtime_status: "iGPU Only (0.0W)".to_string(),
                is_d3cold: true,
                est_power_watts: 0.0,
                active_processes: Vec::new(),
            };
        }

        let runtime_status = Self::get_runtime_status();
        let audio_status = Self::get_audio_runtime_status();
        let is_d3cold = (runtime_status == "suspended" || runtime_status == "offline")
            && (audio_status == "suspended" || audio_status == "offline" || audio_status == "unknown" || audio_status == "unsupported");

        let est_power_watts = if is_d3cold {
            0.0
        } else {
            // Idle in D0 is ~4W - 8W
            5.0
        };

        let mut active_processes = Vec::new();
        if !is_d3cold && profile.dgpu_vendor == "nvidia" {
            // Scan /proc or fuser on /dev/nvidia* safely
            if let Ok(output) = Command::new("fuser").args(["/dev/nvidia0", "/dev/nvidiactl"]).output() {
                let stdout = String::from_utf8_lossy(&output.stdout);
                for pid_str in stdout.split_whitespace() {
                    let pid = pid_str.trim();
                    if let Ok(comm) = fs::read_to_string(format!("/proc/{}/comm", pid)) {
                        active_processes.push(format!("{} (PID {})", comm.trim(), pid));
                    }
                }
            }
        }

        GpuStatus {
            runtime_status,
            is_d3cold,
            est_power_watts,
            active_processes,
        }
    }

    /// Safely terminate applications holding the discrete GPU to allow D3cold sleep
    pub fn clean_sleep() -> Result<(), String> {
        let profile = crate::hardware::HardwareProber::get_or_probe();
        if !profile.has_dgpu {
            return Ok(());
        }

        let vga_dir = profile.dgpu_pci_path
            .map(PathBuf::from)
            .unwrap_or_else(Self::find_nvidia_pci_dir);
        let audio_dir = Self::find_nvidia_audio_pci_dir();

        let _ = fs::write(vga_dir.join("power/control"), "auto");
        if audio_dir.exists() {
            let _ = fs::write(audio_dir.join("power/control"), "auto");
        }

        // Display servers and system daemons are strictly immune
        // 1. Terminate Flatpak mission center root and process group
        let _ = Command::new("flatpak").args(["kill", "io.missioncenter.MissionCenter"]).status();
        let _ = Command::new("pkill").args(["-9", "-f", "missioncenter"]).status();

        // 2. Scan remaining processes on /dev/nvidia* only if vendor is nvidia
        if profile.dgpu_vendor == "nvidia" {
            let protected = [
                "kwin", "kwin_wayland", "Xorg", "Xwayland", "sddm", "systemd",
                "dbus-broker", "dbus-daemon", "plasmashell", "antigravity", "antigravity-ide"
            ];

            if let Ok(output) = Command::new("fuser").args(["/dev/nvidia0", "/dev/nvidiactl"]).output() {
                let stdout = String::from_utf8_lossy(&output.stdout);
                for pid_str in stdout.split_whitespace() {
                    let pid = pid_str.trim();
                    if let Ok(comm) = fs::read_to_string(format!("/proc/{}/comm", pid)) {
                        let comm_clean = comm.trim();
                        if protected.contains(&comm_clean) {
                            continue;
                        }
                        let _ = Command::new("kill").args(["-15", pid]).status();
                    }
                }
            }
        }

        // Re-affirm auto after terminating blocking processes
        let _ = fs::write(vga_dir.join("power/control"), "auto");
        if audio_dir.exists() {
            let _ = fs::write(audio_dir.join("power/control"), "auto");
        }

        Ok(())
    }
}
