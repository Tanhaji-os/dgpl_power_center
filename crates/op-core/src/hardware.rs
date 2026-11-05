use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::RwLock;
use serde::{Deserialize, Serialize};

static CACHED_PROFILE: RwLock<Option<HardwareProfile>> = RwLock::new(None);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HardwareProfile {
    // Host & System Info
    pub cpu_model: String,
    pub cpu_cores: usize,
    pub cpu_threads: usize,
    pub os_pretty_name: String,
    pub kernel_version: String,

    // CPU Scaling Capabilities
    pub has_cpufreq: bool,
    pub min_freq_khz: u32,
    pub max_freq_khz: u32,
    pub dial_frequencies_khz: [u32; 10],
    pub scaling_governor: String,
    pub has_epp: bool,

    // Display Output & Refresh Rates
    pub display_output: String,
    pub supported_refresh_rates: Vec<u32>,
    pub min_refresh_hz: u32,
    pub max_refresh_hz: u32,
    pub can_switch_hz: bool,

    // GPU Capabilities
    pub igpu_model: String,
    pub has_dgpu: bool,
    pub dgpu_vendor: String, // "nvidia", "amd", "intel", "none"
    pub dgpu_model: String,
    pub dgpu_pci_path: Option<String>,

    // Cooling / Fans
    pub has_fans: bool,
    pub fan_count: usize,
    pub can_control_pwm: bool,
    pub fan_max_rpm: u32,

    // Power Supply / Battery
    pub has_battery: bool,
    pub battery_count: usize,
    pub total_design_wh: f32,

    // Peripherals & Interfaces
    pub has_eth: bool,
    pub eth_name: String,
    pub has_wifi: bool,
    pub wifi_name: String,
    pub has_sd: bool,
}

impl HardwareProfile {
    pub fn system_summary(&self) -> String {
        let cpu_brief = self.cpu_model.split('@').next().unwrap_or(&self.cpu_model).trim();
        let gpu_brief = if self.has_dgpu {
            format!(" · {}", self.dgpu_model)
        } else {
            " · iGPU Only".to_string()
        };
        let disp_brief = if self.can_switch_hz {
            format!(" · {}-{}Hz", self.min_refresh_hz, self.max_refresh_hz)
        } else {
            format!(" · {}Hz", self.max_refresh_hz)
        };
        format!("{}{}{}", cpu_brief, gpu_brief, disp_brief)
    }
}

impl Default for HardwareProfile {
    fn default() -> Self {
        Self {
            cpu_model: "Linux Workstation Processor".to_string(),
            cpu_cores: 1,
            cpu_threads: 1,
            os_pretty_name: "Linux".to_string(),
            kernel_version: "Unknown".to_string(),
            has_cpufreq: false,
            min_freq_khz: 1_000_000,
            max_freq_khz: 2_000_000,
            dial_frequencies_khz: [
                1_000_000, 1_100_000, 1_200_000, 1_300_000, 1_400_000,
                1_500_000, 1_600_000, 1_700_000, 1_800_000, 2_000_000,
            ],
            scaling_governor: "powersave".to_string(),
            has_epp: false,
            display_output: "".to_string(),
            supported_refresh_rates: vec![60],
            min_refresh_hz: 60,
            max_refresh_hz: 60,
            can_switch_hz: false,
            igpu_model: "Integrated Graphics".to_string(),
            has_dgpu: false,
            dgpu_vendor: "none".to_string(),
            dgpu_model: "None".to_string(),
            dgpu_pci_path: None,
            has_fans: false,
            fan_count: 0,
            can_control_pwm: false,
            fan_max_rpm: 0,
            has_battery: false,
            battery_count: 0,
            total_design_wh: 0.0,
            has_eth: false,
            eth_name: "".to_string(),
            has_wifi: false,
            wifi_name: "".to_string(),
            has_sd: false,
        }
    }
}

pub struct HardwareProber;

