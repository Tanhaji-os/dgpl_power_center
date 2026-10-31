use std::time::{Duration, Instant};
use op_core::{
    DisplayController, FanController, FullTelemetry, GpuController, PowerController,
    TelemetryCollector, DIAL_CONFIGS,
};

pub struct App {
    pub telemetry: FullTelemetry,
    pub banner_message: Option<String>,
    pub banner_expiry: Option<Instant>,
    pub last_telemetry_fetch: Instant,
    pub running: bool,
}

impl App {
    pub fn new() -> Self {
        let telemetry = TelemetryCollector::collect();
        Self {
            telemetry,
            banner_message: Some("👑 Native Rust TUI Ready. Press [1-9, 0, U, A, F, R, G, Q]".to_string()),
            banner_expiry: Some(Instant::now() + Duration::from_secs(4)),
            last_telemetry_fetch: Instant::now(),
            running: true,
        }
    }

    pub fn refresh_telemetry(&mut self) {
        self.telemetry = TelemetryCollector::collect();
        self.last_telemetry_fetch = Instant::now();
    }

    pub fn set_banner(&mut self, msg: &str, duration_secs: u64) {
        self.banner_message = Some(msg.to_string());
        self.banner_expiry = Some(Instant::now() + Duration::from_secs(duration_secs));
    }

    pub fn check_banner_expiry(&mut self) {
        if let Some(exp) = self.banner_expiry {
            if Instant::now() > exp {
                self.banner_message = None;
                self.banner_expiry = None;
            }
        }
    }

    pub fn on_dial(&mut self, level: u8) {
        match PowerController::set_dial(level) {
            Ok(()) => {
                let name = DIAL_CONFIGS
                    .get((level.saturating_sub(1)) as usize)
                    .map(|c| c.name)
                    .unwrap_or("Custom");
                self.set_banner(&format!("⚡ Applied Power Dial Level {}: {}", level, name), 3);
            }
            Err(e) => {
                self.set_banner(&format!("⚠️ Error setting dial: {}", e), 3);
            }
        }
        self.refresh_telemetry();
    }

    pub fn on_ultra(&mut self) {
        let _ = PowerController::set_dial(1);
        let _ = DisplayController::set_refresh_rate("40");
        let _ = FanController::set_silent();
        self.set_banner("🌙 Engaged Ultra-Saving Mode (<2.5W, 1.5GHz, 40Hz, Silent Fans)", 4);
        self.refresh_telemetry();
    }

    pub fn on_auto(&mut self) {
        let _ = PowerController::set_dial(5);
        let _ = DisplayController::set_refresh_rate("auto");
        let _ = FanController::set_auto();
        self.set_banner("🔄 Engaged Dynamic Auto Profile (Level 5, Auto BIOS Fans)", 3);
        self.refresh_telemetry();
    }

    pub fn on_fan_cycle(&mut self) {
        let cur_mode = self.telemetry.fan.as_ref().map(|f| f.mode.as_str()).unwrap_or("auto");
        match cur_mode {
            "Auto (BIOS Curve)" => {
                let _ = FanController::set_max();
                self.set_banner("🌪️ Fans set to MAX TURBO (100% PWM)", 3);
            }
            "Max (100%)" | "Manual (100%)" => {
                let _ = FanController::set_silent();
                self.set_banner("🤫 Fans set to SILENT (0 RPM)", 3);
            }
            _ => {
                let _ = FanController::set_auto();
                self.set_banner("🔄 Fans restored to DYNAMIC AUTO (BIOS Curve)", 3);
            }
        }
        self.refresh_telemetry();
    }

    pub fn on_refresh_cycle(&mut self) {
        let cur = &self.telemetry.display_hz;
        let nxt = if cur == "40" { "60" } else { "40" };
        match DisplayController::set_refresh_rate(nxt) {
            Ok(_) => {
                self.set_banner(&format!("🖥️ Display refresh rate switched to: {} Hz", nxt), 3);
            }
            Err(e) => {
                self.set_banner(&format!("⚠️ Error setting refresh rate: {}", e), 3);
            }
        }
        self.refresh_telemetry();
    }

    pub fn on_gpu_clean(&mut self) {
        match GpuController::clean_sleep() {
            Ok(()) => {
                self.set_banner("🛡️ GPU cleaned & forced to D3cold 0.0W Sleep!", 3);
            }
            Err(e) => {
                self.set_banner(&format!("⚠️ GPU cleaner error: {}", e), 3);
            }
        }
        self.refresh_telemetry();
    }
}
