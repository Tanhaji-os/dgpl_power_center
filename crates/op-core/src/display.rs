use std::fs;
use std::path::Path;
use std::process::Command;

pub struct DisplayController;

impl DisplayController {
    const OVERRIDE_PATH: &'static str = "/run/op-refresh-override";
    const RATE_PATH: &'static str = "/run/op-refresh-rate";
    const USER_OVERRIDE_PATH: &'static str = "/run/user/1000/op-refresh-override";
    const USER_RATE_PATH: &'static str = "/run/user/1000/op-refresh-rate";
    const FALLBACK_OVERRIDE_PATH: &'static str = "/tmp/op-refresh-override";
    const FALLBACK_RATE_PATH: &'static str = "/tmp/op-refresh-rate";

    /// Configure environment variables for robust Wayland/X11 kscreen-doctor invocation
    pub fn configure_env(cmd: &mut Command) {
        // 1. Wayland display detection
        if let Ok(w) = std::env::var("WAYLAND_DISPLAY") {
            cmd.env("WAYLAND_DISPLAY", w);
        } else {
            let mut detected = "wayland-0".to_string();
            if let Ok(entries) = fs::read_dir("/run/user/1000") {
                for entry in entries.flatten() {
                    let name = entry.file_name();
                    let name_str = name.to_string_lossy();
                    if name_str.starts_with("wayland-") && !name_str.ends_with(".lock") {
                        detected = name_str.to_string();
                        break;
                    }
                }
            }
            cmd.env("WAYLAND_DISPLAY", detected);
        }

        // 2. X11 display detection fallback
        if Path::new("/tmp/.X11-unix/X1").exists() {
            cmd.env("DISPLAY", ":1");
        } else if let Ok(d) = std::env::var("DISPLAY") {
            cmd.env("DISPLAY", d);
        } else if Path::new("/tmp/.X11-unix/X0").exists() {
            cmd.env("DISPLAY", ":0");
        }

        // 3. User Runtime & DBus Session
        if let Ok(x) = std::env::var("XDG_RUNTIME_DIR") {
            cmd.env("XDG_RUNTIME_DIR", x);
        } else {
            cmd.env("XDG_RUNTIME_DIR", "/run/user/1000");
        }

        if let Ok(b) = std::env::var("DBUS_SESSION_BUS_ADDRESS") {
            cmd.env("DBUS_SESSION_BUS_ADDRESS", b);
        } else {
            cmd.env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/run/user/1000/bus");
        }

        // 4. Suppress Qt locale warnings
        cmd.env("LC_ALL", "C.UTF-8");
        cmd.env("LANG", "C.UTF-8");
    }

    /// Dynamically discover the primary embedded panel output name and mode IDs
    pub fn probe_panel_modes() -> (String, String, String) {
        let mut cmd = Command::new("kscreen-doctor");
        cmd.arg("-o");
        Self::configure_env(&mut cmd);

        let mut output_name = "eDP-1".to_string();
        let mut mode_60 = "1".to_string();
        let mut mode_40 = "2".to_string();

        if let Ok(output) = cmd.output() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            let mut in_panel = false;
            for line in stdout.lines() {
                if line.starts_with("Output:") {
                    let parts: Vec<&str> = line.split_whitespace().collect();
                    if parts.len() >= 3 && (parts[2].starts_with("eDP") || parts[2].starts_with("LVDS") || parts[2].starts_with("DSI") || line.contains("Panel")) {
                        output_name = parts[2].to_string();
                        in_panel = true;
                    } else {
                        in_panel = false;
                    }
                }
                if in_panel && line.contains("Modes:") {
                    for token in line.split_whitespace() {
                        if let Some((id_str, res_str)) = token.split_once(':') {
                            if res_str.contains("@60") {
                                mode_60 = id_str.to_string();
                            } else if res_str.contains("@40") {
                                mode_40 = id_str.to_string();
                            }
                        }
                    }
                }
            }
        }

        (output_name, mode_60, mode_40)
    }

    /// Read refresh rate: fast-path via cached runtime file (<10µs), auto-probes kscreen-doctor if missing
    pub fn get_refresh_rate() -> String {
        // Fast path: read user runtime cache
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

        // Cache missing: live probe via kscreen-doctor
        Self::query_live_hardware_rate()
    }

    /// Query live hardware refresh rate via kscreen-doctor (mode with asterisk *)
    pub fn query_live_hardware_rate() -> String {
        let mut cmd = Command::new("kscreen-doctor");
        cmd.arg("-o");
        Self::configure_env(&mut cmd);

        if let Ok(output) = cmd.output() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            for line in stdout.lines() {
                if (line.contains("eDP") || line.contains("1920x1080@") || line.contains("Panel")) && line.contains('*') {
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

        "60".to_string()
    }

    /// Read current override setting ("40", "60", or "auto")
    pub fn get_override_setting() -> String {
        if let Ok(val) = fs::read_to_string(Self::USER_OVERRIDE_PATH) {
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
        if let Ok(val) = fs::read_to_string(Self::OVERRIDE_PATH) {
            let t = val.trim();
            if !t.is_empty() {
                return t.to_string();
            }
        }
        "auto".to_string()
    }

    /// Set display refresh rate: "40", "60", or "auto"
    /// Uses dynamic panel mode discovery with fallback for KDE Plasma Wayland
    pub fn set_refresh_rate(hz: &str) -> Result<(), String> {
        let (output_name, mode_60_id, mode_40_id) = Self::probe_panel_modes();

        let (mode_id, effective_hz) = match hz {
            "40" => (mode_40_id, "40"),
            "60" => (mode_60_id, "60"),
            "auto" => {
                if crate::power::PowerController::is_ac_online() {
                    (mode_60_id, "60")
                } else {
                    (mode_40_id, "40")
                }
            }
            _ => return Err(format!("Unsupported refresh rate '{}'. Must be '40', '60', or 'auto'", hz)),
        };

        // Primary attempt: using probed output name
        let mut cmd = Command::new("kscreen-doctor");
        cmd.arg(format!("output.{}.mode.{}", output_name, mode_id));
        Self::configure_env(&mut cmd);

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
            // Fallback attempt: using numeric output ID 1
            let mut cmd2 = Command::new("kscreen-doctor");
            cmd2.arg(format!("output.1.mode.{}", mode_id));
            Self::configure_env(&mut cmd2);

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
