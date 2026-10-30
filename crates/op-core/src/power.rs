use std::fs;
use std::path::Path;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy)]
pub struct DialConfig {
    pub level: u8,
    pub name: &'static str,
    pub freq_khz: u32,
    pub epp: &'static str,
    pub display_hz: &'static str,
    pub est_watts: &'static str,
}

pub const DIAL_CONFIGS: [DialConfig; 10] = [
    DialConfig { level: 1, name: "Ultra-Eco", freq_khz: 1500000, epp: "power", display_hz: "40", est_watts: "< 3.0W" },
    DialConfig { level: 2, name: "Deep Eco", freq_khz: 1800000, epp: "power", display_hz: "40", est_watts: "~ 3.5W" },
    DialConfig { level: 3, name: "Smooth Battery", freq_khz: 2200000, epp: "power", display_hz: "40", est_watts: "~ 4.0W" },
    DialConfig { level: 4, name: "Balanced Light", freq_khz: 2600000, epp: "balance_power", display_hz: "40", est_watts: "~ 4.5W" },
    DialConfig { level: 5, name: "Eco Default", freq_khz: 3000000, epp: "balance_power", display_hz: "auto", est_watts: "~ 5.0W" },
    DialConfig { level: 6, name: "Performance Light", freq_khz: 3300000, epp: "balance_power", display_hz: "60", est_watts: "~ 7.0W" },
    DialConfig { level: 7, name: "Workstation Eco", freq_khz: 3600000, epp: "balance_performance", display_hz: "60", est_watts: "~ 12.0W" },
    DialConfig { level: 8, name: "Turbo High", freq_khz: 4000000, epp: "balance_performance", display_hz: "60", est_watts: "~ 25.0W" },
    DialConfig { level: 9, name: "Pro Compute", freq_khz: 4300000, epp: "performance", display_hz: "60", est_watts: "~ 35.0W" },
    DialConfig { level: 10, name: "AC Max Unleashed", freq_khz: 4550000, epp: "performance", display_hz: "60", est_watts: "45W+" },
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PowerStatus {
    pub level: Option<u8>,
    pub level_name: String,
    pub battery_percent: u8,
    pub battery_status: String,
    pub discharge_watts: f32,
    pub ac_online: bool,
    pub current_epp: String,
    pub scaling_max_freq_mhz: u32,
    pub current_freq_mhz: u32,
    pub est_runtime_hours: f32,
}

pub struct PowerController;

impl PowerController {
    /// Read AC adapter online status
    pub fn is_ac_online() -> bool {
        fs::read_to_string("/sys/class/power_supply/ACAD/online")
            .ok()
            .and_then(|s| s.trim().parse::<u8>().ok())
            .map(|v| v == 1)
            .unwrap_or(false)
    }

    /// Read live battery telemetry
    pub fn get_battery_info() -> (u8, String, f32) {
        let bat_dir = Path::new("/sys/class/power_supply/BAT0");
        let capacity = fs::read_to_string(bat_dir.join("capacity"))
            .ok()
            .and_then(|s| s.trim().parse::<u8>().ok())
            .unwrap_or(0);

        let status = fs::read_to_string(bat_dir.join("status"))
            .unwrap_or_else(|_| "Unknown".to_string())
            .trim()
            .to_string();

        let power_now_uw = fs::read_to_string(bat_dir.join("power_now"))
            .ok()
            .and_then(|s| s.trim().parse::<f32>().ok())
            .unwrap_or(0.0);

        let watts = power_now_uw / 1_000_000.0;
        (capacity, status, watts)
    }

    /// Read current CPU energy performance preference
    pub fn get_current_epp() -> String {
        fs::read_to_string("/sys/devices/system/cpu/cpufreq/policy0/energy_performance_preference")
            .unwrap_or_else(|_| "unknown".to_string())
            .trim()
            .to_string()
    }

    /// Read current CPU scaling max frequency
    pub fn get_max_freq_mhz() -> u32 {
        fs::read_to_string("/sys/devices/system/cpu/cpufreq/policy0/scaling_max_freq")
            .ok()
            .and_then(|s| s.trim().parse::<u32>().ok())
            .map(|khz| khz / 1000)
            .unwrap_or(0)
    }

    /// Read current CPU frequency
    pub fn get_cur_freq_mhz() -> u32 {
        fs::read_to_string("/sys/devices/system/cpu/cpufreq/policy0/scaling_cur_freq")
            .ok()
            .and_then(|s| s.trim().parse::<u32>().ok())
            .map(|khz| khz / 1000)
            .unwrap_or(0)
    }

    /// Determine power dial level from current frequency cap and EPP
    pub fn detect_current_dial_level() -> Option<u8> {
        let max_khz = fs::read_to_string("/sys/devices/system/cpu/cpufreq/policy0/scaling_max_freq")
            .ok()?
            .trim()
            .parse::<u32>()
            .ok()?;

        for cfg in DIAL_CONFIGS.iter() {
            if (cfg.freq_khz as i64 - max_khz as i64).abs() < 50000 {
                return Some(cfg.level);
            }
        }
        None
    }

    /// Read full power status
    pub fn get_status() -> Result<PowerStatus, String> {
        let ac_online = Self::is_ac_online();
        let (battery_percent, battery_status, discharge_watts) = Self::get_battery_info();
        let current_epp = Self::get_current_epp();
        let scaling_max_freq_mhz = Self::get_max_freq_mhz();
        let current_freq_mhz = Self::get_cur_freq_mhz();
        let level = Self::detect_current_dial_level();

        let level_name = match level {
            Some(lvl) if (1..=10).contains(&lvl) => DIAL_CONFIGS[(lvl - 1) as usize].name.to_string(),
            _ => "Custom".to_string(),
        };

        let est_runtime_hours = if discharge_watts > 0.5 {
            // HP Victus 15 has 40.5 Wh battery
            (40.5 * (battery_percent as f32 / 100.0)) / discharge_watts
        } else {
            0.0
        };

        Ok(PowerStatus {
            level,
            level_name,
            battery_percent,
            battery_status,
            discharge_watts,
            ac_online,
            current_epp,
            scaling_max_freq_mhz,
            current_freq_mhz,
            est_runtime_hours,
        })
    }

    /// Apply 1..10 Power Scaling Dial
    pub fn set_dial(level: u8) -> Result<(), String> {
        if !(1..=10).contains(&level) {
            return Err("Power level must be between 1 and 10".to_string());
        }

        let cfg = &DIAL_CONFIGS[(level - 1) as usize];
        let freq_str = cfg.freq_khz.to_string();

        // Write scaling_max_freq and EPP across all available CPU policies
        let policy_dir = Path::new("/sys/devices/system/cpu/cpufreq");
        if let Ok(entries) = fs::read_dir(policy_dir) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let name_str = name.to_string_lossy();
                if name_str.starts_with("policy") {
                    let p = entry.path();
                    let _ = fs::write(p.join("scaling_max_freq"), &freq_str);
                    let _ = fs::write(p.join("energy_performance_preference"), cfg.epp);
                }
            }
        }

        // Apply display refresh mode if specified
        if cfg.display_hz != "auto" {
            let _ = crate::display::DisplayController::set_refresh_rate(cfg.display_hz);
        }

        // Adjust ACPI platform profile
        let acpi_profile = if level <= 3 {
            "low-power"
        } else if level <= 7 {
            "balanced"
        } else {
            "performance"
        };
        let _ = fs::write("/sys/firmware/acpi/platform_profile", acpi_profile);

        Ok(())
    }
}

