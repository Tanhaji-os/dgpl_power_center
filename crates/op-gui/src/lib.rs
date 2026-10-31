slint::include_modules!();

use op_core::{
    DisplayController, FanController, GpuController, PowerController,
    TelemetryCollector, DIAL_CONFIGS,
};
use op_tune::SystemTuner;
use slint::Color;

pub fn run_gui() -> Result<(), Box<dyn std::error::Error>> {
    let app = AppWindow::new()?;

    // Helper to refresh live telemetry into Slint properties
    let update_ui = {
        let app_weak = app.as_weak();
        move || {
            let Some(app) = app_weak.upgrade() else { return };
            let telem = TelemetryCollector::collect();
            let pwr = &telem.power;

            // Power source
            if pwr.ac_online {
                app.set_power_source_text("⚡ AC Connected".into());
                app.set_power_source_color(Color::from_argb_u8(255, 0, 230, 118));
            } else {
                app.set_power_source_text("🔋 Battery Power".into());
                app.set_power_source_color(Color::from_argb_u8(255, 0, 229, 255));
            }

            // Battery
            app.set_battery_percent_str(format!("{}%", pwr.battery_percent).into());
            app.set_battery_energy_str(pwr.energy_summary_str().into());
            app.set_discharge_watts_str(format!("{:.1} W", pwr.discharge_watts).into());
            app.set_est_time_str(pwr.est_time_str().into());

            // CPU
            app.set_cpu_temp_str(format!("{:.1} °C", telem.cpu_temp_c).into());
            app.set_cpu_freq_str(format!("{} MHz", pwr.current_freq_mhz).into());
            app.set_cpu_max_freq_str(format!("{} MHz", pwr.scaling_max_freq_mhz).into());
            app.set_cpu_epp_str(pwr.current_epp.clone().into());

            // Fans
            let (cpu_rpm, gpu_rpm, fan_mode) = if let Some(ref f) = telem.fan {
                (f.cpu_rpm, f.gpu_rpm, f.mode.as_str())
            } else {
                (0, 0, "Unknown")
            };
            app.set_fan_mode_str(fan_mode.into());
            app.set_fan_speeds_str(format!("CPU {} RPM · GPU {} RPM", cpu_rpm, gpu_rpm).into());

            // GPU
            let is_d3 = telem.gpu.is_d3cold;
            let gpu_str = if is_d3 { "D3cold (0.0W Sleep)" } else { "D0 Active (~4.1W)" };
            let gpu_color = if is_d3 {
                Color::from_argb_u8(255, 0, 230, 118)
            } else {
                Color::from_argb_u8(255, 224, 64, 251)
            };
            app.set_gpu_status_str(gpu_str.into());
            app.set_gpu_color(gpu_color);

            // Display
            app.set_display_hz_str(telem.display_hz.into());

            // Power Dial
            let lvl = pwr.level.unwrap_or(5);
            app.set_dial_level(lvl as i32);
            app.set_dial_name_str(pwr.level_name.clone().into());
            if (1..=10).contains(&lvl) {
                app.set_dial_watts_str(DIAL_CONFIGS[(lvl - 1) as usize].est_watts.into());
            }
        }
    };

    // Initial load
    update_ui();

    // 500ms Slint Timer for live smooth updates
    let timer = slint::Timer::default();
    let update_ui_timer = update_ui.clone();
    timer.start(slint::TimerMode::Repeated, std::time::Duration::from_millis(500), move || {
        update_ui_timer();
    });

    // Wire Callbacks
    {
        let app_weak = app.as_weak();
        app.on_set_dial_level(move |lvl| {
            let l = lvl.clamp(1, 10) as u8;
            let _ = PowerController::set_dial(l);
            if let Some(app) = app_weak.upgrade() {
                let name = DIAL_CONFIGS.get((l.saturating_sub(1)) as usize).map(|c| c.name).unwrap_or("Custom");
                app.set_banner_text(format!("⚡ Applied Power Dial Level {}: {}", l, name).into());
                app.set_dial_level(l as i32);
            }
        });
    }

    {
        let app_weak = app.as_weak();
        app.on_set_fan_mode(move |mode| {
            let m = mode.as_str();
            match m {
                "silent" => {
                    let _ = FanController::set_silent();
                    if let Some(app) = app_weak.upgrade() {
                        app.set_banner_text("🤫 Fans set to Silent (0 RPM)".into());
                    }
                }
                "max" => {
                    let _ = FanController::set_max();
                    if let Some(app) = app_weak.upgrade() {
                        app.set_banner_text("🌪️ Fans set to Max Turbo (100% PWM)".into());
                    }
                }
                _ => {
                    let _ = FanController::set_auto();
                    if let Some(app) = app_weak.upgrade() {
                        app.set_banner_text("🔄 Fans restored to Dynamic Auto (BIOS Curve)".into());
                    }
                }
            }
        });
    }

    {
        let app_weak = app.as_weak();
        app.on_set_display_hz(move |hz| {
            let _ = DisplayController::set_refresh_rate(hz.as_str());
            if let Some(app) = app_weak.upgrade() {
                app.set_banner_text(format!("🖥️ Display refresh rate set to {}", hz).into());
            }
        });
    }

    {
        let app_weak = app.as_weak();
        app.on_clean_gpu_sleep(move || {
            let _ = GpuController::clean_sleep();
            if let Some(app) = app_weak.upgrade() {
                app.set_banner_text("🛡️ Terminated apps on dGPU. Verifying D3cold sleep (0.0W)...".into());
            }
        });
    }

    {
        let app_weak = app.as_weak();
        app.on_apply_system_tune(move || {
            let report = SystemTuner::tune_all();
            if let Some(app) = app_weak.upgrade() {
                app.set_banner_text(format!("🚀 60 FPS Workstation Tuning applied cleanly! ({} PIDs reniced)", report.scheduler_tuning.interactive_pids.len()).into());
            }
        });
    }

    {
        let app_weak = app.as_weak();
        app.on_close_window(move || {
            if let Some(app) = app_weak.upgrade() {
                let _ = app.hide();
            }
        });
    }

    app.run()?;
    Ok(())
}

