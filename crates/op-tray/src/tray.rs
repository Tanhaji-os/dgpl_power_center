use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use ksni::{
    menu::{CheckmarkItem, MenuItem, StandardItem, SubMenu},
    ToolTip, Tray,
};
use op_core::{
    DisplayController, FanController, GpuController, PowerController,
    TelemetryCollector, DIAL_CONFIGS,
};

static LAST_HOVER_EPOCH_MS: AtomicU64 = AtomicU64::new(0);

pub struct OpTray {
    pub ac_online: bool,
    pub battery_percent: u8,
    pub fan_is_turbo: bool,
}

impl OpTray {
    pub fn new() -> Self {
        let ac_online = PowerController::is_ac_online();
        let (battery_percent, _, _, _, _) = PowerController::get_battery_info();
        let fan_is_turbo = FanController::get_status()
            .map(|f| f.mode.contains("Max") || f.mode.contains("Turbo"))
            .unwrap_or(false);

        Self {
            ac_online,
            battery_percent,
            fan_is_turbo,
        }
    }

    /// Mark user hover/inspection active and wake up the event loop for live 1Hz updates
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

    /// Refresh cached power state for icon display; returns true if icon state changed
    pub fn update_power_state(&mut self) -> bool {
        let ac_online = PowerController::is_ac_online();
        let (battery_percent, _, _, _, _) = PowerController::get_battery_info();
        let fan_is_turbo = FanController::get_status()
            .map(|f| f.mode.contains("Max") || f.mode.contains("Turbo"))
            .unwrap_or(false);

        let changed = self.ac_online != ac_online
            || (self.battery_percent <= 20) != (battery_percent <= 20)
            || (self.battery_percent <= 50) != (battery_percent <= 50)
            || self.fan_is_turbo != fan_is_turbo;

        self.ac_online = ac_online;
        self.battery_percent = battery_percent;
        self.fan_is_turbo = fan_is_turbo;

        changed
    }

    pub fn format_runtime_str(pwr: &op_core::PowerStatus) -> String {
        pwr.est_time_str()
    }

    pub fn launch_gui() {
        let exe = std::env::current_exe().unwrap_or_else(|_| std::path::PathBuf::from("/usr/local/bin/op"));
        let mut cmd = Command::new(exe);
        cmd.arg("gui");

        // Forward active display session
        if let Ok(w) = std::env::var("WAYLAND_DISPLAY") {
            cmd.env("WAYLAND_DISPLAY", w);
        } else {
            cmd.env("WAYLAND_DISPLAY", "wayland-0");
        }

        if std::path::Path::new("/tmp/.X11-unix/X1").exists() {
            cmd.env("DISPLAY", ":1");
        } else if let Ok(d) = std::env::var("DISPLAY") {
            cmd.env("DISPLAY", d);
        } else {
            cmd.env("DISPLAY", ":0");
        }

        if let Ok(x) = std::env::var("XDG_RUNTIME_DIR") {
            cmd.env("XDG_RUNTIME_DIR", x);
        } else {
            cmd.env("XDG_RUNTIME_DIR", "/run/user/1000");
        }

        let _ = cmd.spawn();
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
        if self.ac_online {
            "battery-charging-symbolic".to_string()
        } else if self.battery_percent <= 20 {
            "battery-caution-symbolic".to_string()
        } else if self.battery_percent <= 50 {
            "battery-low-symbolic".to_string()
        } else {
            "battery-good-symbolic".to_string()
        }
    }

