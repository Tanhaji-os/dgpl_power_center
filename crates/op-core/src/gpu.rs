use std::fs;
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
    const RUNTIME_STATUS_PATH: &'static str = "/sys/bus/pci/devices/0000:01:00.0/power/runtime_status";

    /// Read raw PCIe runtime power status without waking the GPU
    pub fn get_runtime_status() -> String {
        fs::read_to_string(Self::RUNTIME_STATUS_PATH)
            .unwrap_or_else(|_| "unknown".to_string())
            .trim()
            .to_string()
    }

    /// Read full GPU status
    pub fn get_status() -> GpuStatus {
        let runtime_status = Self::get_runtime_status();
        let is_d3cold = runtime_status == "suspended";

        let est_power_watts = if is_d3cold {
            0.0
        } else {
            // Idle in D0 is ~4W - 8W
            5.0
        };

        let mut active_processes = Vec::new();
        if !is_d3cold {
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
        // Display servers are strictly immune
        // 1. Terminate Flatpak mission center root and process group
        let _ = Command::new("flatpak").args(["kill", "io.missioncenter.MissionCenter"]).status();
        let _ = Command::new("pkill").args(["-9", "-f", "missioncenter"]).status();

        // 2. Scan remaining processes on /dev/nvidia*
        let protected = ["kwin", "kwin_wayland", "Xorg", "Xwayland", "sddm", "systemd"];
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

        Ok(())
    }
}

