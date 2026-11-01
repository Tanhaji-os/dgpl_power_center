// crates/op-core/src/sensors.rs
// Hardware Privacy, Sensor Shield & Peripheral Management
// Controls Microphone, Camera (uvcvideo), Geolocation & Bluetooth

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use std::process::Command;

pub const SENSOR_POLICY_DIR: &str = "/run/user/1000";
pub const PERM_SENSOR_POLICY_DIR: &str = "/home/vikas/.config/op/policies";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SensorStatus {
    pub mic_muted: bool,
    pub mic_policy: String,        // "disabled" (muted), "enabled" (active), "auto"
    pub camera_killed: bool,
    pub camera_policy: String,     // "disabled" (killed/unbound), "enabled" (active)
    pub location_blocked: bool,
    pub location_policy: String,   // "disabled", "enabled", "auto"
    pub bluetooth_off: bool,
    pub bluetooth_policy: String,  // "disabled" (off), "enabled" (on), "auto"
}

pub struct SensorController;

impl SensorController {
    // ==========================================
    // Policy Persistence Helpers (2-Tier: tmpfs + ~/.config/op)
    // ==========================================
    pub fn read_policy(name: &str, default_val: &str) -> String {
        let runtime_path = format!("{}/op-policy-{}", SENSOR_POLICY_DIR, name);
        if let Ok(s) = fs::read_to_string(&runtime_path) {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
        let perm_path = format!("{}/op-policy-{}", PERM_SENSOR_POLICY_DIR, name);
        if let Ok(s) = fs::read_to_string(&perm_path) {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
        default_val.to_string()
    }

    pub fn write_policy(name: &str, val: &str) {
        let _ = fs::create_dir_all(SENSOR_POLICY_DIR);
        let _ = fs::write(format!("{}/op-policy-{}", SENSOR_POLICY_DIR, name), val);

        let _ = fs::create_dir_all(PERM_SENSOR_POLICY_DIR);
        let _ = fs::write(format!("{}/op-policy-{}", PERM_SENSOR_POLICY_DIR, name), val);
    }

    pub fn enforce_saved_policies() -> Result<(), String> {
        let mic_pol = Self::read_policy("mic", "enabled");
        let _ = Self::set_mic_policy(&mic_pol);

        let cam_pol = Self::read_policy("camera", "enabled");
        let _ = Self::set_camera_policy(&cam_pol);

        let loc_pol = Self::read_policy("location", "disabled");
        let _ = Self::set_location_policy(&loc_pol);

        let bt_pol = Self::read_policy("bluetooth", "disabled");
        let _ = Self::set_bluetooth_policy(&bt_pol);

        Ok(())
    }

    // ==========================================
    // Microphone Hardware Control (PipeWire / ALSA)
    // ==========================================
    pub fn is_mic_muted() -> bool {
        let output = Command::new("wpctl")
            .args(["get-volume", "@DEFAULT_AUDIO_SOURCE@"])
            .output();

        if let Ok(out) = output {
            let s = String::from_utf8_lossy(&out.stdout);
            return s.contains("[MUTED]");
        }
        false
    }

    pub fn set_mic_mute_hardware(mute: bool) -> Result<(), String> {
        let arg = if mute { "1" } else { "0" };
        let status = Command::new("wpctl")
            .args(["set-mute", "@DEFAULT_AUDIO_SOURCE@", arg])
            .status();

        match status {
            Ok(s) if s.success() => Ok(()),
            Ok(s) => Err(format!("wpctl exited with code {:?}", s.code())),
            Err(e) => Err(format!("Failed to execute wpctl: {}", e)),
        }
    }

    pub fn set_mic_policy(policy: &str) -> Result<(), String> {
        match policy {
            "disabled" | "mute" | "muted" => {
                Self::write_policy("mic", "disabled");
                Self::set_mic_mute_hardware(true)
            }
            "enabled" | "unmute" | "active" => {
                Self::write_policy("mic", "enabled");
                Self::set_mic_mute_hardware(false)
            }
            "auto" => {
                Self::write_policy("mic", "auto");
                let is_ac = crate::power::PowerController::is_ac_online();
                Self::set_mic_mute_hardware(!is_ac)
            }
            _ => Err("Invalid mic policy. Use 'disabled', 'enabled', or 'auto'".to_string()),
        }
    }

    // ==========================================
    // Camera Driver Unbind / Physical Kill
    // ==========================================
    pub fn is_camera_killed() -> bool {
        // If /dev/video0 does not exist, camera is killed
        !Path::new("/dev/video0").exists()
    }

    pub fn set_camera_hardware_kill(kill: bool) -> Result<(), String> {
        let unbind_path = "/sys/bus/usb/drivers/uvcvideo/unbind";
        let bind_path = "/sys/bus/usb/drivers/uvcvideo/bind";

        if kill {
            // Unbind camera USB interfaces
            let _ = fs::write(unbind_path, "1-3:1.0");
            let _ = fs::write(unbind_path, "1-3:1.1");
            Ok(())
        } else {
            // Rebind camera USB interfaces
            let _ = fs::write(bind_path, "1-3:1.0");
            let _ = fs::write(bind_path, "1-3:1.1");
            Ok(())
        }
    }

    pub fn set_camera_policy(policy: &str) -> Result<(), String> {
        match policy {
            "disabled" | "kill" | "killed" => {
                Self::write_policy("camera", "disabled");
                Self::set_camera_hardware_kill(true)
            }
            "enabled" | "active" => {
                Self::write_policy("camera", "enabled");
                Self::set_camera_hardware_kill(false)
            }
            "auto" => {
                Self::write_policy("camera", "auto");
                let is_ac = crate::power::PowerController::is_ac_online();
                Self::set_camera_hardware_kill(!is_ac)
            }
            _ => Err("Invalid camera policy. Use 'disabled', 'enabled', or 'auto'".to_string()),
        }
    }

    // ==========================================
    // Location / Geolocation Control
    // ==========================================
    pub fn is_location_blocked() -> bool {
        let policy = Self::read_policy("location", "disabled");
        policy == "disabled"
    }

    pub fn set_location_policy(policy: &str) -> Result<(), String> {
        match policy {
            "disabled" | "block" => {
                Self::write_policy("location", "disabled");
                let _ = Command::new("sudo").args(["-n", "systemctl", "stop", "geoclue.service"]).status();
                Ok(())
            }
            "enabled" | "allow" | "active" => {
                Self::write_policy("location", "enabled");
                let _ = Command::new("sudo").args(["-n", "systemctl", "start", "geoclue.service"]).status();
                Ok(())
            }
            "auto" => {
                Self::write_policy("location", "auto");
                let is_ac = crate::power::PowerController::is_ac_online();
                let cmd = if is_ac { "start" } else { "stop" };
                let _ = Command::new("sudo").args(["-n", "systemctl", cmd, "geoclue.service"]).status();
                Ok(())
            }
            _ => Err("Invalid location policy. Use 'disabled', 'enabled', or 'auto'".to_string()),
        }
    }

    // ==========================================
    // Bluetooth Radio Control
    // ==========================================
    pub fn is_bluetooth_off() -> bool {
        if let Ok(output) = Command::new("rfkill").args(["list", "bluetooth"]).output() {
            let s = String::from_utf8_lossy(&output.stdout);
            return s.contains("Soft blocked: yes") || s.contains("Hard blocked: yes");
        }
        false
    }

    pub fn set_bluetooth_hardware(off: bool) -> Result<(), String> {
        let cmd = if off { "block" } else { "unblock" };
        let status = Command::new("rfkill").args([cmd, "bluetooth"]).status();
        match status {
            Ok(s) if s.success() => Ok(()),
            Ok(s) => Err(format!("rfkill exited with code {:?}", s.code())),
            Err(e) => Err(format!("Failed to execute rfkill: {}", e)),
        }
    }

    pub fn set_bluetooth_policy(policy: &str) -> Result<(), String> {
        match policy {
            "disabled" | "off" => {
                Self::write_policy("bluetooth", "disabled");
                Self::set_bluetooth_hardware(true)
            }
            "enabled" | "on" => {
                Self::write_policy("bluetooth", "enabled");
                Self::set_bluetooth_hardware(false)
            }
            "auto" => {
                Self::write_policy("bluetooth", "auto");
                let is_ac = crate::power::PowerController::is_ac_online();
                // On battery: turn off bluetooth if no active connected device
                Self::set_bluetooth_hardware(!is_ac)
            }
            _ => Err("Invalid bluetooth policy. Use 'disabled', 'enabled', or 'auto'".to_string()),
        }
    }

    // ==========================================
    // Aggregator Status
    // ==========================================
    pub fn get_status() -> SensorStatus {
        SensorStatus {
            mic_muted: Self::is_mic_muted(),
            mic_policy: Self::read_policy("mic", "enabled"),
            camera_killed: Self::is_camera_killed(),
            camera_policy: Self::read_policy("camera", "enabled"),
            location_blocked: Self::is_location_blocked(),
            location_policy: Self::read_policy("location", "disabled"),
            bluetooth_off: Self::is_bluetooth_off(),
            bluetooth_policy: Self::read_policy("bluetooth", "disabled"),
        }
    }

    // ==========================================
    // Power State Synchronization (AC vs Battery)
    // ==========================================
    pub fn sync_sensors_with_power(is_ac: bool) -> Result<(), String> {
        let mic_pol = Self::read_policy("mic", "enabled");
        if mic_pol == "auto" {
            let _ = Self::set_mic_mute_hardware(!is_ac);
        }

        let cam_pol = Self::read_policy("camera", "enabled");
        if cam_pol == "auto" {
            let _ = Self::set_camera_hardware_kill(!is_ac);
        }

        let loc_pol = Self::read_policy("location", "disabled");
        if loc_pol == "auto" {
            let _ = Self::set_location_policy(if is_ac { "enabled" } else { "disabled" });
        }

        let bt_pol = Self::read_policy("bluetooth", "disabled");
        if bt_pol == "auto" {
            let _ = Self::set_bluetooth_hardware(!is_ac);
        }

        Ok(())
    }
}
