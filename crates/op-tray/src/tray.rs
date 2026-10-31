use std::process::Command;
use std::time::Instant;
use ksni::{
    menu::{CheckmarkItem, MenuItem, StandardItem, SubMenu},
    ToolTip, Tray,
};
use op_core::{
    DisplayController, FanController, FullTelemetry, GpuController, PowerController,
    TelemetryCollector, DIAL_CONFIGS,
};

pub struct OpTray {
    pub telemetry: FullTelemetry,
    pub last_refresh: Instant,
}

impl OpTray {
    pub fn new() -> Self {
        Self {
            telemetry: TelemetryCollector::collect(),
            last_refresh: Instant::now(),
        }
    }

    pub fn refresh(&mut self) {
        self.telemetry = TelemetryCollector::collect();
        self.last_refresh = Instant::now();
    }

    pub fn format_runtime_str(pwr: &op_core::PowerStatus) -> String {
        pwr.est_time_str()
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
        if let Some(ref f) = self.telemetry.fan {
            if f.mode.contains("Max") || f.mode.contains("Turbo") {
                return "sensors-fan-symbolic".to_string();
            }
        }
        if self.telemetry.power.ac_online {
            "battery-charging-symbolic".to_string()
        } else if self.telemetry.power.battery_percent <= 20 {
            "battery-caution-symbolic".to_string()
        } else if self.telemetry.power.battery_percent <= 50 {
            "battery-low-symbolic".to_string()
        } else {
            "battery-good-symbolic".to_string()
        }
    }

    fn tool_tip(&self) -> ToolTip {
        let is_d3 = self.telemetry.gpu.is_d3cold;
        let gpu_str = if is_d3 { "D3cold (0.0W Sleep)" } else { "D0 (Active)" };
        let (cpu_rpm, gpu_rpm, fan_mode) = if let Some(ref f) = self.telemetry.fan {
            (f.cpu_rpm, f.gpu_rpm, f.mode.as_str())
        } else {
            (0, 0, "Unknown")
        };

        let pwr = &self.telemetry.power;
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
                self.telemetry.cpu_temp_c,
                gpu_str,
                fan_mode,
                cpu_rpm,
                gpu_rpm,
                self.telemetry.display_hz
            ),
        }
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        // Left click launches TUI cockpit in Konsole
        let _ = Command::new("konsole")
            .args(["-e", "op", "tui"])
            .spawn();
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let mut items: Vec<MenuItem<Self>> = Vec::new();
        let pwr = &self.telemetry.power;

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
                    this.refresh();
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
                    this.refresh();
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
                    this.refresh();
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
                    this.refresh();
                }),
                ..Default::default()
            }
            .into(),
        );

        power_items.push(MenuItem::Separator);

        // 1-10 Levels
        for cfg in &DIAL_CONFIGS {
            let lvl = cfg.level;
            let is_cur = self.telemetry.power.level == Some(lvl);
            power_items.push(
                CheckmarkItem {
                    label: format!("Level {}: {} ({})", lvl, cfg.name, cfg.est_watts),
                    checked: is_cur,
                    activate: Box::new(move |this: &mut Self| {
                        let _ = PowerController::set_dial(lvl);
                        this.refresh();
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
        let cur_fan_mode = self.telemetry.fan.as_ref().map(|f| f.mode.as_str()).unwrap_or("auto");
        let (cpu_rpm, gpu_rpm) = if let Some(ref f) = self.telemetry.fan {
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
                    this.refresh();
                }),
                ..Default::default()
            }
            .into(),
            CheckmarkItem {
                label: "🤫 Silent (0 RPM Low-Power - pwm1_enable=1)".to_string(),
                checked: cur_fan_mode.contains("Silent") || cur_fan_mode.contains("0%"),
                activate: Box::new(|this: &mut Self| {
                    let _ = FanController::set_silent();
                    this.refresh();
                }),
                ..Default::default()
            }
            .into(),
            CheckmarkItem {
                label: "🌪️ Max Turbo (100% PWM Airflow - pwm1_enable=0)".to_string(),
                checked: cur_fan_mode.contains("Max") || cur_fan_mode.contains("Turbo"),
                activate: Box::new(|this: &mut Self| {
                    let _ = FanController::set_max();
                    this.refresh();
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
        let cur_hz = &self.telemetry.display_hz;
        let display_items = vec![
            CheckmarkItem {
                label: "🔋 40 Hz (Battery Saver Mode)".to_string(),
                checked: cur_hz == "40",
                activate: Box::new(|this: &mut Self| {
                    let _ = DisplayController::set_refresh_rate("40");
                    this.refresh();
                }),
                ..Default::default()
            }
            .into(),
            CheckmarkItem {
                label: "⚡ 60 Hz (Smooth 60 FPS Desktop Mode)".to_string(),
                checked: cur_hz == "60",
                activate: Box::new(|this: &mut Self| {
                    let _ = DisplayController::set_refresh_rate("60");
                    this.refresh();
                }),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "🔄 Auto Mode (40Hz on Battery / 60Hz on AC)".to_string(),
                activate: Box::new(|this: &mut Self| {
                    let _ = DisplayController::set_refresh_rate("auto");
                    this.refresh();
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
        let is_d3 = self.telemetry.gpu.is_d3cold;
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
                label: format!("Active Compute Apps: {}", self.telemetry.gpu.active_processes.len()),
                enabled: false,
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "🛡️ Force Clean to D3cold (Cut GPU Power to 0.0W)".to_string(),
                activate: Box::new(|this: &mut Self| {
                    let _ = GpuController::clean_sleep();
                    this.refresh();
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
