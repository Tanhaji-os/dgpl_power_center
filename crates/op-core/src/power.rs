use std::fs;
use std::path::Path;
use std::sync::RwLock;
use std::time::{Duration, Instant};
use serde::{Deserialize, Serialize};

static CACHED_AC: RwLock<Option<(bool, Instant)>> = RwLock::new(None);
static CACHED_BATTERY: RwLock<Option<((u8, String, f32, f32, f32), Instant)>> = RwLock::new(None);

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

pub fn power_policy_paths() -> Vec<std::path::PathBuf> {
    let mut paths = Vec::new();
    let rt = crate::get_runtime_dir();
    paths.push(rt.join("op-power-policy"));
    paths.push(std::path::PathBuf::from("/run/op-power-policy"));
    paths.push(std::path::PathBuf::from("/tmp/op-power-policy"));
    paths
}

pub fn power_mode_paths() -> Vec<std::path::PathBuf> {
    let mut paths = Vec::new();
    let rt = crate::get_runtime_dir();
    paths.push(rt.join("op-power-mode"));
    paths.push(std::path::PathBuf::from("/run/op-power-mode"));
    paths.push(std::path::PathBuf::from("/tmp/op-power-mode"));
    paths
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PowerStatus {
    pub level: Option<u8>,
    pub level_name: String,
    pub power_policy: String,
    pub battery_percent: u8,
    pub battery_status: String,
    pub discharge_watts: f32,
    pub energy_now_wh: f32,
    pub energy_full_wh: f32,
    pub ac_online: bool,
    pub current_epp: String,
    pub scaling_max_freq_mhz: u32,
    pub current_freq_mhz: u32,
    pub est_runtime_hours: f32,
    pub est_end_clock: String,
}

impl PowerStatus {
    /// Format projected wall-clock timestamp when battery will run out (or reach full charge)
    pub fn est_end_clock_str(&self) -> String {
        if self.ac_online && (self.battery_percent >= 98 || self.battery_status.eq_ignore_ascii_case("full")) {
            return "Fully Charged".to_string();
        }

        if self.discharge_watts <= 0.3 || self.est_runtime_hours <= 0.0 {
            if self.ac_online {
                return "AC Plugged In".to_string();
            } else {
                return "Calculating...".to_string();
            }
        }

        let total_mins = (self.est_runtime_hours * 60.0).round() as i64;
        let finish_time = chrono::Local::now() + chrono::Duration::minutes(total_mins);
        let clock_str = finish_time.format("%I:%M %p").to_string();

        if self.battery_status.eq_ignore_ascii_case("charging") {
            format!("Full at ~{}", clock_str)
        } else {
            format!("Empty at ~{}", clock_str)
        }
    }

    /// Format exact remaining or charge time based on Wh energy and active Watts
    pub fn est_time_str(&self) -> String {
        if self.ac_online && (self.battery_percent >= 98 || self.battery_status.eq_ignore_ascii_case("full")) {
            return "Fully Charged".to_string();
        }

        if self.discharge_watts <= 0.3 || self.est_runtime_hours <= 0.0 {
            if self.ac_online {
                return "AC Plugged In".to_string();
            } else {
                return "Calculating...".to_string();
            }
        }

        let total_mins = (self.est_runtime_hours * 60.0).round() as u32;
        let hours = total_mins / 60;
        let mins = total_mins % 60;

        if self.battery_status.eq_ignore_ascii_case("charging") {
            if hours > 0 {
                format!("Est. {}h {}m to full", hours, mins)
            } else {
                format!("Est. {}m to full", mins)
            }
        } else if hours > 0 {
            format!("Est. {}h {}m remaining", hours, mins)
        } else {
            format!("Est. {}m remaining", mins)
        }
    }

    /// Combined remaining time and depletion wall-clock string
    pub fn est_time_with_clock_str(&self) -> String {
        if self.ac_online && (self.battery_percent >= 98 || self.battery_status.eq_ignore_ascii_case("full")) {
            return "Fully Charged".to_string();
        }
        let duration = self.est_time_str();
        let end_clock = self.est_end_clock_str();
        if end_clock == "AC Plugged In" || end_clock == "Calculating..." || end_clock == "Fully Charged" {
            duration
        } else {
            format!("{} · {}", duration, end_clock)
        }
    }

    /// Format concise energy ratio string: "XX.X / YY.Y Wh (ZZ%)"
    pub fn energy_summary_str(&self) -> String {
        format!("{:.1} / {:.1} Wh ({}%)", self.energy_now_wh, self.energy_full_wh, self.battery_percent)
    }
}

pub struct PowerController;

impl PowerController {
    /// Invalidate hardware cached power status (called on Netlink uevent or manual user interaction)
    pub fn invalidate_hardware_cache() {
        if let Ok(mut guard) = CACHED_AC.write() {
            *guard = None;
        }
        if let Ok(mut guard) = CACHED_BATTERY.write() {
            *guard = None;
        }
    }

    /// Read AC adapter online status with multi-supply fallback, desktop/VM detection, and 2-second caching
    pub fn is_ac_online() -> bool {
        {
            if let Ok(guard) = CACHED_AC.read() {
                if let Some((online, inst)) = *guard {
                    if inst.elapsed() < Duration::from_millis(2000) {
                        return online;
                    }
                }
            }
        }

        let online = Self::probe_ac_online_raw();
        if let Ok(mut guard) = CACHED_AC.write() {
            *guard = Some((online, Instant::now()));
        }
        online
    }

    /// Live hardware probe of AC adapter online status without cache
    fn probe_ac_online_raw() -> bool {
        let ps_dir = Path::new("/sys/class/power_supply");
        if let Ok(entries) = fs::read_dir(ps_dir) {
            let mut found_any = false;
            for entry in entries.flatten() {
                let name = entry.file_name();
                let name_str = name.to_string_lossy();
                if name_str.starts_with("AC") || name_str.starts_with("ADP") {
                    found_any = true;
                    if let Ok(val) = fs::read_to_string(entry.path().join("online")) {
                        if val.trim() == "1" {
                            return true;
                        }
                    }
                }
            }
            if !found_any && Self::find_battery_dirs().is_empty() {
                // Desktop or VM without battery power supplies is always plugged in
                return true;
            }
        } else {
            return true;
        }
        false
    }

    /// Discover all battery directories dynamically (BAT0, BAT1, etc.)
    pub fn find_battery_dirs() -> Vec<std::path::PathBuf> {
        let mut bats = Vec::new();
        let ps_dir = Path::new("/sys/class/power_supply");
        if let Ok(entries) = fs::read_dir(ps_dir) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let name_str = name.to_string_lossy();
                if name_str.starts_with("BAT") {
                    bats.push(entry.path());
                }
            }
        }
        bats
    }

    /// Discover primary battery directory dynamically (BAT0, BAT1, etc.)
    pub fn find_battery_dir() -> Option<std::path::PathBuf> {
        Self::find_battery_dirs().into_iter().next()
    }

    /// Read live battery telemetry with 5-second caching to eliminate HP ACPI AML embedded controller D-state delays
    pub fn get_battery_info() -> (u8, String, f32, f32, f32) {
        {
            if let Ok(guard) = CACHED_BATTERY.read() {
                if let Some((ref info, inst)) = *guard {
                    if inst.elapsed() < Duration::from_millis(5000) {
                        return info.clone();
                    }
                }
            }
        }

        let info = Self::probe_battery_info_raw();
        if let Ok(mut guard) = CACHED_BATTERY.write() {
            *guard = Some((info.clone(), Instant::now()));
        }
        info
    }

    /// Live hardware probe of battery telemetry with exact Wh energy counters, multi-battery summing, and unit auto-conversion
    fn probe_battery_info_raw() -> (u8, String, f32, f32, f32) {
        let bat_dirs = Self::find_battery_dirs();
        if bat_dirs.is_empty() {
            // Desktop or VM without battery
            return (100, "AC Mains".to_string(), 0.0, 0.0, 0.0);
        }

        let mut total_now_wh = 0.0;
        let mut total_full_wh = 0.0;
        let mut total_watts = 0.0;
        let mut primary_status = "Discharging".to_string();

        for bat_dir in &bat_dirs {
            let status = fs::read_to_string(bat_dir.join("status"))
                .unwrap_or_else(|_| "Unknown".to_string())
                .trim()
                .to_string();
            if status.eq_ignore_ascii_case("charging") {
                primary_status = "Charging".to_string();
            } else if status.eq_ignore_ascii_case("full") && primary_status != "Charging" {
                primary_status = "Full".to_string();
            }

            let voltage_uv = fs::read_to_string(bat_dir.join("voltage_now"))
                .ok()
                .and_then(|s| s.trim().parse::<f32>().ok())
                .unwrap_or(11_500_000.0);

            // Power draw
            let watts = if let Ok(val) = fs::read_to_string(bat_dir.join("power_now")) {
                val.trim().parse::<f32>().unwrap_or(0.0) / 1_000_000.0
            } else if let Ok(val) = fs::read_to_string(bat_dir.join("current_now")) {
                let current_ua = val.trim().parse::<f32>().unwrap_or(0.0);
                (current_ua * voltage_uv) / 1_000_000_000_000.0
            } else {
                0.0
            };
            total_watts += watts;

            // Remaining energy
            let energy_now_wh = if let Ok(val) = fs::read_to_string(bat_dir.join("energy_now")) {
                val.trim().parse::<f32>().unwrap_or(0.0) / 1_000_000.0
            } else if let Ok(val) = fs::read_to_string(bat_dir.join("charge_now")) {
                let charge_uah = val.trim().parse::<f32>().unwrap_or(0.0);
                (charge_uah * voltage_uv) / 1_000_000_000_000.0
            } else {
                0.0
            };
            total_now_wh += energy_now_wh;

            // Full energy capacity (energy_full, energy_full_design, charge_full, charge_full_design)
            let energy_full_wh = if let Ok(val) = fs::read_to_string(bat_dir.join("energy_full"))
                .or_else(|_| fs::read_to_string(bat_dir.join("energy_full_design")))
            {
                val.trim().parse::<f32>().unwrap_or(0.0) / 1_000_000.0
            } else if let Ok(val) = fs::read_to_string(bat_dir.join("charge_full"))
                .or_else(|_| fs::read_to_string(bat_dir.join("charge_full_design")))
            {
                let charge_full_uah = val.trim().parse::<f32>().unwrap_or(0.0);
                (charge_full_uah * voltage_uv) / 1_000_000_000_000.0
            } else {
                energy_now_wh
            };
            total_full_wh += energy_full_wh;
        }

        let capacity = if total_full_wh > 0.0 {
            ((total_now_wh / total_full_wh) * 100.0).clamp(0.0, 100.0).round() as u8
        } else {
            100
        };

        (capacity, primary_status, total_watts, total_now_wh, total_full_wh)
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

    /// Authoritative common function to resolve power source, active policy, and target dial level.
    /// This is the Single Source of Truth (SSOT) used across CLI, GUI, Tray, and Daemon.
    /// In "auto" policy:
    ///   - AC Online: Target Level = 10 (AC Max Unleashed), Display = 60 Hz
    ///   - Battery:   Target Level = 1 (Ultra-Eco), Display = 40 Hz
    /// In "manual" policy:
    ///   - Target Level = user persisted dial level (1..=10), Display = user setting
    ///
    /// When enforce_hardware is true, it synchronously validates and writes cpufreq scaling_max_freq,
    /// EPP registers, display refresh rates, and sensor policies to match physical truth.
    pub fn resolve_and_sync_power(enforce_hardware: bool) -> (bool, String, u8) {
        let is_ac = Self::is_ac_online();
        let policy = Self::get_power_policy();

        let target_level = if policy == "auto" {
            if is_ac { 10 } else { 5 }
        } else {
            Self::read_persisted_dial_level().unwrap_or(if is_ac { 10 } else { 5 })
        };

        if enforce_hardware {
            let current_persisted = Self::read_persisted_dial_level();
            let needs_hw_apply = current_persisted != Some(target_level);

            if needs_hw_apply {
                let _ = Self::apply_dial_hardware(target_level);
            }

            // Sync display refresh rate if display policy is auto
            if crate::display::DisplayController::get_override_setting() == "auto" {
                let target_hz = if is_ac { "60" } else { "40" };
                if crate::display::DisplayController::get_refresh_rate() != target_hz {
                    let _ = crate::display::DisplayController::set_refresh_rate("auto");
                }
            }
        }

        (is_ac, policy, target_level)
    }

    /// Synchronize auto power policy state (convenience SSOT wrapper)
    pub fn sync_auto_power() -> Result<u8, String> {
        let (_is_ac, _policy, level) = Self::resolve_and_sync_power(true);
        Ok(level)
    }

    /// Read raw user commanded level from persisted paths without auto-policy override
    pub fn read_persisted_dial_level() -> Option<u8> {
        power_mode_paths()
            .iter()
            .find_map(|p| {
                fs::read_to_string(p)
                    .ok()
                    .and_then(|s| s.trim().parse::<u8>().ok())
                    .filter(|&l| (1..=10).contains(&l))
            })
    }

    /// Determine power dial level from authoritative persisted state with hardware fallback
    pub fn detect_current_dial_level() -> Option<u8> {
        let (_is_ac, _policy, level) = Self::resolve_and_sync_power(false);
        Some(level)
    }

    /// Read full power status
    pub fn get_status() -> Result<PowerStatus, String> {
        let ac_online = Self::is_ac_online();
        let (battery_percent, battery_status, discharge_watts, energy_now_wh, energy_full_wh) =
            Self::get_battery_info();
        let current_epp = Self::get_current_epp();
        let scaling_max_freq_mhz = Self::get_max_freq_mhz();
        let current_freq_mhz = Self::get_cur_freq_mhz();
        let level = Self::detect_current_dial_level();
        let power_policy = Self::get_power_policy();

        let level_name = match level {
            Some(lvl) if (1..=10).contains(&lvl) => DIAL_CONFIGS[(lvl - 1) as usize].name.to_string(),
            _ => "Custom".to_string(),
        };

        // Exact physical runtime: Energy Remaining (Wh) / Active Power Draw (W)
        let est_runtime_hours = if discharge_watts > 0.5 {
            if battery_status == "Charging" {
                // Time to full charge: (Energy Full - Energy Now) / Charge Rate
                (energy_full_wh - energy_now_wh).max(0.0) / discharge_watts
            } else {
                // Time remaining on battery: Energy Now / Discharge Rate
                energy_now_wh / discharge_watts
            }
        } else {
            0.0
        };

        let has_battery = crate::hardware::HardwareProber::get_or_probe().has_battery;
        let est_end_clock = if !has_battery {
            "Continuous AC Mains".to_string()
        } else if ac_online && (battery_percent >= 98 || battery_status.eq_ignore_ascii_case("full")) {
            "Fully Charged".to_string()
        } else if discharge_watts <= 0.3 || est_runtime_hours <= 0.0 {
            if ac_online {
                "AC Plugged In".to_string()
            } else {
                "Calculating...".to_string()
            }
        } else {
            let total_mins = (est_runtime_hours * 60.0).round() as i64;
            let finish_time = chrono::Local::now() + chrono::Duration::minutes(total_mins);
            let clock_str = finish_time.format("%I:%M %p").to_string();
            if battery_status.eq_ignore_ascii_case("charging") {
                format!("Full at ~{}", clock_str)
            } else {
                format!("Empty at ~{}", clock_str)
            }
        };

        Ok(PowerStatus {
            level,
            level_name,
            power_policy,
            battery_percent,
            battery_status,
            discharge_watts,
            energy_now_wh,
            energy_full_wh,
            ac_online,
            current_epp,
            scaling_max_freq_mhz,
            current_freq_mhz,
            est_runtime_hours,
            est_end_clock,
        })
    }

    /// Read active power dial policy ("auto" or "manual")
    pub fn get_power_policy() -> String {
        for path in power_policy_paths() {
            if let Ok(content) = fs::read_to_string(&path) {
                let trimmed = content.trim();
                if trimmed == "auto" || trimmed == "manual" {
                    return trimmed.to_string();
                }
            }
        }
        "auto".to_string() // Default to Auto Sync
    }

    /// Set power dial policy ("auto" or "manual").
    /// In "auto" policy: Level 10 on AC, Level 1 on Battery.
    pub fn set_power_policy(policy: &str) -> Result<(), String> {
        let p = if policy == "auto" { "auto" } else { "manual" };
        for path in power_policy_paths() {
            let _ = fs::write(&path, p);
        }

        if p == "auto" {
            let _ = Self::sync_auto_power()?;
        }
        Ok(())
    }

    /// Read calibrated frequency in kHz for dial level (1-10) using dynamic hardware limits
    pub fn get_dynamic_freq_khz(level: u8) -> u32 {
        let profile = crate::hardware::HardwareProber::get_or_probe();
        let idx = (level.clamp(1, 10) - 1) as usize;
        profile.dial_frequencies_khz[idx]
    }

    /// Read formatted frequency string (e.g. "4.55 GHz" or "1.50 GHz") for dial level
    pub fn get_dynamic_freq_str(level: u8) -> String {
        let khz = Self::get_dynamic_freq_khz(level);
        format!("{:.2} GHz", khz as f32 / 1_000_000.0)
    }

    /// Apply dial level directly to CPU hardware registers and persist mode
    fn apply_dial_hardware(level: u8) -> Result<(), String> {
        if !(1..=10).contains(&level) {
            return Err("Power level must be between 1 and 10".to_string());
        }

        let cfg = &DIAL_CONFIGS[(level - 1) as usize];
        let profile = crate::hardware::HardwareProber::get_or_probe();

        // Dynamically calibrated target frequency
        let target_freq = profile.dial_frequencies_khz[(level - 1) as usize];

        // Manage CPU boost for top performance vs battery conservation
        let boost_path = Path::new("/sys/devices/system/cpu/cpufreq/boost");
        if boost_path.exists() {
            let boost_val = if level >= 9 { "1" } else { "0" };
            let _ = fs::write(boost_path, boost_val.as_bytes());
        }

        // Write scaling_max_freq and EPP across all available CPU policies/cores if cpufreq exists
        if profile.has_cpufreq {
            let policy_dir = Path::new("/sys/devices/system/cpu/cpufreq");
            let mut found_policy = false;
            if let Ok(entries) = fs::read_dir(policy_dir) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.is_dir() && p.file_name().map(|n| n.to_string_lossy().starts_with("policy")).unwrap_or(false) {
                        found_policy = true;
                        // Clamp target frequency to individual core hardware limit (protects hybrid P/E cores)
                        let core_max = fs::read_to_string(p.join("cpuinfo_max_freq"))
                            .ok()
                            .and_then(|s| s.trim().parse::<u32>().ok())
                            .unwrap_or(target_freq);
                        let eff_freq = target_freq.min(core_max);

                        let _ = fs::write(p.join("scaling_max_freq"), eff_freq.to_string().as_bytes());
                        let epp_path = p.join("energy_performance_preference");
                        if epp_path.exists() {
                            let _ = fs::write(epp_path, cfg.epp.as_bytes());
                        }
                    }
                }
            }

            // Fallback for kernels using /sys/devices/system/cpu/cpu*/cpufreq directly
            if !found_policy {
                for i in 0..256 {
                    let p = std::path::PathBuf::from(format!("/sys/devices/system/cpu/cpu{}/cpufreq", i));
                    if !p.exists() {
                        if i > 0 { break; }
                        continue;
                    }
                    let core_max = fs::read_to_string(p.join("cpuinfo_max_freq"))
                        .ok()
                        .and_then(|s| s.trim().parse::<u32>().ok())
                        .unwrap_or(target_freq);
                    let eff_freq = target_freq.min(core_max);

                    let _ = fs::write(p.join("scaling_max_freq"), eff_freq.to_string().as_bytes());
                    let epp_path = p.join("energy_performance_preference");
                    if epp_path.exists() {
                        let _ = fs::write(epp_path, cfg.epp.as_bytes());
                    }
                }
            }
        }

        // Apply display refresh rate, but respect user's "auto" policy so dial changes never hijack display mode
        let current_display_override = crate::display::DisplayController::get_override_setting();
        if current_display_override == "auto" {
            let _ = crate::display::DisplayController::set_refresh_rate("auto");
        }

        // Persist mode to user runtime dir and /tmp for synchronization
        for p in power_mode_paths() {
            let _ = fs::write(p, level.to_string());
        }

        // Synchronize sensors and PCIe slot states with power status
        let is_ac = Self::is_ac_online();
        let _ = crate::sensors::SensorController::sync_sensors_with_power(is_ac);
        let _ = crate::pcie::PcieController::sync_all_pcie(is_ac);

        Ok(())
    }

    /// Set power dial level (1–10) across all CPU policies; implicitly locks policy to manual
    pub fn set_dial(level: u8) -> Result<(), String> {
        Self::invalidate_hardware_cache();
        // Explicit dial level selection locks policy to manual
        for path in power_policy_paths() {
            let _ = fs::write(&path, "manual");
        }
        Self::apply_dial_hardware(level)
    }
}
