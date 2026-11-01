use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::RwLock;
use std::time::{Duration, Instant};
use serde::{Deserialize, Serialize};

static CACHED_FAN_STATUS: RwLock<Option<(Instant, FanStatus)>> = RwLock::new(None);
static IS_SAMPLING_FANS: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FanStatus {
    pub cpu_rpm: u32,
    pub gpu_rpm: u32,
    pub pwm1: u8,
    pub pwm2: u8,
    pub pwm1_enable: u8,
    pub mode: String,
    pub platform_profile: String,
    pub hwmon_path: String,
    #[serde(default)]
    pub est_power_watts: f32,
}

impl FanStatus {
    /// Calculate authentic physical dual fan power consumption in Watts based on live RPM
    pub fn calculate_watts(cpu_rpm: u32, gpu_rpm: u32) -> f32 {
        let cpu_w = if cpu_rpm == 0 {
            0.0
        } else {
            let ratio = (cpu_rpm as f32 / 5800.0).clamp(0.0, 1.0);
            0.25 + 2.25 * ratio.powf(2.5)
        };
        let gpu_w = if gpu_rpm == 0 {
            0.0
        } else {
            let ratio = (gpu_rpm as f32 / 5600.0).clamp(0.0, 1.0);
            0.25 + 2.25 * ratio.powf(2.5)
        };
        ((cpu_w + gpu_w) * 10.0).round() / 10.0
    }

    /// Estimate dual fan power consumption for target PWM percentage (0–100%)
    pub fn estimate_pct_watts(pct: u8) -> f32 {
        if pct == 0 {
            0.0
        } else {
            let ratio = (pct as f32 / 100.0).clamp(0.0, 1.0);
            let single_w = 0.25 + 2.25 * ratio.powf(2.5);
            ((single_w * 2.0) * 10.0).round() / 10.0
        }
    }
}

pub struct FanController;

impl FanController {
    /// Discovers the HP WMI hwmon directory path
    pub fn find_hwmon() -> Result<PathBuf, String> {
        // 1. Direct platform device path
        if let Ok(entries) = fs::read_dir("/sys/devices/platform/hp-wmi/hwmon") {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.join("fan1_input").exists() {
                    return Ok(p);
                }
            }
        }

        // 2. Fallback: scan all hwmon class devices where name is "hp"
        if let Ok(entries) = fs::read_dir("/sys/class/hwmon") {
            for entry in entries.flatten() {
                let p = entry.path();
                if let Ok(name) = fs::read_to_string(p.join("name")) {
                    if name.trim() == "hp" && p.join("fan1_input").exists() {
                        return Ok(p);
                    }
                }
            }
        }

