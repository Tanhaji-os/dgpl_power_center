use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub struct DisplayController;

impl DisplayController {
    /// Return all candidate paths for refresh rate override file
    pub fn override_paths() -> Vec<PathBuf> {
        let mut paths = Vec::new();
        let rt = crate::get_runtime_dir();
        paths.push(rt.join("op-refresh-override"));
        paths.push(PathBuf::from("/run/op-refresh-override"));
        paths.push(PathBuf::from("/tmp/op-refresh-override"));
        paths
    }

    /// Return all candidate paths for active refresh rate state file
    pub fn rate_paths() -> Vec<PathBuf> {
        let mut paths = Vec::new();
        let rt = crate::get_runtime_dir();
        paths.push(rt.join("op-refresh-rate"));
        paths.push(PathBuf::from("/run/op-refresh-rate"));
        paths.push(PathBuf::from("/tmp/op-refresh-rate"));
        paths
    }

    /// Configure environment variables for robust Wayland/X11 display commands
    pub fn configure_env(cmd: &mut Command) {
        let rt = crate::get_runtime_dir();

        // 1. Wayland display detection
        if let Ok(w) = std::env::var("WAYLAND_DISPLAY") {
            cmd.env("WAYLAND_DISPLAY", w);
        } else {
            let mut detected = "wayland-0".to_string();
            if let Ok(entries) = fs::read_dir(&rt) {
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
            cmd.env("XDG_RUNTIME_DIR", &rt);
        }

        if let Ok(b) = std::env::var("DBUS_SESSION_BUS_ADDRESS") {
            cmd.env("DBUS_SESSION_BUS_ADDRESS", b);
        } else {
            let bus = rt.join("bus");
            if bus.exists() {
                cmd.env("DBUS_SESSION_BUS_ADDRESS", format!("unix:path={}", bus.display()));
            }
        }

        // 4. Suppress Qt/DE locale warnings
        cmd.env("LC_ALL", "C.UTF-8");
        cmd.env("LANG", "C.UTF-8");
    }

    /// Dynamically discover the primary embedded panel output name, mode IDs, and native resolution
    pub fn probe_panel_modes() -> (String, String, String, String) {
        let profile = crate::hardware::HardwareProber::get_or_probe();
        let mut output_name = "eDP-1".to_string();
        let mut mode_max = "1".to_string();
        let mut mode_min = "2".to_string();
        let mut resolution = "1920x1080".to_string();

        let max_hz = profile.max_refresh_hz;
        let min_hz = profile.min_refresh_hz;

        // 1. Try kscreen-doctor (KDE Plasma)
        let mut cmd = Command::new("kscreen-doctor");
        cmd.arg("-o");
        Self::configure_env(&mut cmd);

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
                    let mut found_native = false;
                    for token in line.split_whitespace() {
                        if let Some((id_str, res_str)) = token.split_once(':') {
                            if let Some(at_pos) = res_str.find('@') {
                                let res = &res_str[..at_pos];
                                if !found_native {
                                    resolution = res.to_string();
                                    found_native = true;
                                }
                                // Only match refresh rate on native panel resolution
                                if res == resolution {
                                    let after_at = &res_str[at_pos + 1..];
                                    let clean_hz: String = after_at.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
                                    if let Ok(hz_f) = clean_hz.parse::<f32>() {
                                        let r_hz = hz_f.round() as u32;
                                        if r_hz == max_hz {
                                            mode_max = id_str.to_string();
                                        }
                                        if r_hz == min_hz {
                                            mode_min = id_str.to_string();
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if !output_name.is_empty() && (!mode_max.is_empty() || !mode_min.is_empty()) {
                return (output_name, mode_max, mode_min, resolution);
            }
        }

        // 2. Try xrandr fallback (X11 / XWayland)
        let mut x_cmd = Command::new("xrandr");
        Self::configure_env(&mut x_cmd);
        if let Ok(out) = x_cmd.output() {
            let stdout = String::from_utf8_lossy(&out.stdout);
            for line in stdout.lines() {
                if line.contains(" connected primary") || line.contains(" connected") {
                    let parts: Vec<&str> = line.split_whitespace().collect();
                    if !parts.is_empty() {
                        output_name = parts[0].to_string();
                        break;
                    }
                }
            }
        }

        (output_name, mode_max, mode_min, resolution)
    }

    /// Read refresh rate: fast-path via cached runtime file (<10µs), auto-probes kscreen-doctor if missing
    pub fn get_refresh_rate() -> String {
        for path in Self::rate_paths() {
            if let Ok(val) = fs::read_to_string(&path) {
                let t = val.trim();
                if !t.is_empty() && t.chars().all(|c| c.is_ascii_digit()) {
                    return t.to_string();
                }
            }
        }

        // Cache missing: live probe
        Self::query_live_hardware_rate()
    }

    /// Query live hardware refresh rate via kscreen-doctor, drm, or xrandr
    pub fn query_live_hardware_rate() -> String {
        let mut cmd = Command::new("kscreen-doctor");
        cmd.arg("-o");
        Self::configure_env(&mut cmd);

        if let Ok(output) = cmd.output() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            for line in stdout.lines() {
                if line.contains('*') && line.contains('@') {
                    if let Some(at_pos) = line.find('@') {
                        let after_at = &line[at_pos + 1..];
                        let clean_num: String = after_at
                            .chars()
                            .take_while(|c| c.is_ascii_digit() || *c == '.')
                            .collect();
                        if let Ok(hz_f) = clean_num.parse::<f32>() {
                            let rounded = hz_f.round() as u32;
                            if (30..=480).contains(&rounded) {
                                let rate_str = rounded.to_string();
                                for p in Self::rate_paths() {
                                    let _ = fs::write(p, &rate_str);
                                }
                                return rate_str;
                            }
                        }
                    }
                }
            }
        }

        // Default to hardware profile min/max or 60Hz
        let profile = crate::hardware::HardwareProber::get_or_probe();
        let fallback = profile.min_refresh_hz.to_string();
        for p in Self::rate_paths() {
            let _ = fs::write(p, &fallback);
        }
        fallback
    }

    /// Read current override setting (e.g. "40", "60", "144", or "auto")
    pub fn get_override_setting() -> String {
        for path in Self::override_paths() {
            if let Ok(val) = fs::read_to_string(&path) {
                let t = val.trim();
                if !t.is_empty() {
                    return t.to_string();
                }
            }
        }
        "auto".to_string()
    }

    /// Set display refresh rate: arbitrary rate string (e.g. "40", "60", "144") or "auto"
    /// Uses dynamic panel mode discovery with fallback across desktop environments
    pub fn set_refresh_rate(hz: &str) -> Result<(), String> {
        let profile = crate::hardware::HardwareProber::get_or_probe();
        let (output_name, mode_max_id, mode_min_id, native_res) = Self::probe_panel_modes();

        let (target_hz_str, mode_id) = if hz == "auto" {
            let is_ac = crate::power::PowerController::is_ac_online();
            if is_ac {
                (profile.max_refresh_hz.to_string(), mode_max_id)
            } else {
                (profile.min_refresh_hz.to_string(), mode_min_id)
            }
        } else if let Ok(parsed_hz) = hz.parse::<u32>() {
            if !profile.supported_refresh_rates.contains(&parsed_hz) {
                return Err(format!(
                    "Unsupported refresh rate '{}Hz'. Available panel rates: {:?}",
                    parsed_hz, profile.supported_refresh_rates
                ));
            }
            if parsed_hz == profile.min_refresh_hz {
                (profile.min_refresh_hz.to_string(), mode_min_id)
            } else {
                (parsed_hz.to_string(), mode_max_id)
            }
        } else {
            return Err(format!("Invalid refresh rate '{}'. Must be a supported numeric rate or 'auto'", hz));
        };

        let effective_hz = target_hz_str;

        let persist_state = || {
            for p in Self::override_paths() {
                let _ = fs::write(p, hz);
            }
            for p in Self::rate_paths() {
                let _ = fs::write(p, &effective_hz);
            }
        };

        // If screen cannot switch rates (fixed panel or single mode), persist and succeed without error
        if !profile.can_switch_hz {
            persist_state();
            return Ok(());
        }

        // 1. Try kscreen-doctor (KDE Plasma)
        let mut cmd = Command::new("kscreen-doctor");
        cmd.arg(format!("output.{}.mode.{}", output_name, mode_id));
        Self::configure_env(&mut cmd);

        if let Ok(status) = cmd.status() {
            if status.success() {
                persist_state();
                return Ok(());
            }
            // Fallback attempt: numeric output ID 1
            let mut cmd2 = Command::new("kscreen-doctor");
            cmd2.arg(format!("output.1.mode.{}", mode_id));
            Self::configure_env(&mut cmd2);
            if let Ok(s2) = cmd2.status() {
                if s2.success() {
                    persist_state();
                    return Ok(());
                }
            }
        }

        // 2. Try wlr-randr (wlroots / Hyprland / Sway)
        let mut wlr_cmd = Command::new("wlr-randr");
        Self::configure_env(&mut wlr_cmd);
        wlr_cmd.args(["--output", &output_name, "--custom-mode", &format!("{}@{}Hz", native_res, effective_hz)]);
        if let Ok(s) = wlr_cmd.status() {
            if s.success() {
                persist_state();
                return Ok(());
            }
        }

        // 3. Try xrandr (X11)
        let mut x_cmd = Command::new("xrandr");
        Self::configure_env(&mut x_cmd);
        x_cmd.args(["--output", &output_name, "-r", &effective_hz]);
        if let Ok(s) = x_cmd.status() {
            if s.success() {
                persist_state();
                return Ok(());
            }
        }

        // On headless systems, VMs, or unsupported DEs, persist the intended state without hard crash
        persist_state();
        Ok(())
    }
}
