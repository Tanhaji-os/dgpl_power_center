use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use ksni::{
    menu::{CheckmarkItem, MenuItem, StandardItem, SubMenu},
    ToolTip, Tray,
};
use op_core::{
    DisplayController, FanController, GpuController, HardwareProber, HibernationController, HibernationMode,
    PcieController, PowerController, SensorController, TelemetryCollector, DIAL_CONFIGS,
};

static LAST_HOVER_EPOCH_MS: AtomicU64 = AtomicU64::new(0);
static LAST_GUI_LAUNCH_MS: AtomicU64 = AtomicU64::new(0);

pub struct OpTray {
    pub ac_online: bool,
    pub battery_percent: u8,
    pub fan_is_turbo: bool,
    pub dial_level: Option<u8>,
    pub dial_name: String,
    pub power_policy: String,
    pub est_watts: String,
    pub discharge_watts: f32,
    pub est_time_str: String,
    pub est_end_clock: String,
    pub energy_summary_str: String,
    pub cpu_temp_c: f32,
    pub display_hz: String,
    pub display_override: String,
    pub fan_mode: String,
    pub fan_watts: f32,
    pub cpu_rpm: u32,
    pub gpu_rpm: u32,
    pub is_d3cold: bool,
    pub active_gpu_apps: usize,
}

impl OpTray {
    pub fn new() -> Self {
        // Enforce user saved hardware privacy and PCIe policies on startup
        let _ = SensorController::enforce_saved_policies();
        let _ = PcieController::enforce_saved_policies();

        // Enforce auto power sync on tray startup
        if PowerController::get_power_policy() == "auto" {
            let _ = PowerController::sync_auto_power();
        }

        let is_ac = PowerController::is_ac_online();
        let initial_level = PowerController::detect_current_dial_level().unwrap_or(if is_ac { 10 } else { 1 });
        let initial_name = DIAL_CONFIGS.get((initial_level.saturating_sub(1)) as usize)
            .map(|c| c.name.to_string())
            .unwrap_or_else(|| "Custom".to_string());

        let mut tray = Self {
            ac_online: is_ac,
            battery_percent: 50,
            fan_is_turbo: false,
            dial_level: Some(initial_level),
            dial_name: initial_name,
            power_policy: PowerController::get_power_policy(),
            est_watts: "~ 5.0W".to_string(),
            discharge_watts: 0.0,
            est_time_str: "Calculating...".to_string(),
            est_end_clock: "Unknown".to_string(),
            energy_summary_str: "0.0 / 0.0 Wh".to_string(),
            cpu_temp_c: 45.0,
            display_hz: "60".to_string(),
            display_override: "auto".to_string(),
            fan_mode: "Auto (BIOS Curve)".to_string(),
            fan_watts: 0.0,
            cpu_rpm: 0,
            gpu_rpm: 0,
            is_d3cold: true,
            active_gpu_apps: 0,
        };
        tray.update_power_state();
        tray
    }

    /// Mark user hover/inspection active and wake up the event loop for live updates
    pub fn mark_hover_active() {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        LAST_HOVER_EPOCH_MS.store(now, Ordering::Relaxed);
        crate::wake_up_loop();
    }