    fn tool_tip(&self) -> ToolTip {
        Self::mark_hover_active();
        // 100% On-Demand: Query live hardware telemetry only when user hovers mouse
        let telem = TelemetryCollector::collect();
        let is_d3 = telem.gpu.is_d3cold;
        let gpu_str = if is_d3 { "D3cold (0.0W Sleep)" } else { "D0 (Active)" };
        let (cpu_rpm, gpu_rpm, fan_mode) = if let Some(ref f) = telem.fan {
            (f.cpu_rpm, f.gpu_rpm, f.mode.as_str())
        } else {
            (0, 0, "Unknown")
        };

        let pwr = &telem.power;
        let runtime_str = pwr.est_time_str();
        let energy_str = pwr.energy_summary_str();

        ToolTip {
            icon_name: self.icon_name(),
            icon_pixmap: Vec::new(),
            title: "👑 OP Workstation Cockpit".to_string(),
            description: format!(
                "⚡ Power: Level {} ({})\n🔋 Battery: {} · {:.1} W\n⏱️ {}\n🌡️ CPU: {:.1}°C | 🎮 GPU: {}\n🌪️ Fans: {} (CPU: {} RPM, GPU: {} RPM)\n🖥️ Display: {} Hz",
                pwr.level.unwrap_or(5),
                pwr.level_name,
                energy_str,
                pwr.discharge_watts,
                runtime_str,
                telem.cpu_temp_c,
                gpu_str,
                fan_mode,
                cpu_rpm,
                gpu_rpm,
                telem.display_hz
            ),
        }
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        // Left click launches Native Slint GUI Window
        Self::launch_gui();
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        Self::mark_hover_active();
        // 100% On-Demand: Query live hardware telemetry only when user opens menu
        let telem = TelemetryCollector::collect();
        let mut items: Vec<MenuItem<Self>> = Vec::new();
        let pwr = &telem.power;

        // 1. Header info items
        items.push(
            StandardItem {
                label: format!(
                    "👑 OP Cockpit — Level {} ({})",
                    pwr.level.unwrap_or(5),
                    pwr.level_name
                ),
                enabled: false,
                ..Default::default()
            }
            .into(),
        );

        items.push(
            StandardItem {
                label: format!(
                    "🔋 {} · {:.1} W · ⏱️ {}",
                    pwr.energy_summary_str(),
                    pwr.discharge_watts,
                    pwr.est_time_str()
                ),
                enabled: false,
                ..Default::default()
            }
            .into(),
        );

        items.push(MenuItem::Separator);

        // 2. Power Scaling Dial Submenu
        let mut power_items: Vec<MenuItem<Self>> = Vec::new();

        // Quick presets
        power_items.push(
            StandardItem {
                label: "🌙 Ultra-Saving Preset (Level 1, 40Hz, Silent Fans)".to_string(),
                activate: Box::new(|this: &mut Self| {
                    let _ = PowerController::set_dial(1);
                    let _ = DisplayController::set_refresh_rate("40");
                    let _ = FanController::set_silent();
                    let _ = this.update_power_state();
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
                    let _ = this.update_power_state();
                }),
                ..Default::default()
            }
            .into(),
        );
        power_items.push(
            StandardItem {
                label: "⚡ Performance Light (Level 6, 60Hz)".to_string(),
                activate: Box::new(|this: &mut Self| {
                    let _ = PowerController::set_dial(6);
                    let _ = DisplayController::set_refresh_rate("60");
                    let _ = this.update_power_state();
                }),
                ..Default::default()
            }
            .into(),
        );
        power_items.push(
            StandardItem {
                label: "🚀 AC Max Unleashed (Level 10, 4.55GHz)".to_string(),
                activate: Box::new(|this: &mut Self| {
                    let _ = PowerController::set_dial(10);
                    let _ = DisplayController::set_refresh_rate("60");
                    let _ = this.update_power_state();
                }),
                ..Default::default()
            }
            .into(),
        );

        power_items.push(MenuItem::Separator);

        // 1-10 Levels
        for cfg in &DIAL_CONFIGS {
            let lvl = cfg.level;
            let is_cur = telem.power.level == Some(lvl);
            power_items.push(
                CheckmarkItem {
                    label: format!("Level {}: {} ({})", lvl, cfg.name, cfg.est_watts),
                    checked: is_cur,
                    activate: Box::new(move |this: &mut Self| {
                        let _ = PowerController::set_dial(lvl);
                        let _ = this.update_power_state();
                    }),
                    ..Default::default()
                }
                .into(),
            );
        }

        items.push(
            SubMenu {
                label: "🎛️  Power Scaling Dial (1–10)".to_string(),
                submenu: power_items,
                ..Default::default()
            }
            .into(),
        );

        // 3. Dual Active Fans Submenu
        let cur_fan_mode = telem.fan.as_ref().map(|f| f.mode.as_str()).unwrap_or("auto");
        let (cpu_rpm, gpu_rpm) = if let Some(ref f) = telem.fan {
            (f.cpu_rpm, f.gpu_rpm)
        } else {
            (0, 0)
        };

        let fan_items = vec![
            StandardItem {
                label: format!("Current Speed: CPU {} RPM · GPU {} RPM", cpu_rpm, gpu_rpm),
                enabled: false,
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            CheckmarkItem {
                label: "🔄 Dynamic Auto (BIOS Curve - pwm1_enable=2)".to_string(),
                checked: cur_fan_mode.contains("Auto"),
                activate: Box::new(|this: &mut Self| {
                    let _ = FanController::set_auto();
                    let _ = this.update_power_state();
                }),
                ..Default::default()
            }
            .into(),
            CheckmarkItem {
                label: "🤫 Silent (0 RPM Low-Power - pwm1_enable=1)".to_string(),
                checked: cur_fan_mode.contains("Silent") || cur_fan_mode.contains("0%"),
                activate: Box::new(|this: &mut Self| {
                    let _ = FanController::set_silent();
                    let _ = this.update_power_state();
                }),
                ..Default::default()
            }
            .into(),
            CheckmarkItem {
                label: "🌪️ Max Turbo (100% PWM Airflow - pwm1_enable=0)".to_string(),
                checked: cur_fan_mode.contains("Max") || cur_fan_mode.contains("Turbo"),
                activate: Box::new(|this: &mut Self| {
                    let _ = FanController::set_max();
                    let _ = this.update_power_state();
                }),
                ..Default::default()
            }
            .into(),
        ];

        items.push(
            SubMenu {
                label: format!("🌪️  Dual Active Fans ({})", cur_fan_mode),
                submenu: fan_items,
                ..Default::default()
            }
            .into(),
        );

        // 4. Display Refresh Rate Submenu
        let cur_hz = &telem.display_hz;
        let display_items = vec![
            CheckmarkItem {
                label: "🔋 40 Hz (Battery Saver Mode)".to_string(),
                checked: cur_hz == "40",
                activate: Box::new(|this: &mut Self| {
                    let _ = DisplayController::set_refresh_rate("40");
                    let _ = this.update_power_state();
                }),
                ..Default::default()
            }
            .into(),
            CheckmarkItem {
                label: "⚡ 60 Hz (Smooth 60 FPS Desktop Mode)".to_string(),
                checked: cur_hz == "60",
                activate: Box::new(|this: &mut Self| {
                    let _ = DisplayController::set_refresh_rate("60");
                    let _ = this.update_power_state();
                }),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "🔄 Auto Mode (40Hz on Battery / 60Hz on AC)".to_string(),
                activate: Box::new(|this: &mut Self| {
                    let _ = DisplayController::set_refresh_rate("auto");
                    let _ = this.update_power_state();
                }),
                ..Default::default()
            }
            .into(),
        ];

        items.push(
            SubMenu {
                label: format!("🖥️  Display Refresh Rate ({} Hz)", cur_hz),
                submenu: display_items,
                ..Default::default()
            }
            .into(),
        );

        // 5. Discrete GPU Submenu
        let is_d3 = telem.gpu.is_d3cold;
        let gpu_state_label = if is_d3 {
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
                label: format!("Active Compute Apps: {}", telem.gpu.active_processes.len()),
                enabled: false,
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "🛡️ Force Clean to D3cold (Cut GPU Power to 0.0W)".to_string(),
                activate: Box::new(|this: &mut Self| {
                    let _ = GpuController::clean_sleep();
                    let _ = this.update_power_state();
                }),
                ..Default::default()
            }
            .into(),
        ];

        items.push(
            SubMenu {
                label: format!("🎮 Discrete GPU (RTX 2050 Mobile: {})", if is_d3 { "0.0W" } else { "Active" }),
                submenu: gpu_items,
                ..Default::default()
            }
            .into(),
        );

        items.push(MenuItem::Separator);

        // 6. Interactive Cockpit & Tuning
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