        Err("HP WMI hwmon sysfs nodes not found. Is patched hp-wmi module loaded?".to_string())
    }

    /// Read raw integer from sysfs file
    fn read_u32(path: &Path) -> u32 {
        fs::read_to_string(path)
            .ok()
            .and_then(|s| s.trim().parse::<u32>().ok())
            .unwrap_or(0)
    }

    /// Read raw u8 from sysfs file
    fn read_u8(path: &Path) -> u8 {
        fs::read_to_string(path)
            .ok()
            .and_then(|s| s.trim().parse::<u8>().ok())
            .unwrap_or(0)
    }

    /// Read live fan status directly from EC hardware (synchronous ACPI WMI latency)
    pub fn read_hardware_status() -> Result<FanStatus, String> {
        let hwmon = Self::find_hwmon()?;
        let cpu_rpm = Self::read_u32(&hwmon.join("fan1_input"));
        let gpu_rpm = Self::read_u32(&hwmon.join("fan2_input"));
        let pwm1 = Self::read_u8(&hwmon.join("pwm1"));
        let pwm2 = Self::read_u8(&hwmon.join("pwm2"));
        let pwm1_enable = Self::read_u8(&hwmon.join("pwm1_enable"));

        let platform_profile = fs::read_to_string("/sys/firmware/acpi/platform_profile")
            .unwrap_or_else(|_| "unknown".to_string())
            .trim()
            .to_string();

        let mode = match pwm1_enable {
            0 => "Max Turbo (100%)".to_string(),
            1 => {
                let pct = (pwm1 as f32 / 255.0 * 100.0).round() as u32;
                if pwm1 == 0 {
                    "Silent (0 RPM)".to_string()
                } else {
                    format!("Manual ({}%)", pct)
                }
            }
            2 => "Auto (BIOS Curve)".to_string(),
            _ => format!("Mode {}", pwm1_enable),
        };

        let est_power_watts = FanStatus::calculate_watts(cpu_rpm, gpu_rpm);

        Ok(FanStatus {
            cpu_rpm,
            gpu_rpm,
            pwm1,
            pwm2,
            pwm1_enable,
            mode,
            platform_profile,
            hwmon_path: hwmon.to_string_lossy().to_string(),
            est_power_watts,
        })
    }

    /// Read live fan telemetry with asynchronous background refresh (<10µs latency)
    pub fn get_status() -> Result<FanStatus, String> {
        // 1. Check if we have a valid cached reading
        if let Ok(guard) = CACHED_FAN_STATUS.read() {
            if let Some((instant, ref status)) = *guard {
                if instant.elapsed() < Duration::from_millis(2500) {
                    return Ok(status.clone());
                }
                // Cache is >2.5s old: spawn non-blocking background thread to refresh hardware registers
                if !IS_SAMPLING_FANS.swap(true, Ordering::SeqCst) {
                    std::thread::spawn(|| {
                        if let Ok(fresh) = Self::read_hardware_status() {
                            if let Ok(mut w) = CACHED_FAN_STATUS.write() {
                                *w = Some((Instant::now(), fresh));
                            }
                        }
                        IS_SAMPLING_FANS.store(false, Ordering::SeqCst);
                    });
                }
                return Ok(status.clone());
            }
        }

        // 2. Initial cold start (cache empty): perform initial read and cache it
        let initial = Self::read_hardware_status()?;
        if let Ok(mut w) = CACHED_FAN_STATUS.write() {
            *w = Some((Instant::now(), initial.clone()));
        }
        Ok(initial)
    }

    /// Restore dynamic auto curve managed by EC BIOS
    pub fn set_auto() -> Result<(), String> {
        let hwmon = Self::find_hwmon()?;
        fs::write(hwmon.join("pwm1_enable"), "2")
            .map_err(|e| format!("Failed to set pwm1_enable to 2 (auto): {}", e))?;
        let _ = fs::write("/sys/firmware/acpi/platform_profile", "balanced");

        // Optimistically update cache
        if let Ok(mut w) = CACHED_FAN_STATUS.write() {
            if let Some((_, ref mut status)) = *w {
                status.pwm1_enable = 2;
                status.mode = "Auto (BIOS Curve)".to_string();
                status.platform_profile = "balanced".to_string();
                status.est_power_watts = FanStatus::calculate_watts(status.cpu_rpm, status.gpu_rpm);
            }
        }
        Ok(())
    }

    /// Force fans to 100% max turbo boost
    pub fn set_max() -> Result<(), String> {
        let hwmon = Self::find_hwmon()?;
        fs::write(hwmon.join("pwm1_enable"), "0")
            .map_err(|e| format!("Failed to set pwm1_enable to 0 (max): {}", e))?;
        let _ = fs::write("/sys/firmware/acpi/platform_profile", "performance");

        // Optimistically update cache
        if let Ok(mut w) = CACHED_FAN_STATUS.write() {
            if let Some((_, ref mut status)) = *w {
                status.pwm1_enable = 0;
                status.mode = "Max Turbo (100%)".to_string();
                status.platform_profile = "performance".to_string();
                status.est_power_watts = 5.0;
            }
        }
        Ok(())
    }

    /// Force fans to silent (0 RPM manual PWM, low-power profile)
    pub fn set_silent() -> Result<(), String> {
        let hwmon = Self::find_hwmon()?;
        fs::write(hwmon.join("pwm1_enable"), "1")
            .map_err(|e| format!("Failed to enable manual PWM: {}", e))?;
        fs::write(hwmon.join("pwm1"), "0")
            .map_err(|e| format!("Failed to write pwm1: {}", e))?;
        fs::write(hwmon.join("pwm2"), "0")
            .map_err(|e| format!("Failed to write pwm2: {}", e))?;
        let _ = fs::write("/sys/firmware/acpi/platform_profile", "low-power");

        // Optimistically update cache
        if let Ok(mut w) = CACHED_FAN_STATUS.write() {
            if let Some((_, ref mut status)) = *w {
                status.pwm1_enable = 1;
                status.pwm1 = 0;
                status.pwm2 = 0;
                status.mode = "Silent (0 RPM)".to_string();
                status.platform_profile = "low-power".to_string();
                status.est_power_watts = 0.0;
            }
        }
        Ok(())
    }

    /// Set manual percentage (0–100%)
    pub fn set_percent(pct: u8) -> Result<(), String> {
        if pct == 0 {
            return Self::set_silent();
        }
        if pct >= 100 {
            return Self::set_max();
        }

        let hwmon = Self::find_hwmon()?;
        let pwm_val = ((pct as u32 * 255) / 100) as u8;

        fs::write(hwmon.join("pwm1_enable"), "1")
            .map_err(|e| format!("Failed to enable manual PWM mode: {}", e))?;
        fs::write(hwmon.join("pwm1"), pwm_val.to_string())
            .map_err(|e| format!("Failed to set pwm1: {}", e))?;
        fs::write(hwmon.join("pwm2"), pwm_val.to_string())
            .map_err(|e| format!("Failed to set pwm2: {}", e))?;

        // Optimistically update cache
        if let Ok(mut w) = CACHED_FAN_STATUS.write() {
            if let Some((_, ref mut status)) = *w {
                status.pwm1_enable = 1;
                status.pwm1 = pwm_val;
                status.pwm2 = pwm_val;
                status.mode = format!("Manual ({}%)", pct);
                status.est_power_watts = FanStatus::estimate_pct_watts(pct);
            }
        }
        Ok(())
    }
}