    /// Check if user has actively hovered/inspected the tray within the last 1.5 seconds
    pub fn is_hover_active() -> bool {
        let last = LAST_HOVER_EPOCH_MS.load(Ordering::Relaxed);
        if last == 0 {
            return false;
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        now.saturating_sub(last) < 1500
    }

    /// Refresh cached power state for icon, tooltip, and menu display; returns true if state changed
    pub fn update_power_state(&mut self) -> bool {
        let telem = TelemetryCollector::collect();
        let pwr = &telem.power;
        let (cpu_rpm, gpu_rpm, fan_mode, fan_watts) = if let Some(ref f) = telem.fan {
            (f.cpu_rpm, f.gpu_rpm, f.mode.clone(), f.est_power_watts)
        } else {
            (0, 0, "Unknown".to_string(), 0.0)
        };

        let fan_is_turbo = fan_mode.contains("Max") || fan_mode.contains("Turbo");
        let is_d3 = telem.gpu.is_d3cold;

        let override_setting = DisplayController::get_override_setting();
        let power_policy = PowerController::get_power_policy();

        // Event-driven auto power sync: only enforce hardware registers on state transition (AC/battery switch or policy change)
        if power_policy == "auto" && (self.ac_online != pwr.ac_online || self.power_policy != power_policy) {
            let _ = PowerController::resolve_and_sync_power(true);
        }

        let changed = self.ac_online != pwr.ac_online
            || self.battery_percent != pwr.battery_percent
            || self.dial_level != pwr.level
            || self.power_policy != power_policy
            || self.display_hz != telem.display_hz
            || self.display_override != override_setting
            || self.fan_is_turbo != fan_is_turbo
            || self.is_d3cold != is_d3
            || (self.discharge_watts - pwr.discharge_watts).abs() > 0.3
            || (self.cpu_temp_c - telem.cpu_temp_c).abs() > 1.0;

        self.ac_online = pwr.ac_online;
        self.battery_percent = pwr.battery_percent;
        self.fan_is_turbo = fan_is_turbo;
        self.dial_level = pwr.level;
        self.dial_name = pwr.level_name.clone();
        self.power_policy = power_policy;
        self.est_watts = pwr.level
            .and_then(|l| DIAL_CONFIGS.get((l.saturating_sub(1)) as usize).map(|c| c.est_watts.to_string()))
            .unwrap_or_else(|| "~ 5.0W".to_string());
        self.discharge_watts = pwr.discharge_watts;
        self.est_time_str = pwr.est_time_str();
        self.est_end_clock = pwr.est_end_clock.clone();
        self.energy_summary_str = pwr.energy_summary_str();
        self.cpu_temp_c = telem.cpu_temp_c;
        self.display_hz = telem.display_hz;
        self.display_override = override_setting;
        self.fan_mode = fan_mode;
        self.fan_watts = fan_watts;
        self.cpu_rpm = cpu_rpm;
        self.gpu_rpm = gpu_rpm;
        self.is_d3cold = is_d3;
        self.active_gpu_apps = telem.gpu.active_processes.len();

        changed
    }

    pub fn format_runtime_str(pwr: &op_core::PowerStatus) -> String {
        pwr.est_time_str()
    }

    pub fn launch_gui() {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        let last = LAST_GUI_LAUNCH_MS.load(Ordering::Relaxed);
        if now.saturating_sub(last) < 1000 {
            // Debounce: prevent rapid multi-window spamming
            return;
        }
        LAST_GUI_LAUNCH_MS.store(now, Ordering::Relaxed);

        let exe = std::env::current_exe().unwrap_or_else(|_| std::path::PathBuf::from("/usr/local/bin/op"));
        let mut cmd = Command::new(exe);
        cmd.arg("gui");
        DisplayController::configure_env(&mut cmd);

        match cmd.spawn() {
            Ok(child) => {
                println!("🖼️ Launched GUI instance with PID {}", child.id());
            }
            Err(e) => {
                eprintln!("❌ Failed to spawn GUI from tray: {}", e);
            }
        }
    }
}

impl Tray for OpTray {
    const MENU_ON_ACTIVATE: bool = false;

    fn id(&self) -> String {
        "op-power-tray".to_string()
    }

    fn title(&self) -> String {
        "OP Power Control Center".to_string()
    }

    fn icon_name(&self) -> String {
        if self.fan_is_turbo {
            return "sensors-fan-symbolic".to_string();
        }
        "preferences-system-power-symbolic".to_string()
    }

    fn tool_tip(&self) -> ToolTip {
        let hw = HardwareProber::get_or_probe();
        let gpu_str = if !hw.has_dgpu {
            "iGPU Only (0.0W dGPU)".to_string()
        } else if self.is_d3cold {
            "D3cold (0.0W Sleep)".to_string()
        } else {
            "D0 (Active)".to_string()
        };
        let lvl = self.dial_level.unwrap_or(5);

        let time_line = if !hw.has_battery {
            "🔌 Continuous AC Mains (Desktop)".to_string()
        } else if self.est_end_clock == "Fully Charged"
            || self.est_end_clock == "AC Plugged In"
            || self.est_end_clock == "Calculating..."
            || self.est_end_clock.is_empty()
        {
            format!("⏱️ {}", self.est_time_str)
        } else {
            format!("⏱️ {} · {}", self.est_time_str, self.est_end_clock)
        };

        let display_mode_desc = if !hw.can_switch_hz {
            format!("{} Hz (Hardware Fixed)", self.display_hz)
        } else if self.display_override == "auto" {
            format!("{} Hz (Auto Sync: {}Hz Bat / {}Hz AC)", self.display_hz, hw.min_refresh_hz, hw.max_refresh_hz)
        } else {
            format!("{} Hz (Manual Lock)", self.display_hz)
        };

        let power_line = if hw.has_battery {
            format!("🔋 Battery: {} · {:.1} W\n{}\n", self.energy_summary_str, self.discharge_watts, time_line)
        } else {
            "🔌 Power Source: Continuous AC Mains (Desktop)\n".to_string()
        };

        let fan_line = if hw.has_fans {
            format!("🌪️ Fans: {} (CPU: {} RPM, GPU: {} RPM · {:.1} W)\n", self.fan_mode, self.cpu_rpm, self.gpu_rpm, self.fan_watts)
        } else {
            "🌪️ Cooling: Passive Fanless Chassis\n".to_string()
        };

        ToolTip {
            icon_name: self.icon_name(),
            icon_pixmap: Vec::new(),
            title: "👑 OP Workstation Cockpit".to_string(),
            description: format!(
                "⚡ Power: Level {} ({})\n{}{}🌡️ CPU: {:.1}°C | 🎮 GPU: {}\n{}🖥️ Display: {}",
                lvl,
                self.dial_name,
                power_line,
                "",
                self.cpu_temp_c,
                gpu_str,
                fan_line,
                display_mode_desc
            ),
        }
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        // Left click launches Native Slint GUI Window
        Self::launch_gui();
    }

