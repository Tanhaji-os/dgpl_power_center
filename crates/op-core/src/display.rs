use std::process::Command;

pub struct DisplayController;

impl DisplayController {
    /// Read current refresh rate (e.g. "60", "40", or "unknown")
    pub fn get_refresh_rate() -> String {
        if let Ok(output) = Command::new("kscreen-doctor").arg("-o").output() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            for line in stdout.lines() {
                if line.contains("1920x1080@") && line.contains('*') {
                    if line.contains("@40.00*") || line.contains("@40*") {
                        return "40".to_string();
                    } else if line.contains("@60.00*") || line.contains("@60*") {
                        return "60".to_string();
                    }
                }
            }
        }
        "60".to_string()
    }

    /// Set display refresh rate: "40", "60", or "auto"
    pub fn set_refresh_rate(hz: &str) -> Result<(), String> {
        let target_mode = match hz {
            "40" => "output.eDP-1.mode.1920x1080@40",
            "60" => "output.eDP-1.mode.1920x1080@60",
            "auto" => {
                // If AC is plugged in, use 60; if on battery, use 40
                if crate::power::PowerController::is_ac_online() {
                    "output.eDP-1.mode.1920x1080@60"
                } else {
                    "output.eDP-1.mode.1920x1080@40"
                }
            }
            _ => return Err(format!("Unsupported refresh rate '{}'. Must be '40', '60', or 'auto'", hz)),
        };

        let status = Command::new("kscreen-doctor")
            .arg(target_mode)
            .status()
            .map_err(|e| format!("Failed to run kscreen-doctor: {}", e))?;

        if status.success() {
            Ok(())
        } else {
            Err("kscreen-doctor returned non-zero exit code".to_string())
        }
    }
}
