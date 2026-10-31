use std::fs;
use std::path::Path;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InputImmunityResult {
    pub devices_immunized: usize,
    pub errors: usize,
}

pub struct InputOptimizer;

impl InputOptimizer {
    /// Immunize USB and HID input devices against runtime autosuspend sleeps
    pub fn apply_immunity() -> InputImmunityResult {
        let mut immunized = 0;
        let mut errors = 0;

        // 1. USB Bus Devices
        let usb_dir = Path::new("/sys/bus/usb/devices");
        if let Ok(entries) = fs::read_dir(usb_dir) {
            for entry in entries.flatten() {
                let pwr_ctrl = entry.path().join("power/control");
                if pwr_ctrl.is_file() {
                    match fs::write(&pwr_ctrl, "on") {
                        Ok(_) => immunized += 1,
                        Err(_) => errors += 1,
                    }
                }
            }
        }

        // 2. Input Class Devices
        let input_dir = Path::new("/sys/class/input");
        if let Ok(entries) = fs::read_dir(input_dir) {
            for entry in entries.flatten() {
                let pwr_ctrl = entry.path().join("device/power/control");
                if pwr_ctrl.is_file() {
                    match fs::write(&pwr_ctrl, "on") {
                        Ok(_) => immunized += 1,
                        Err(_) => errors += 1,
                    }
                }
            }
        }

        InputImmunityResult {
            devices_immunized: immunized,
            errors,
        }
    }
}