impl HardwareProber {
    /// Return the cached profile if available, otherwise probe live hardware
    pub fn get_or_probe() -> HardwareProfile {
        {
            let guard = CACHED_PROFILE.read().unwrap();
            if let Some(ref p) = *guard {
                return p.clone();
            }
        }
        let profile = Self::probe();
        let mut guard = CACHED_PROFILE.write().unwrap();
        *guard = Some(profile.clone());
        profile
    }

    /// Force a live real-time re-probe across all subsystems and update cache
    pub fn force_reprobe() -> HardwareProfile {
        let profile = Self::probe();
        let mut guard = CACHED_PROFILE.write().unwrap();
        *guard = Some(profile.clone());
        // Also persist updated profile to user runtime cache
        let _ = Self::save_profile(&profile, false);
        profile
    }

    /// Probe live system hardware interfaces directly
    pub fn probe() -> HardwareProfile {
        let (cpu_model, os_pretty, kernel_ver, cpu_cores, cpu_threads) = Self::probe_host_info();
        let cpu_caps = Self::probe_cpu();
        let display_caps = Self::probe_display();
        let gpu_caps = Self::probe_gpus();
        let cooling_caps = Self::probe_cooling();
        let battery_caps = Self::probe_battery();
        let peripheral_caps = Self::probe_peripherals();

        HardwareProfile {
            cpu_model,
            cpu_cores,
            cpu_threads,
            os_pretty_name: os_pretty,
            kernel_version: kernel_ver,

            has_cpufreq: cpu_caps.0,
            min_freq_khz: cpu_caps.1,
            max_freq_khz: cpu_caps.2,
            dial_frequencies_khz: cpu_caps.3,
            scaling_governor: cpu_caps.4,
            has_epp: cpu_caps.5,

            display_output: display_caps.0,
            supported_refresh_rates: display_caps.1,
            min_refresh_hz: display_caps.2,
            max_refresh_hz: display_caps.3,
            can_switch_hz: display_caps.4,

            igpu_model: gpu_caps.0,
            has_dgpu: gpu_caps.1,
            dgpu_vendor: gpu_caps.2,
            dgpu_model: gpu_caps.3,
            dgpu_pci_path: gpu_caps.4,

            has_fans: cooling_caps.0,
            fan_count: cooling_caps.1,
            can_control_pwm: cooling_caps.2,
            fan_max_rpm: cooling_caps.3,

            has_battery: battery_caps.0,
            battery_count: battery_caps.1,
            total_design_wh: battery_caps.2,

            has_eth: peripheral_caps.0,
            eth_name: peripheral_caps.1,
            has_wifi: peripheral_caps.2,
            wifi_name: peripheral_caps.3,
            has_sd: peripheral_caps.4,
        }
    }

    fn probe_host_info() -> (String, String, String, usize, usize) {
        let mut cpu_model = "Linux Workstation Processor".to_string();
        let mut cpu_threads = 0;
        let mut seen_core_ids = std::collections::HashSet::new();

        if let Ok(cpuinfo) = fs::read_to_string("/proc/cpuinfo") {
            for line in cpuinfo.lines() {
                if line.starts_with("model name") && cpu_model == "Linux Workstation Processor" {
                    if let Some(pos) = line.find(':') {
                        cpu_model = line[pos + 1..].trim().to_string();
                    }
                } else if line.starts_with("processor") {
                    cpu_threads += 1;
                } else if line.starts_with("core id") {
                    if let Some(pos) = line.find(':') {
                        let id = line[pos + 1..].trim();
                        seen_core_ids.insert(id.to_string());
                    }
                }
            }
        }
        let cpu_cores = if !seen_core_ids.is_empty() {
            seen_core_ids.len()
        } else {
            cpu_threads.max(1)
        };
        let final_threads = if cpu_threads == 0 {
            std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1)
        } else {
            cpu_threads
        };

        let mut os_pretty = "Linux".to_string();
        if let Ok(os_rel) = fs::read_to_string("/etc/os-release") {
            for line in os_rel.lines() {
                if line.starts_with("PRETTY_NAME=") {
                    os_pretty = line.trim_start_matches("PRETTY_NAME=")
                        .trim_matches('"')
                        .trim()
                        .to_string();
                    break;
                }
            }
        }