    fn menu_about_to_show(&mut self) {
        self.update_power_state();
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let hw = HardwareProber::get_or_probe();
        let lvl = self.dial_level.unwrap_or(5);
        let mut items: Vec<MenuItem<Self>> = Vec::new();

        // 1. Header info items
        items.push(
            StandardItem {
                label: format!(
                    "👑 OP Cockpit — Level {} ({})",
                    lvl,
                    self.dial_name
                ),
                enabled: false,
                ..Default::default()
            }
            .into(),
        );

        if hw.has_battery {
            let header_time = if self.est_end_clock == "Fully Charged"
                || self.est_end_clock == "AC Plugged In"
                || self.est_end_clock == "Calculating..."
                || self.est_end_clock.is_empty()
            {
                self.est_time_str.clone()
            } else {
                format!("{} ({})", self.est_time_str, self.est_end_clock)
            };

            items.push(
                StandardItem {
                    label: format!(
                        "🔋 {} · {:.1} W · ⏱️ {}",
                        self.energy_summary_str,
                        self.discharge_watts,
                        header_time
                    ),
                    enabled: false,
                    ..Default::default()
                }
                .into(),
            );
        } else {
            items.push(
                StandardItem {
                    label: "🔌 Power Source: Continuous AC Mains (Desktop)".to_string(),
                    enabled: false,
                    ..Default::default()
                }
                .into(),
            );
        }

        items.push(MenuItem::Separator);

        // 2. Power Scaling Dial Submenu
        let mut power_items: Vec<MenuItem<Self>> = Vec::new();

        // 2a. Dynamic Auto Power Policy Checkmark
        let is_auto_power = self.power_policy == "auto";
        let auto_power_label = format!(
            "🔄 Auto Power Sync (Level 10 on AC / Level 1 on Battery · Live: Level {})",
            lvl
        );
        power_items.push(
            CheckmarkItem {
                label: auto_power_label,
                checked: is_auto_power,
                activate: Box::new(|this: &mut Self| {
                    let _ = PowerController::set_power_policy("auto");
                    this.update_power_state();
                }),
                ..Default::default()
            }
            .into(),
        );
        power_items.push(MenuItem::Separator);

        // Quick presets
        let min_hz_str = hw.min_refresh_hz.to_string();
        let max_hz_str = hw.max_refresh_hz.to_string();
        let max_freq_str = PowerController::get_dynamic_freq_str(10);

        let min_hz_clone = min_hz_str.clone();
        power_items.push(
            StandardItem {
                label: format!("🌙 Ultra-Saving Preset (Level 1, {}Hz, Silent Fans)", min_hz_str),
                activate: Box::new(move |this: &mut Self| {
                    let _ = PowerController::set_dial(1);
                    let _ = DisplayController::set_refresh_rate(&min_hz_clone);
                    let _ = FanController::set_silent();
                    this.update_power_state();
                }),
                ..Default::default()
            }
            .into(),
        );
        power_items.push(
            StandardItem {
                label: "🔄 Dynamic Auto Profile (Level 5, Auto Fans)".to_string(),
                activate: Box::new(|this: &mut Self| {
                    let _ = PowerController::set_dial(5);
                    let _ = DisplayController::set_refresh_rate("auto");
                    let _ = FanController::set_auto();
                    this.update_power_state();
                }),
                ..Default::default()
            }
            .into(),
        );
        let max_hz_clone1 = max_hz_str.clone();
        power_items.push(
            StandardItem {
                label: format!("⚡ Performance Light (Level 6, {}Hz)", max_hz_str),
                activate: Box::new(move |this: &mut Self| {
                    let _ = PowerController::set_dial(6);
                    let _ = DisplayController::set_refresh_rate(&max_hz_clone1);
                    this.update_power_state();
                }),
                ..Default::default()
            }
            .into(),
        );
        let max_hz_clone2 = max_hz_str.clone();
        power_items.push(
            StandardItem {
                label: format!("🚀 AC Max Unleashed (Level 10, {})", max_freq_str),
                activate: Box::new(move |this: &mut Self| {
                    let _ = PowerController::set_dial(10);
                    let _ = DisplayController::set_refresh_rate(&max_hz_clone2);
                    this.update_power_state();
                }),
                ..Default::default()
            }
            .into(),
        );

        power_items.push(MenuItem::Separator);

        // 1-10 Levels
        for cfg in &DIAL_CONFIGS {
            let l = cfg.level;
            let is_cur = self.dial_level == Some(l);
            power_items.push(
                CheckmarkItem {
                    label: format!("Level {}: {} ({})", l, cfg.name, cfg.est_watts),
                    checked: is_cur,
                    activate: Box::new(move |this: &mut Self| {
                        let _ = PowerController::set_dial(l);
                        this.update_power_state();
                    }),
                    ..Default::default()
                }
                .into(),
            );
        }

        items.push(
            SubMenu {
                label: format!("🎛️  Power Scaling Dial (Level {})", lvl),
                submenu: power_items,
                ..Default::default()
            }
            .into(),
        );

        // 3. System Fans Submenu
        if !hw.has_fans {
            items.push(
                StandardItem {
                    label: "🌪️  Cooling: Passive System Cooling (Fanless)".to_string(),
                    enabled: false,
                    ..Default::default()
                }
                .into(),
            );
        } else if !hw.can_control_pwm {
            let fan_items = vec![
                StandardItem {
                    label: format!("Current: CPU {} RPM · GPU {} RPM (~{:.1} W)", self.cpu_rpm, self.gpu_rpm, self.fan_watts),
                    enabled: false,
                    ..Default::default()
                }
                .into(),
                MenuItem::Separator,
                StandardItem {
                    label: "🔒 Controlled Autonomously by BIOS (Read-Only RPM)".to_string(),
                    enabled: false,
                    ..Default::default()
                }
                .into(),
            ];
            items.push(
                SubMenu {
                    label: format!("🌪️  System Fans: {} RPM (BIOS Managed)", self.cpu_rpm.max(self.gpu_rpm)),
                    submenu: fan_items,
                    ..Default::default()
                }
                .into(),
            );
        } else {
            let fan_items = vec![
                StandardItem {
                    label: format!("Current: CPU {} RPM · GPU {} RPM (~{:.1} W)", self.cpu_rpm, self.gpu_rpm, self.fan_watts),
                    enabled: false,
                    ..Default::default()
                }
                .into(),
                MenuItem::Separator,
                CheckmarkItem {
                    label: "🔄 Dynamic Auto (BIOS Curve - pwm1_enable=2)".to_string(),
                    checked: self.fan_mode.contains("Auto"),
                    activate: Box::new(|this: &mut Self| {
                        let _ = FanController::set_auto();
                        this.update_power_state();
                    }),
                    ..Default::default()
                }
                .into(),
                CheckmarkItem {
                    label: "🤫 Silent (0% PWM · 0.0W - pwm1_enable=1)".to_string(),
                    checked: self.fan_mode.contains("Silent") || self.fan_mode.contains("0%"),
                    activate: Box::new(|this: &mut Self| {
                        let _ = FanController::set_silent();
                        this.update_power_state();
                    }),
                    ..Default::default()
                }
                .into(),
                CheckmarkItem {
                    label: "🍃 Quiet (35% PWM · ~0.6W)".to_string(),
                    checked: self.fan_mode.contains("35%"),
                    activate: Box::new(|this: &mut Self| {
                        let _ = FanController::set_percent(35);
                        this.update_power_state();
                    }),
                    ..Default::default()
                }
                .into(),
                CheckmarkItem {
                    label: "⚡ High (70% PWM · ~2.8W)".to_string(),
                    checked: self.fan_mode.contains("70%"),
                    activate: Box::new(|this: &mut Self| {
                        let _ = FanController::set_percent(70);
                        this.update_power_state();
                    }),
                    ..Default::default()
                }
                .into(),
                CheckmarkItem {
                    label: "🌪️ Max Turbo (100% PWM · ~5.0W - pwm1_enable=0)".to_string(),
                    checked: self.fan_mode.contains("Max") || self.fan_mode.contains("Turbo"),
                    activate: Box::new(|this: &mut Self| {
                        let _ = FanController::set_max();
                        this.update_power_state();
                    }),
                    ..Default::default()
                }
                .into(),
            ];

            items.push(
                SubMenu {
                    label: format!("🌪️  Active Cooling ({})", self.fan_mode),
                    submenu: fan_items,
                    ..Default::default()
                }
                .into(),
            );
        }

        // 4. Display Refresh Rate Submenu
        if !hw.can_switch_hz {
            items.push(
                StandardItem {
                    label: format!("🖥️  Display Refresh: {} Hz (Hardware Fixed)", self.display_hz),
                    enabled: false,
                    ..Default::default()
                }
                .into(),
            );
        } else {
            let is_auto = self.display_override == "auto";
            let is_manual_min = self.display_override == min_hz_str;
            let is_manual_max = self.display_override == max_hz_str;

            let auto_label = format!(
                "🔄 Auto Sync Mode (Currently: {} Hz on {} · {}Hz Bat / {}Hz AC)",
                self.display_hz,
                if self.ac_online { "AC" } else { "Battery" },
                min_hz_str,
                max_hz_str
            );

            let min_hz_item = min_hz_str.clone();
            let max_hz_item = max_hz_str.clone();
            let display_items = vec![
                CheckmarkItem {
                    label: auto_label,
                    checked: is_auto,
                    activate: Box::new(|this: &mut Self| {
                        let _ = DisplayController::set_refresh_rate("auto");
                        this.update_power_state();
                    }),
                    ..Default::default()
                }
                .into(),
                MenuItem::Separator,
                CheckmarkItem {
                    label: format!("🔋 {} Hz (Manual Lock - Battery Saver)", min_hz_str),
                    checked: is_manual_min,
                    activate: Box::new(move |this: &mut Self| {
                        let _ = DisplayController::set_refresh_rate(&min_hz_item);
                        this.update_power_state();
                    }),
                    ..Default::default()
                }
                .into(),
                CheckmarkItem {
                    label: format!("⚡ {} Hz (Manual Lock - Smooth Desktop)", max_hz_str),
                    checked: is_manual_max,
                    activate: Box::new(move |this: &mut Self| {
                        let _ = DisplayController::set_refresh_rate(&max_hz_item);
                        this.update_power_state();
                    }),
                    ..Default::default()
                }
                .into(),
            ];

            let display_submenu_label = if is_auto {
                format!("🖥️  Display Refresh Rate ({} Hz · Auto Sync Active)", self.display_hz)
            } else {
                format!("🖥️  Display Refresh Rate ({} Hz · Manual Lock)", self.display_hz)
            };

            items.push(
                SubMenu {
                    label: display_submenu_label,
                    submenu: display_items,
                    ..Default::default()
                }
                .into(),
            );
        }

        // 5. Discrete GPU Submenu
        if !hw.has_dgpu {
            items.push(
                StandardItem {
                    label: "🎮 Graphics: Integrated GPU Only (Zero Discrete Drain)".to_string(),
                    enabled: false,
                    ..Default::default()
                }
                .into(),
            );
        } else {
            let gpu_state_label = if self.is_d3cold {
                "💤 State: D3cold (0.0W Power Cut)"
            } else {
                "⚡ State: D0 Active (~4.1W Idle)"
            };

            let gpu_items = vec![
                StandardItem {
                    label: gpu_state_label.to_string(),
                    enabled: false,
                    ..Default::default()
                }
                .into(),
                StandardItem {
                    label: format!("Active Compute Apps: {}", self.active_gpu_apps),
                    enabled: false,
                    ..Default::default()
                }
                .into(),
                MenuItem::Separator,
                StandardItem {
                    label: "🛡️ Force Clean to D3cold (Cut GPU Power to 0.0W)".to_string(),
                    activate: Box::new(|this: &mut Self| {
                        let _ = GpuController::clean_sleep();
                        this.update_power_state();
                    }),
                    ..Default::default()
                }
                .into(),
            ];

            items.push(
                SubMenu {
                    label: format!("🎮 Discrete GPU ({}: {})", hw.dgpu_model, if self.is_d3cold { "0.0W" } else { "Active" }),
                    submenu: gpu_items,
                    ..Default::default()
                }
                .into(),
            );
        }

        items.push(MenuItem::Separator);

        // 6. Hardware Privacy & Sensor Shield Submenu
        let sensor_st = SensorController::get_status();
        let mic_label = format!("🎤 Microphone: {}", if sensor_st.mic_muted { "🔴 Muted (0.0W)" } else { "🟢 Active" });
        let cam_label = format!("📷 Webcam: {}", if sensor_st.camera_killed { "🛡️ Killed (0.0W)" } else { "🟢 Active" });
        let loc_label = format!("📍 Geolocation: {}", if sensor_st.location_blocked { "🛑 Blocked (0.0W)" } else { "🌐 Active" });
        let bt_label = format!("📶 Bluetooth: {}", if sensor_st.bluetooth_off { "🛑 Radio Off (0.0W)" } else { "⚡ Active" });

        let shield_items = vec![
            // Mic
            SubMenu {
                label: mic_label,
                submenu: vec![
                    CheckmarkItem {
                        label: "🔴 Mute (0.0W / Privacy)".to_string(),
                        checked: sensor_st.mic_policy == "disabled",
                        activate: Box::new(|this: &mut Self| {
                            let _ = SensorController::set_mic_policy("disabled");
                            this.update_power_state();
                        }),
                        ..Default::default()
                    }.into(),
                    CheckmarkItem {
                        label: "🟢 Enable Active".to_string(),
                        checked: sensor_st.mic_policy == "enabled",
                        activate: Box::new(|this: &mut Self| {
                            let _ = SensorController::set_mic_policy("enabled");
                            this.update_power_state();
                        }),
                        ..Default::default()
                    }.into(),
                    CheckmarkItem {
                        label: "🔄 Auto-Mute on Battery".to_string(),
                        checked: sensor_st.mic_policy == "auto",
                        activate: Box::new(|this: &mut Self| {
                            let _ = SensorController::set_mic_policy("auto");
                            this.update_power_state();
                        }),
                        ..Default::default()
                    }.into(),
                ],
                ..Default::default()
            }.into(),
            // Camera
            SubMenu {
                label: cam_label,
                submenu: vec![
                    CheckmarkItem {
                        label: "🛡️ Hardware Kill (Unbind 0.0W)".to_string(),
                        checked: sensor_st.camera_policy == "disabled",
                        activate: Box::new(|this: &mut Self| {
                            let _ = SensorController::set_camera_policy("disabled");
                            this.update_power_state();
                        }),
                        ..Default::default()
                    }.into(),
                    CheckmarkItem {
                        label: "🟢 Enable Active".to_string(),
                        checked: sensor_st.camera_policy == "enabled",
                        activate: Box::new(|this: &mut Self| {
                            let _ = SensorController::set_camera_policy("enabled");
                            this.update_power_state();
                        }),
                        ..Default::default()
                    }.into(),
                    CheckmarkItem {
                        label: "🔄 Auto Kill on Battery".to_string(),
                        checked: sensor_st.camera_policy == "auto",
                        activate: Box::new(|this: &mut Self| {
                            let _ = SensorController::set_camera_policy("auto");
                            this.update_power_state();
                        }),
                        ..Default::default()
                    }.into(),
                ],
                ..Default::default()
            }.into(),
            // Location
            SubMenu {
                label: loc_label,
                submenu: vec![
                    CheckmarkItem {
                        label: "🛑 Block (0.0W / Privacy)".to_string(),
                        checked: sensor_st.location_policy == "disabled",
                        activate: Box::new(|this: &mut Self| {
                            let _ = SensorController::set_location_policy("disabled");
                            this.update_power_state();
                        }),
                        ..Default::default()
                    }.into(),
                    CheckmarkItem {
                        label: "🌐 Allow Active".to_string(),
                        checked: sensor_st.location_policy == "enabled",
                        activate: Box::new(|this: &mut Self| {
                            let _ = SensorController::set_location_policy("enabled");
                            this.update_power_state();
                        }),
                        ..Default::default()
                    }.into(),
                    CheckmarkItem {
                        label: "🔄 Auto-Block on Battery".to_string(),
                        checked: sensor_st.location_policy == "auto",
                        activate: Box::new(|this: &mut Self| {
                            let _ = SensorController::set_location_policy("auto");
                            this.update_power_state();
                        }),
                        ..Default::default()
                    }.into(),
                ],
                ..Default::default()
            }.into(),
            // Bluetooth
            SubMenu {
                label: bt_label,
                submenu: vec![
                    CheckmarkItem {
                        label: "🛑 Turn Radio Off (0.0W)".to_string(),
                        checked: sensor_st.bluetooth_policy == "disabled",
                        activate: Box::new(|this: &mut Self| {
                            let _ = SensorController::set_bluetooth_policy("disabled");
                            this.update_power_state();
                        }),
                        ..Default::default()
                    }.into(),
                    CheckmarkItem {
                        label: "⚡ Enable Radio Active".to_string(),
                        checked: sensor_st.bluetooth_policy == "enabled",
                        activate: Box::new(|this: &mut Self| {
                            let _ = SensorController::set_bluetooth_policy("enabled");
                            this.update_power_state();
                        }),
                        ..Default::default()
                    }.into(),
                    CheckmarkItem {
                        label: "🔄 Auto-Off on Battery".to_string(),
                        checked: sensor_st.bluetooth_policy == "auto",
                        activate: Box::new(|this: &mut Self| {
                            let _ = SensorController::set_bluetooth_policy("auto");
                            this.update_power_state();
                        }),
                        ..Default::default()
                    }.into(),
                ],
                ..Default::default()
            }.into(),
        ];

        items.push(
            SubMenu {
                label: "🛡️ Hardware Privacy & Sensor Shield".to_string(),
                submenu: shield_items,
                ..Default::default()
            }.into()
        );

        // 7. Granular PCIe Slots Submenu
        let pcie_devs = PcieController::list_devices();
        let mut pcie_items = Vec::new();
        for dev in pcie_devs {
            let d_id = dev.id.clone();
            let sub = match d_id.as_str() {
                "eth" => vec![
                    CheckmarkItem {
                        label: "🔄 Active on Plug (Smart PnP)".to_string(),
                        checked: dev.policy == "auto_plug",
                        activate: Box::new(|this: &mut Self| {
                            let _ = PcieController::set_eth_policy("auto_plug");
                            this.update_power_state();
                        }),
                        ..Default::default()
                    }.into(),
                    CheckmarkItem {
                        label: "⚡ Full 1000 Mbps Power".to_string(),
                        checked: dev.policy == "full_power",
                        activate: Box::new(|this: &mut Self| {
                            let _ = PcieController::set_eth_policy("full_power");
                            this.update_power_state();
                        }),
                        ..Default::default()
                    }.into(),
                    CheckmarkItem {
                        label: "🍃 Eco (D3hot Standby)".to_string(),
                        checked: dev.policy == "eco",
                        activate: Box::new(|this: &mut Self| {
                            let _ = PcieController::set_eth_policy("eco");
                            this.update_power_state();
                        }),
                        ..Default::default()
                    }.into(),
                    CheckmarkItem {
                        label: "🛑 Hardware Unbind (0.0W)".to_string(),
                        checked: dev.policy == "disabled",
                        activate: Box::new(|this: &mut Self| {
                            let _ = PcieController::set_eth_policy("disabled");
                            this.update_power_state();
                        }),
                        ..Default::default()
                    }.into(),
                ],
                "sd" => vec![
                    CheckmarkItem {
                        label: "🔄 Auto Standby (Active on Insert)".to_string(),
                        checked: dev.policy == "auto_plug",
                        activate: Box::new(|this: &mut Self| {
                            let _ = PcieController::set_sd_policy("auto_plug");
                            this.update_power_state();
                        }),
                        ..Default::default()
                    }.into(),
                    CheckmarkItem {
                        label: "⚡ Full Power Active".to_string(),
                        checked: dev.policy == "full_power",
                        activate: Box::new(|this: &mut Self| {
                            let _ = PcieController::set_sd_policy("full_power");
                            this.update_power_state();
                        }),
                        ..Default::default()
                    }.into(),
                    CheckmarkItem {
                        label: "🛑 Hardware Unbind (0.0W)".to_string(),
                        checked: dev.policy == "disabled",
                        activate: Box::new(|this: &mut Self| {
                            let _ = PcieController::set_sd_policy("disabled");
                            this.update_power_state();
                        }),
                        ..Default::default()
                    }.into(),
                ],
                "wifi" => vec![
                    CheckmarkItem {
                        label: "🔄 Auto IEEE 802.11ax PowerSave".to_string(),
                        checked: dev.policy == "auto_plug",
                        activate: Box::new(|this: &mut Self| {
                            let _ = PcieController::set_wifi_policy("auto_plug");
                            this.update_power_state();
                        }),
                        ..Default::default()
                    }.into(),
                    CheckmarkItem {
                        label: "⚡ Low-Ping Performance (No PS)".to_string(),
                        checked: dev.policy == "full_power",
                        activate: Box::new(|this: &mut Self| {
                            let _ = PcieController::set_wifi_policy("full_power");
                            this.update_power_state();
                        }),
                        ..Default::default()
                    }.into(),
                    CheckmarkItem {
                        label: "🛑 Hardware Radio Off (0.0W)".to_string(),
                        checked: dev.policy == "disabled",
                        activate: Box::new(|this: &mut Self| {
                            let _ = PcieController::set_wifi_policy("disabled");
                            this.update_power_state();
                        }),
                        ..Default::default()
                    }.into(),
                ],
                "gpu" => vec![
                    CheckmarkItem {
                        label: "🛑 Force Clean D3cold (0.0W Default)".to_string(),
                        checked: dev.policy == "disabled",
                        activate: Box::new(|this: &mut Self| {
                            let _ = PcieController::set_gpu_policy("disabled");
                            this.update_power_state();
                        }),
                        ..Default::default()
                    }.into(),
                    CheckmarkItem {
                        label: "🔄 Auto D3cold (0.0W Sleep)".to_string(),
                        checked: dev.policy == "auto_plug",
                        activate: Box::new(|this: &mut Self| {
                            let _ = PcieController::set_gpu_policy("auto_plug");
                            this.update_power_state();
                        }),
                        ..Default::default()
                    }.into(),
                    CheckmarkItem {
                        label: "⚡ D0 Active Mode".to_string(),
                        checked: dev.policy == "full_power",
                        activate: Box::new(|this: &mut Self| {
                            let _ = PcieController::set_gpu_policy("full_power");
                            this.update_power_state();
                        }),
                        ..Default::default()
                    }.into(),
                ],
                "usb" => vec![
                    CheckmarkItem {
                        label: "🔄 Smart Autosuspend (PnP on Plug)".to_string(),
                        checked: dev.policy == "auto_plug",
                        activate: Box::new(|this: &mut Self| {
                            let _ = PcieController::set_usb_policy("auto_plug");
                            this.update_power_state();
                        }),
                        ..Default::default()
                    }.into(),
                    CheckmarkItem {
                        label: "⚡ Full Power (Zero Latency)".to_string(),
                        checked: dev.policy == "full_power",
                        activate: Box::new(|this: &mut Self| {
                            let _ = PcieController::set_usb_policy("full_power");
                            this.update_power_state();
                        }),
                        ..Default::default()
                    }.into(),
                    CheckmarkItem {
                        label: "🛑 Hardware Power Cut (0.0W External)".to_string(),
                        checked: dev.policy == "disabled",
                        activate: Box::new(|this: &mut Self| {
                            let _ = PcieController::set_usb_policy("disabled");
                            this.update_power_state();
                        }),
                        ..Default::default()
                    }.into(),
                ],
                _ => vec![],
            };
            pcie_items.push(
                SubMenu {
                    label: format!("{}: {}", dev.display_name, dev.extra_info),
                    submenu: sub,
                    ..Default::default()
                }.into()
            );
        }

        items.push(
            SubMenu {
                label: "⚡ Granular PCIe Slots & Plug-and-Play".to_string(),
                submenu: pcie_items,
                ..Default::default()
            }.into()
        );

        items.push(MenuItem::Separator);

        // 7. App Deep Sleep & Cgroup Hibernation Submenu
        let hib_mode = HibernationController::get_mode();
        let hib_telem = HibernationController::evaluate_and_sync(lvl, self.ac_online);
        let whitelisted = HibernationController::list_whitelisted_apps();
        let hib_label = format!("❄️  App Deep Sleep: {} ({} frozen · {:.1}W saved)", hib_mode.as_str(), hib_telem.frozen_count, hib_telem.est_watts_saved);
        let mut hib_items = vec![
            StandardItem {
                label: format!("Active Status: {} apps frozen (Saved: {:.1} W)", hib_telem.frozen_count, hib_telem.est_watts_saved),
                enabled: false,
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            CheckmarkItem {
                label: "🔄 Auto Power-Sync (Bat Only)".to_string(),
                checked: hib_mode == HibernationMode::Auto,
                activate: Box::new(|this: &mut Self| {
                    let _ = HibernationController::set_mode(HibernationMode::Auto);
                    this.update_power_state();
                }),
                ..Default::default()
            }
            .into(),
            CheckmarkItem {
                label: "⚡ Always Active (Force All Inactive)".to_string(),
                checked: hib_mode == HibernationMode::Always,
                activate: Box::new(|this: &mut Self| {
                    let _ = HibernationController::set_mode(HibernationMode::Always);
                    this.update_power_state();
                }),
                ..Default::default()
            }
            .into(),
            CheckmarkItem {
                label: "🛑 Disabled".to_string(),
                checked: hib_mode == HibernationMode::Disabled,
                activate: Box::new(|this: &mut Self| {
                    let _ = HibernationController::set_mode(HibernationMode::Disabled);
                    this.update_power_state();
                }),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "⚡ Wake Up All Apps Now".to_string(),
                activate: Box::new(|this: &mut Self| {
                    let _ = HibernationController::resume_all();
                    this.update_power_state();
                }),
                ..Default::default()
            }
            .into(),
        ];

        if !hib_telem.frozen_apps.is_empty() {
            hib_items.push(MenuItem::Separator);
            hib_items.push(
                StandardItem {
                    label: "❄️ Frozen Apps (Click to Whitelist & Wake):".to_string(),
                    enabled: false,
                    ..Default::default()
                }
                .into(),
            );
            for f_app in &hib_telem.frozen_apps {
                let id_clone = f_app.cgroup_name.clone();
                let disp_clone = f_app.display_name.clone();
                hib_items.push(
                    StandardItem {
                        label: format!("🛡️ Whitelist & Wake: {}", f_app.display_name),
                        activate: Box::new(move |this: &mut Self| {
                            let _ = HibernationController::whitelist_app(&id_clone, &disp_clone);
                            this.update_power_state();
                        }),
                        ..Default::default()
                    }
                    .into(),
                );
            }
        }

        if !whitelisted.is_empty() {
            let mut wh_items = Vec::new();
            for w in whitelisted {
                let id_clone = w.app_identifier.clone();
                wh_items.push(
                    StandardItem {
                        label: format!("✕ Remove: {} ({})", w.display_name, w.app_identifier),
                        activate: Box::new(move |this: &mut Self| {
                            let _ = HibernationController::remove_from_whitelist(&id_clone);
                            this.update_power_state();
                        }),
                        ..Default::default()
                    }
                    .into(),
                );
            }
            hib_items.push(MenuItem::Separator);
            hib_items.push(
                SubMenu {
                    label: format!("🛡️ Whitelisted Apps ({})", wh_items.len()),
                    submenu: wh_items,
                    ..Default::default()
                }
                .into(),
            );
        }

        items.push(
            SubMenu {
                label: hib_label,
                submenu: hib_items,
                ..Default::default()
            }
            .into(),
        );

        items.push(MenuItem::Separator);

        // 8. Interactive Cockpit & Tuning
        items.push(
            StandardItem {
                label: "🖼️  Open Desktop GUI Window (Native Slint)".to_string(),
                activate: Box::new(|_| {
                    Self::launch_gui();
                }),
                ..Default::default()
            }
            .into(),
        );

        items.push(
            StandardItem {
                label: "🖥️  Open TUI Cockpit (Ratatui 60 FPS)".to_string(),
                activate: Box::new(|_| {
                    let _ = Command::new("konsole")
                        .args(["-e", "op", "tui"])
                        .spawn();
                }),
                ..Default::default()
            }
            .into(),
        );

        items.push(
            StandardItem {
                label: "🚀 Apply 60 FPS Workstation Latency Tuning".to_string(),
                activate: Box::new(|_| {
                    let _ = op_tune::SystemTuner::tune_all();
                }),
                ..Default::default()
            }
            .into(),
        );

        items.push(MenuItem::Separator);

        // Re-detect Hardware
        items.push(
            StandardItem {
                label: "🔄 Re-detect Hardware Capabilities".to_string(),
                activate: Box::new(|this: &mut Self| {
                    let _ = HardwareProber::force_reprobe();
                    this.update_power_state();
                }),
                ..Default::default()
            }
            .into(),
        );

        // 7. Quit Tray
        items.push(
            StandardItem {
                label: "🛑 Quit Tray Applet".to_string(),
                icon_name: "application-exit".to_string(),
                activate: Box::new(|_| {
                    std::process::exit(0);
                }),
                ..Default::default()
            }
            .into(),
        );

        items
    }
}
