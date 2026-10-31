use std::fs;
use std::process::Command;

pub struct DisplayController;

impl DisplayController {
    const OVERRIDE_PATH: &'static str = "/run/op-refresh-override";
    const RATE_PATH: &'static str = "/run/op-refresh-rate";
    const FALLBACK_OVERRIDE_PATH: &'static str = "/tmp/op-refresh-override";
    const FALLBACK_RATE_PATH: &'static str = "/tmp/op-refresh-rate";

    /// Read current refresh rate (e.g. "60", "40", or "unknown")
    pub fn get_refresh_rate() -> String {
        // Fast path: Check persisted rate file first (<1µs, zero CPU overhead)
        if let Ok(val) = fs::read_to_string(Self::RATE_PATH) {
            let t = val.trim();
            if t == "40" || t == "60" {
                return t.to_string();
            }
        }
        if let Ok(val) = fs::read_to_string(Self::FALLBACK_RATE_PATH) {
            let t = val.trim();
            if t == "40" || t == "60" {
                return t.to_string();
            }
        }

        // Slow fallback: Query kscreen-doctor only when cache file is absent
        if let Ok(output) = Command::new("kscreen-doctor").arg("-o").output() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            for line in stdout.lines() {
                if line.contains("1920x1080@") && line.contains('*') {
                    if line.contains("@40.00*") || line.contains("@40*") {
                        let _ = fs::write(Self::RATE_PATH, "40");
                        return "40".to_string();
                    } else if line.contains("@60.00*") || line.contains("@60*") {
                        let _ = fs::write(Self::RATE_PATH, "60");
                        return "60".to_string();
                    }
                }
            }
        }

        "60".to_string()
    }

    /// Read current override setting ("40", "60", or "auto")
    pub fn get_override_setting() -> String {
        if let Ok(val) = fs::read_to_string(Self::OVERRIDE_PATH) {
            let t = val.trim();
            if !t.is_empty() {
                return t.to_string();
            }
        }
        if let Ok(val) = fs::read_to_string(Self::FALLBACK_OVERRIDE_PATH) {
            let t = val.trim();
            if !t.is_empty() {
                return t.to_string();
            }
        }
        "auto".to_string()
    }

    /// Set display refresh rate: "40", "60", or "auto"
    pub fn set_refresh_rate(hz: &str) -> Result<(), String> {
        let (target_mode, effective_hz) = match hz {
            "40" => ("output.eDP-1.mode.1920x1080@40", "40"),
            "60" => ("output.eDP-1.mode.1920x1080@60", "60"),
            "auto" => {
                // If AC is plugged in, use 60; if on battery, use 40
                if crate::power::PowerController::is_ac_online() {
                    ("output.eDP-1.mode.1920x1080@60", "60")
                } else {
                    ("output.eDP-1.mode.1920x1080@40", "40")
                }
            }
            _ => return Err(format!("Unsupported refresh rate '{}'. Must be '40', '60', or 'auto'", hz)),
        };

        // Prepare kscreen-doctor execution with display environment
        let mut cmd = Command::new("kscreen-doctor");
        cmd.arg(target_mode);

        if std::env::var("WAYLAND_DISPLAY").is_err() {
            cmd.env("WAYLAND_DISPLAY", "wayland-0");
        }
        if std::env::var("XDG_RUNTIME_DIR").is_err() {
            cmd.env("XDG_RUNTIME_DIR", "/run/user/1000");
        }

        let status = cmd.status()
            .map_err(|e| format!("Failed to run kscreen-doctor: {}", e))?;

        if status.success() {
            // Persist state files so UI & CLI are in sync
            let _ = fs::write(Self::OVERRIDE_PATH, hz);
            let _ = fs::write(Self::RATE_PATH, effective_hz);
            let _ = fs::write(Self::FALLBACK_OVERRIDE_PATH, hz);
            let _ = fs::write(Self::FALLBACK_RATE_PATH, effective_hz);
            Ok(())
        } else {
            Err("kscreen-doctor returned non-zero exit code".to_string())
        }
    }
}
