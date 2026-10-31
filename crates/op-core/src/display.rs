use std::fs;
use std::process::Command;

pub struct DisplayController;

impl DisplayController {
    const OVERRIDE_PATH: &'static str = "/run/op-refresh-override";
    const RATE_PATH: &'static str = "/run/op-refresh-rate";
    const USER_OVERRIDE_PATH: &'static str = "/run/user/1000/op-refresh-override";
    const USER_RATE_PATH: &'static str = "/run/user/1000/op-refresh-rate";
    const FALLBACK_OVERRIDE_PATH: &'static str = "/tmp/op-refresh-override";
    const FALLBACK_RATE_PATH: &'static str = "/tmp/op-refresh-rate";

    /// Query live hardware refresh rate via kscreen-doctor (mode with asterisk *)
    pub fn get_refresh_rate() -> String {
        let mut cmd = Command::new("kscreen-doctor");
        cmd.arg("-o");

        if let Ok(w) = std::env::var("WAYLAND_DISPLAY") {
            cmd.env("WAYLAND_DISPLAY", w);
        } else {
            cmd.env("WAYLAND_DISPLAY", "wayland-0");
        }
        if let Ok(x) = std::env::var("XDG_RUNTIME_DIR") {
            cmd.env("XDG_RUNTIME_DIR", x);
        } else {
            cmd.env("XDG_RUNTIME_DIR", "/run/user/1000");
        }

        if let Ok(output) = cmd.output() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            for line in stdout.lines() {
                if line.contains("1920x1080@") && line.contains('*') {
                    if line.contains("@40.00*") || line.contains("@40*") {
                        let _ = fs::write(Self::USER_RATE_PATH, "40");
                        let _ = fs::write(Self::FALLBACK_RATE_PATH, "40");
                        let _ = fs::write(Self::RATE_PATH, "40");
                        return "40".to_string();
                    } else if line.contains("@60.00*") || line.contains("@60*") {
                        let _ = fs::write(Self::USER_RATE_PATH, "60");
                        let _ = fs::write(Self::FALLBACK_RATE_PATH, "60");
                        let _ = fs::write(Self::RATE_PATH, "60");
                        return "60".to_string();
                    }
                }
            }
        }

        // Fast fallback to cached rate if kscreen-doctor is unavailable
        if let Ok(val) = fs::read_to_string(Self::USER_RATE_PATH) {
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
        if let Ok(val) = fs::read_to_string(Self::RATE_PATH) {
            let t = val.trim();
            if t == "40" || t == "60" {
                return t.to_string();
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
    /// Uses exact mode indices (1 = 60Hz, 2 = 40Hz) for KDE Plasma Wayland
    pub fn set_refresh_rate(hz: &str) -> Result<(), String> {
        let (mode_id, effective_hz) = match hz {
            "40" => ("2", "40"),
            "60" => ("1", "60"),
            "auto" => {
                if crate::power::PowerController::is_ac_online() {
                    ("1", "60")
                } else {
                    ("2", "40")
                }
            }
            _ => return Err(format!("Unsupported refresh rate '{}'. Must be '40', '60', or 'auto'", hz)),
        };

        let mut cmd = Command::new("kscreen-doctor");
        cmd.arg(format!("output.eDP-1.mode.{}", mode_id));

        if let Ok(w) = std::env::var("WAYLAND_DISPLAY") {
            cmd.env("WAYLAND_DISPLAY", w);
        } else {
            cmd.env("WAYLAND_DISPLAY", "wayland-0");
        }
        if let Ok(x) = std::env::var("XDG_RUNTIME_DIR") {
            cmd.env("XDG_RUNTIME_DIR", x);
        } else {
            cmd.env("XDG_RUNTIME_DIR", "/run/user/1000");
        }

        let status = cmd.status().map_err(|e| format!("Failed to run kscreen-doctor: {}", e))?;

        if status.success() {
            let _ = fs::write(Self::USER_OVERRIDE_PATH, hz);
            let _ = fs::write(Self::USER_RATE_PATH, effective_hz);
            let _ = fs::write(Self::FALLBACK_OVERRIDE_PATH, hz);
            let _ = fs::write(Self::FALLBACK_RATE_PATH, effective_hz);
            let _ = fs::write(Self::OVERRIDE_PATH, hz);
            let _ = fs::write(Self::RATE_PATH, effective_hz);
            Ok(())
        } else {
            // Fallback attempt using numeric output ID
            let mut cmd2 = Command::new("kscreen-doctor");
            cmd2.arg(format!("output.1.mode.{}", mode_id));
            if let Ok(w) = std::env::var("WAYLAND_DISPLAY") {
                cmd2.env("WAYLAND_DISPLAY", w);
            } else {
                cmd2.env("WAYLAND_DISPLAY", "wayland-0");
            }
            if let Ok(x) = std::env::var("XDG_RUNTIME_DIR") {
                cmd2.env("XDG_RUNTIME_DIR", x);
            } else {
                cmd2.env("XDG_RUNTIME_DIR", "/run/user/1000");
            }
            let s2 = cmd2.status().map_err(|e| format!("Failed to run kscreen-doctor fallback: {}", e))?;
            if s2.success() {
                let _ = fs::write(Self::USER_OVERRIDE_PATH, hz);
                let _ = fs::write(Self::USER_RATE_PATH, effective_hz);
                let _ = fs::write(Self::FALLBACK_OVERRIDE_PATH, hz);
                let _ = fs::write(Self::FALLBACK_RATE_PATH, effective_hz);
                let _ = fs::write(Self::OVERRIDE_PATH, hz);
                let _ = fs::write(Self::RATE_PATH, effective_hz);
                Ok(())
            } else {
                Err("kscreen-doctor returned non-zero exit code".to_string())
            }
        }
    }
}
