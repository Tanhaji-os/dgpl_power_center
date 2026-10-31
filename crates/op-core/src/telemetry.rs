use std::fs;
use serde::{Deserialize, Serialize};
use crate::fan::{FanController, FanStatus};
use crate::power::{PowerController, PowerStatus};
use crate::gpu::{GpuController, GpuStatus};
use crate::display::DisplayController;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FullTelemetry {
    pub timestamp_epoch_ms: u64,
    pub cpu_temp_c: f32,
    pub fan: Option<FanStatus>,
    pub power: PowerStatus,
    pub gpu: GpuStatus,
    pub display_hz: String,
}

pub struct TelemetryCollector;

impl TelemetryCollector {
    /// Read CPU temperature from k10temp in Celsius
    pub fn get_cpu_temp() -> f32 {
        if let Ok(entries) = fs::read_dir("/sys/class/hwmon") {
            for entry in entries.flatten() {
                let p = entry.path();
                if let Ok(name) = fs::read_to_string(p.join("name")) {
                    if name.trim() == "k10temp" {
                        if let Ok(val_str) = fs::read_to_string(p.join("temp1_input")) {
                            if let Ok(mc) = val_str.trim().parse::<f32>() {
                                return mc / 1000.0;
                            }
                        }
                    }
                }
            }
        }
        0.0
    }

    /// Collect comprehensive system telemetry in < 1ms
    pub fn collect() -> FullTelemetry {
        let timestamp_epoch_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);

        let cpu_temp_c = Self::get_cpu_temp();
        let fan = FanController::get_status().ok();
        let power = PowerController::get_status().unwrap_or(PowerStatus {
            level: None,
            level_name: "Unknown".to_string(),
            battery_percent: 0,
            battery_status: "Unknown".to_string(),
            discharge_watts: 0.0,
            energy_now_wh: 0.0,
            energy_full_wh: 43.2,
            ac_online: false,
            current_epp: "unknown".to_string(),
            scaling_max_freq_mhz: 0,
            current_freq_mhz: 0,
            est_runtime_hours: 0.0,
        });
        let gpu = GpuController::get_status();
        let display_hz = DisplayController::get_refresh_rate();

        FullTelemetry {
            timestamp_epoch_ms,
            cpu_temp_c,
            fan,
            power,
            gpu,
            display_hz,
        }
    }
}

