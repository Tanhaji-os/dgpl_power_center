use std::fs;
use serde::{Deserialize, Serialize};
use crate::fan::{FanController, FanStatus};
use crate::power::{PowerController, PowerStatus};
use crate::gpu::{GpuController, GpuStatus};
use crate::display::DisplayController;
use crate::sensors::{SensorController, SensorStatus};
use crate::pcie::{PcieController, PcieDeviceStatus};
use crate::hardware::{HardwareProber, HardwareProfile};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FullTelemetry {
    pub timestamp_epoch_ms: u64,
    pub cpu_temp_c: f32,
    pub fan: Option<FanStatus>,
    pub power: PowerStatus,
    pub gpu: GpuStatus,
    pub display_hz: String,
    pub sensors: SensorStatus,
    pub pcie: Vec<PcieDeviceStatus>,
    pub hardware: HardwareProfile,
}

pub struct TelemetryCollector;

impl TelemetryCollector {
    /// Read CPU temperature with multi-source fallback (k10temp, coretemp, acpitz, thermal_zone)
    pub fn get_cpu_temp() -> f32 {
        // 1. Scan hwmon for k10temp (AMD), coretemp (Intel), or acpitz
        if let Ok(entries) = fs::read_dir("/sys/class/hwmon") {
            for entry in entries.flatten() {
                let p = entry.path();
                if let Ok(name) = fs::read_to_string(p.join("name")) {
                    let n = name.trim();
                    if n == "k10temp" || n == "coretemp" || n == "acpitz" {
                        for node in &["temp1_input", "temp2_input"] {
                            if let Ok(val_str) = fs::read_to_string(p.join(node)) {
                                if let Ok(mc) = val_str.trim().parse::<f32>() {
                                    if mc > 0.0 {
                                        return mc / 1000.0;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        // 2. Fallback to ACPI thermal zone
        if let Ok(entries) = fs::read_dir("/sys/class/thermal") {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.file_name().map(|n| n.to_string_lossy().starts_with("thermal_zone")).unwrap_or(false) {
                    if let Ok(val_str) = fs::read_to_string(p.join("temp")) {
                        if let Ok(mc) = val_str.trim().parse::<f32>() {
                            if mc > 0.0 {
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
            power_policy: "auto".to_string(),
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
            est_end_clock: "Unknown".to_string(),
        });
        let gpu = GpuController::get_status();
        let display_hz = DisplayController::get_refresh_rate();
        let sensors = SensorController::get_status();
        let pcie = PcieController::list_devices();
        let hardware = HardwareProber::get_or_probe();

        FullTelemetry {
            timestamp_epoch_ms,
            cpu_temp_c,
            fan,
            power,
            gpu,
            display_hz,
            sensors,
            pcie,
            hardware,
        }
    }
}