        let kernel_ver = fs::read_to_string("/proc/sys/kernel/osrelease")
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|_| "Unknown Kernel".to_string());

        (cpu_model, os_pretty, kernel_ver, cpu_cores, final_threads)
    }

    fn probe_cpu() -> (bool, u32, u32, [u32; 10], String, bool) {
        let mut min_freq: Option<u32> = None;
        let mut max_freq: Option<u32> = None;

        // Iterate across all CPU cores & policies to capture true package limits (handles P/E hybrid cores & VMs)
        for i in 0..256 {
            let core_dir = PathBuf::from(format!("/sys/devices/system/cpu/cpu{}/cpufreq", i));
            let policy_dir = PathBuf::from(format!("/sys/devices/system/cpu/cpufreq/policy{}", i));
            let active_dir = if core_dir.exists() {
                Some(core_dir)
            } else if policy_dir.exists() {
                Some(policy_dir)
            } else {
                None
            };

            if let Some(dir) = active_dir {
                // Probe core max freq (checks AMD P-State boost max, then standard cpuinfo/scaling max)
                let cur_max = fs::read_to_string(dir.join("amd_pstate_max_freq"))
                    .or_else(|_| fs::read_to_string(dir.join("cpuinfo_max_freq")))
                    .or_else(|_| fs::read_to_string(dir.join("scaling_max_freq")))
                    .ok()
                    .and_then(|s| s.trim().parse::<u32>().ok());

                if let Some(m) = cur_max {
                    max_freq = Some(max_freq.map_or(m, |prev| prev.max(m)));
                }

                // Probe core min freq
                let cur_min = fs::read_to_string(dir.join("cpuinfo_min_freq"))
                    .or_else(|_| fs::read_to_string(dir.join("scaling_min_freq")))
                    .ok()
                    .and_then(|s| s.trim().parse::<u32>().ok());

                if let Some(m) = cur_min {
                    min_freq = Some(min_freq.map_or(m, |prev| prev.min(m)));
                }
            } else if i > 0 && min_freq.is_some() {
                break;
            }
        }

        let has_cpufreq = min_freq.is_some() && max_freq.is_some();
        let (f_min, f_max) = match (min_freq, max_freq) {
            (Some(mn), Some(mx)) if mx > mn => (mn, mx),
            _ => (1500000, 4550000), // Default fallback
        };

        // Linear interpolation across 10 dial steps
        let mut dial_freqs = [0u32; 10];
        let step = (f_max.saturating_sub(f_min)) as f32 / 9.0;
        for i in 0..10 {
            dial_freqs[i] = (f_min as f32 + i as f32 * step).round() as u32;
        }

        let gov = fs::read_to_string("/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor")
            .or_else(|_| fs::read_to_string("/sys/devices/system/cpu/cpufreq/policy0/scaling_governor"))
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|_| "powersave".to_string());

        let has_epp = Path::new("/sys/devices/system/cpu/cpu0/cpufreq/energy_performance_preference").exists()
            || Path::new("/sys/devices/system/cpu/cpufreq/policy0/energy_performance_preference").exists();

        (has_cpufreq, f_min, f_max, dial_freqs, gov, has_epp)
    }

    fn probe_display() -> (String, Vec<u32>, u32, u32, bool) {
        let mut output_name = "eDP-1".to_string();
        let mut rates_set = std::collections::BTreeSet::new();

        // 1. Try kscreen-doctor (Wayland / Plasma)
        let mut cmd = Command::new("kscreen-doctor");
        cmd.arg("-o");
        crate::DisplayController::configure_env(&mut cmd);

        if let Ok(out) = cmd.output() {
            if out.status.success() {
                let stdout = String::from_utf8_lossy(&out.stdout);
                let mut in_active_output = false;
                for line in stdout.lines() {
                    let trimmed = line.trim();
                    if line.starts_with("Output:") {
                        let parts: Vec<&str> = line.split_whitespace().collect();
                        if parts.len() >= 3 {
                            let name = parts[2];
                            if name.starts_with("eDP") || name.starts_with("LVDS") || name.starts_with("DP") || name.starts_with("HDMI") {
                                output_name = name.to_string();
                                in_active_output = true;
                            }
                        }
                    } else if in_active_output && trimmed.starts_with("Modes:") {
                        // Modes format: 1:1920x1080@60.00*! 2:1920x1080@40.00 ...
                        let modes_content = trimmed.trim_start_matches("Modes:").trim();
                        for token in modes_content.split_whitespace() {
                            if let Some(at_pos) = token.find('@') {
                                let after_at = &token[at_pos + 1..];
                                let clean_num: String = after_at
                                    .chars()
                                    .take_while(|c| c.is_ascii_digit() || *c == '.')
                                    .collect();
                                if let Ok(hz_f) = clean_num.parse::<f32>() {
                                    let rounded = hz_f.round() as u32;
                                    if rounded >= 30 && rounded <= 480 {
                                        rates_set.insert(rounded);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        // 2. Fallback to DRM sysfs if rates_set is empty
        if rates_set.is_empty() {
            let mut is_embedded = false;
            if let Ok(entries) = fs::read_dir("/sys/class/drm") {
                for entry in entries.flatten() {
                    let p = entry.path();
                    let name = entry.file_name();
                    let name_str = name.to_string_lossy();
                    if name_str.starts_with("card") && (name_str.contains("-eDP") || name_str.contains("-HDMI") || name_str.contains("-DP") || name_str.contains("-LVDS")) {
                        let status_file = p.join("status");
                        if let Ok(st) = fs::read_to_string(&status_file) {
                            if st.trim() == "connected" {
                                if let Some(dash_pos) = name_str.find('-') {
                                    output_name = name_str[dash_pos + 1..].to_string();
                                    if output_name.starts_with("eDP") || output_name.starts_with("LVDS") {
                                        is_embedded = true;
                                    }
                                }
                                break;
                            }
                        }
                    }
                }
            }
            // Conservative fallback rates: 60Hz default; 40Hz only for embedded laptop panels
            if is_embedded || output_name.starts_with("eDP") || output_name.starts_with("LVDS") {
                rates_set.insert(40);
            }
            rates_set.insert(60);
        }

        let supported_rates: Vec<u32> = rates_set.into_iter().collect();
        let min_hz = *supported_rates.first().unwrap_or(&60);
        let max_hz = *supported_rates.last().unwrap_or(&60);
        let can_switch = supported_rates.len() > 1;

        (output_name, supported_rates, min_hz, max_hz, can_switch)
    }

    fn resolve_gpu_model(bdf: &str, vendor: &str, is_dgpu: bool) -> String {
        // 1. Try reading NVIDIA driver GPU info directly if NVIDIA
        if vendor == "0x10de" {
            if let Ok(entries) = fs::read_dir("/proc/driver/nvidia/gpus") {
                for entry in entries.flatten() {
                    let info_path = entry.path().join("information");
                    if let Ok(content) = fs::read_to_string(info_path) {
                        for line in content.lines() {
                            if line.starts_with("Model:") {
                                if let Some(pos) = line.find(':') {
                                    let model = line[pos + 1..].trim();
                                    if !model.is_empty() {
                                        return model.to_string();
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        // 2. Try lspci -s <bdf>
        let clean_bdf = bdf.trim_start_matches("0000:");
        let mut cmd = Command::new("lspci");
        cmd.args(["-s", clean_bdf]);
        if let Ok(output) = cmd.output() {
            if output.status.success() {
                let s = String::from_utf8_lossy(&output.stdout);
                if let Some(line) = s.lines().next() {
                    if let (Some(b_start), Some(b_end)) = (line.rfind('['), line.rfind(']')) {
                        if b_end > b_start {
                            let bracket_name = &line[b_start + 1..b_end];
                            if vendor == "0x10de" && !bracket_name.to_lowercase().contains("nvidia") {
                                return format!("NVIDIA {}", bracket_name);
                            } else if vendor == "0x1002" && !bracket_name.to_lowercase().contains("amd") && !bracket_name.to_lowercase().contains("radeon") {
                                return format!("AMD Radeon {}", bracket_name);
                            } else if vendor == "0x8086" && !bracket_name.to_lowercase().contains("intel") {
                                return format!("Intel {}", bracket_name);
                            }
                            return bracket_name.to_string();
                        }
                    }
                    if let Some(pos) = line.find(':') {
                        let after_first = &line[pos + 1..];
                        if let Some(pos2) = after_first.find(':') {
                            let raw_name = after_first[pos2 + 1..].trim();
                            if !raw_name.is_empty() {
                                return raw_name.to_string();
                            }
                        }
                    }
                }
            }
        }

        // 3. Dynamic vendor fallback
        match vendor {
            "0x10de" => "NVIDIA Discrete GPU".to_string(),
            "0x1002" => if is_dgpu { "AMD Radeon Discrete GPU".to_string() } else { "AMD Radeon Graphics".to_string() },
            "0x8086" => if is_dgpu { "Intel Arc Discrete GPU".to_string() } else { "Intel Graphics".to_string() },
            _ => if is_dgpu { "Discrete Graphics".to_string() } else { "Integrated Graphics".to_string() },
        }
    }

    fn probe_gpus() -> (String, bool, String, String, Option<String>) {
        let mut igpu_model = "Integrated Graphics".to_string();
        let mut dgpu_found = false;
        let mut dgpu_vendor = "none".to_string();
        let mut dgpu_model = "None (iGPU Only)".to_string();
        let mut dgpu_pci_path = None;

        let pci_dir = Path::new("/sys/bus/pci/devices");
        if let Ok(entries) = fs::read_dir(pci_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if let Ok(class_str) = fs::read_to_string(p.join("class")) {
                    let trimmed_class = class_str.trim();
                    // Class 0x0300 (VGA controller) or 0x0302 (3D controller)
                    if trimmed_class.starts_with("0x0300") || trimmed_class.starts_with("0x0302") {
                        let vendor = fs::read_to_string(p.join("vendor"))
                            .unwrap_or_default()
                            .trim()
                            .to_ascii_lowercase();
                        let boot_vga = fs::read_to_string(p.join("boot_vga"))
                            .map(|s| s.trim() == "1")
                            .unwrap_or(false);

                        let bdf = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                        let dev_path_str = p.to_string_lossy().to_string();

                        if vendor == "0x10de" {
                            // NVIDIA Discrete GPU
                            dgpu_found = true;
                            dgpu_vendor = "nvidia".to_string();
                            dgpu_model = Self::resolve_gpu_model(&bdf, &vendor, true);
                            dgpu_pci_path = Some(dev_path_str);
                        } else if vendor == "0x1002" {
                            // AMD GPU
                            if boot_vga || !dgpu_found {
                                igpu_model = Self::resolve_gpu_model(&bdf, &vendor, false);
                            } else {
                                dgpu_found = true;
                                dgpu_vendor = "amd".to_string();
                                dgpu_model = Self::resolve_gpu_model(&bdf, &vendor, true);
                                dgpu_pci_path = Some(dev_path_str);
                            }
                        } else if vendor == "0x8086" {
                            // Intel GPU
                            if boot_vga || !dgpu_found {
                                igpu_model = Self::resolve_gpu_model(&bdf, &vendor, false);
                            } else {
                                dgpu_found = true;
                                dgpu_vendor = "intel".to_string();
                                dgpu_model = Self::resolve_gpu_model(&bdf, &vendor, true);
                                dgpu_pci_path = Some(dev_path_str);
                            }
                        }
                    }
                }
            }
        }

        (igpu_model, dgpu_found, dgpu_vendor, dgpu_model, dgpu_pci_path)
    }

    fn probe_peripherals() -> (bool, String, bool, String, bool) {
        let mut has_eth = false;
        let mut eth_name = "Ethernet".to_string();
        let mut has_wifi = false;
        let mut wifi_name = "Wi-Fi".to_string();
        let mut has_sd = false;

        // 1. Scan network interfaces
        if let Ok(entries) = fs::read_dir("/sys/class/net") {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name == "lo" || name.starts_with("docker") || name.starts_with("br-") || name.starts_with("veth") {
                    continue;
                }
                let p = entry.path();
                let is_wireless = p.join("wireless").exists() || p.join("phy80211").exists();
                let has_device = p.join("device").exists();

                if is_wireless {
                    has_wifi = true;
                    wifi_name = format!("Wi-Fi ({})", name);
                } else if has_device && !has_eth {
                    has_eth = true;
                    eth_name = format!("Eth ({})", name);
                }
            }
        }

        // 2. Scan PCI bus for SD Card Reader
        if let Ok(entries) = fs::read_dir("/sys/bus/pci/devices") {
            for entry in entries.flatten() {
                let p = entry.path();
                if let Ok(class_str) = fs::read_to_string(p.join("class")) {
                    let trimmed = class_str.trim();
                    if trimmed.starts_with("0xff00") || trimmed.starts_with("0x0805") {
                        has_sd = true;
                        break;
                    }
                }
            }
        }

        (has_eth, eth_name, has_wifi, wifi_name, has_sd)
    }

    fn probe_cooling() -> (bool, usize, bool, u32) {
        let mut fan_count = 0;
        let mut can_control_pwm = false;
        let max_rpm = 5800;

        // Check platform and hwmon devices
        if let Ok(entries) = fs::read_dir("/sys/class/hwmon") {
            for entry in entries.flatten() {
                let p = entry.path();
                for i in 1..=8 {
                    if p.join(format!("fan{}_input", i)).exists() {
                        fan_count += 1;
                    }
                }
                // Check if pwm1 exists and is writable
                let pwm1 = p.join("pwm1");
                if pwm1.exists() {
                    if let Ok(meta) = fs::metadata(&pwm1) {
                        let perms = meta.permissions();
                        // If writable by anyone or wheel
                        can_control_pwm = !perms.readonly();
                    }
                }
            }
        }

        let has_fans = fan_count > 0;
        (has_fans, fan_count, can_control_pwm, max_rpm)
    }

    fn probe_battery() -> (bool, usize, f32) {
        let mut bat_count = 0;
        let mut total_wh = 0.0;

        if let Ok(entries) = fs::read_dir("/sys/class/power_supply") {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let name_str = name.to_string_lossy();
                if name_str.starts_with("BAT") {
                    bat_count += 1;
                    let p = entry.path();
                    let energy = fs::read_to_string(p.join("energy_full"))
                        .or_else(|_| fs::read_to_string(p.join("energy_full_design")))
                        .ok()
                        .and_then(|s| s.trim().parse::<f32>().ok())
                        .map(|uwh| uwh / 1_000_000.0)
                        .unwrap_or(0.0);
                    total_wh += energy;
                }
            }
        }

        let has_battery = bat_count > 0;
        (has_battery, bat_count, (total_wh * 10.0).round() / 10.0)
    }

    /// Save profile to disk (system-wide `/etc/op-workstation/` or user `~/.config/op/`)
    pub fn save_profile(profile: &HardwareProfile, systemwide: bool) -> Result<PathBuf, String> {
        let path = if systemwide {
            PathBuf::from("/etc/op-workstation/hardware_profile.json")
        } else {
            crate::get_config_dir().join("hardware_profile.json")
        };

        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }

        let json = serde_json::to_string_pretty(profile)
            .map_err(|e| format!("Serialization error: {}", e))?;

        fs::write(&path, json)
            .map_err(|e| format!("Failed to write hardware profile to {:?}: {}", path, e))?;

        Ok(path)
    }

    /// Load cached profile from disk if present
    pub fn load_profile() -> Option<HardwareProfile> {
        let user_path = crate::get_config_dir().join("hardware_profile.json");
        if user_path.exists() {
            if let Ok(content) = fs::read_to_string(&user_path) {
                if let Ok(p) = serde_json::from_str::<HardwareProfile>(&content) {
                    return Some(p);
                }
            }
        }

        let sys_path = PathBuf::from("/etc/op-workstation/hardware_profile.json");
        if sys_path.exists() {
            if let Ok(content) = fs::read_to_string(&sys_path) {
                if let Ok(p) = serde_json::from_str::<HardwareProfile>(&content) {
                    return Some(p);
                }
            }
        }

        None
    }
}
