slint::include_modules!();

use op_core::{
    DisplayController, FanController, GpuController, PowerController,
    TelemetryCollector, DIAL_CONFIGS,
};
use op_tune::SystemTuner;
use slint::Color;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;

fn dial_freq_str(lvl: u8) -> &'static str {
    match lvl {
        1 => "1.50 GHz",
        2 => "1.80 GHz",
        3 => "2.20 GHz",
        4 => "2.60 GHz",
        5 => "3.00 GHz",
        6 => "3.30 GHz",
        7 => "3.60 GHz",
        8 => "4.00 GHz",
        9 => "4.30 GHz",
        10 => "4.55 GHz",
        _ => "3.00 GHz",
    }
}

fn fan_pct_meta(pct: u8) -> (&'static str, &'static str, Color) {
    if pct == 0 {
        ("0 RPM (Off)", "0.0 W", Color::from_argb_u8(255, 0, 229, 255))
    } else if pct <= 35 {
        ("~2,400 RPM", "~0.6 W", Color::from_argb_u8(255, 0, 230, 118))
    } else if pct <= 70 {
        ("~4,200 RPM", "~2.8 W", Color::from_argb_u8(255, 255, 171, 0))
    } else if pct < 95 {
        ("~4,900 RPM", "~3.8 W", Color::from_argb_u8(255, 255, 145, 0))
    } else {
        ("~5,600 RPM Turbo", "~5.0 W", Color::from_argb_u8(255, 255, 82, 82))
    }
}

fn cpu_temp_color(temp_c: f32) -> (Color, bool) {
    if temp_c < 55.0 {
        (Color::from_argb_u8(255, 0, 230, 118), false) // Cool Green (<55°C)
    } else if temp_c < 70.0 {
        (Color::from_argb_u8(255, 255, 171, 0), false) // Warm Gold (55-70°C)
    } else if temp_c < 82.0 {
        (Color::from_argb_u8(255, 255, 109, 0), false) // Hot Orange (70-82°C)
    } else {
        (Color::from_argb_u8(255, 255, 23, 68), true)   // Glowing Red Alert (>=82°C)
    }
}

fn battery_level_color(percent: u8, ac_online: bool) -> (Color, bool) {
    if ac_online {
        (Color::from_argb_u8(255, 0, 230, 118), false) // AC Green
    } else if percent > 50 {
        (Color::from_argb_u8(255, 0, 230, 118), false) // Healthy Green (>50%)
    } else if percent > 25 {
        (Color::from_argb_u8(255, 255, 171, 0), false) // Warning Amber (25-50%)
    } else if percent > 12 {
        (Color::from_argb_u8(255, 255, 109, 0), false) // Low Orange (12-25%)
    } else {
        (Color::from_argb_u8(255, 255, 23, 68), true)   // Critical Red Alert (<=12%)
    }
}

fn discharge_rate_color(watts: f32, ac_online: bool) -> Color {
    if ac_online {
        Color::from_argb_u8(255, 0, 229, 255) // Cyan
    } else if watts < 6.0 {
        Color::from_argb_u8(255, 0, 230, 118) // Ultra-Eco Green (<6W)
    } else if watts < 12.0 {
        Color::from_argb_u8(255, 0, 229, 255) // Balanced Cyan (6-12W)
    } else if watts < 20.0 {
        Color::from_argb_u8(255, 255, 171, 0) // Heavy Amber (12-20W)
    } else {
        Color::from_argb_u8(255, 255, 82, 82) // Severe Discharge Red (>=20W)
    }
}

fn fan_accent_color(max_rpm: u32) -> Color {
    if max_rpm == 0 {
        Color::from_argb_u8(255, 0, 229, 255) // Silent Cyan
    } else if max_rpm < 2800 {
        Color::from_argb_u8(255, 0, 230, 118) // Quiet Green
    } else if max_rpm < 4200 {
        Color::from_argb_u8(255, 255, 171, 0) // Balanced Gold
    } else {
        Color::from_argb_u8(255, 255, 82, 82) // Turbo Red
    }
}

fn gpu_status_color(is_d3: bool, ac_online: bool) -> Color {
    if is_d3 {
        Color::from_argb_u8(255, 0, 230, 118) // Emerald Green (0.0W Sleep)
    } else if ac_online {
        Color::from_argb_u8(255, 224, 64, 251) // Neon Violet (D0 on AC)
    } else {
        Color::from_argb_u8(255, 255, 109, 0) // Warning Orange (D0 Parasitic Drain on Battery!)
    }
}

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

            // Battery with dynamic color & critical alert
            let (bat_col, bat_alert) = battery_level_color(pwr.battery_percent, pwr.ac_online);
            app.set_battery_percent_str(format!("{}%", pwr.battery_percent).into());
            app.set_battery_color(bat_col);
            app.set_battery_alert(bat_alert);
            app.set_battery_energy_str(pwr.energy_summary_str().into());
            app.set_discharge_watts_str(format!("{:.1} W", pwr.discharge_watts).into());
            app.set_discharge_watts_color(discharge_rate_color(pwr.discharge_watts, pwr.ac_online));
            app.set_est_time_str(pwr.est_time_str().into());

            // CPU with temperature-based gradations & glowing red alert (>82°C)
            let (cpu_col, cpu_alert) = cpu_temp_color(telem.cpu_temp_c);
            app.set_cpu_temp_str(format!("{:.1} °C", telem.cpu_temp_c).into());
            app.set_cpu_temp_color(cpu_col);
            app.set_cpu_temp_alert(cpu_alert);
            app.set_cpu_freq_str(format!("{} MHz", pwr.current_freq_mhz).into());
            app.set_cpu_max_freq_str(format!("{} MHz", pwr.scaling_max_freq_mhz).into());
            app.set_cpu_epp_str(pwr.current_epp.clone().into());

            // Fans
            let (cpu_rpm, gpu_rpm, fan_mode, pwm1, pwm1_enable, fan_watts) = if let Some(ref f) = telem.fan {
                (f.cpu_rpm, f.gpu_rpm, f.mode.as_str(), f.pwm1, f.pwm1_enable, f.est_power_watts)
            } else {
                (0, 0, "Unknown", 0, 2, 0.0)
            };
            app.set_fan_mode_str(fan_mode.into());
            app.set_fan_speeds_str(format!("CPU {} RPM · GPU {} RPM", cpu_rpm, gpu_rpm).into());
            app.set_fan_watts_str(format!("{:.1} W", fan_watts).into());
            let max_fan_rpm = cpu_rpm.max(gpu_rpm);
            app.set_fan_accent_color(fan_accent_color(max_fan_rpm));

            if pwm1_enable == 2 {
                app.set_fan_is_auto(true);
                app.set_fan_slider_est_rpm_str(format!("Dynamic (~{} RPM)", cpu_rpm).into());
                app.set_fan_slider_est_watts_str(format!("{:.1} W", fan_watts).into());
                app.set_fan_slider_color(Color::from_argb_u8(255, 0, 230, 118));
            } else if pwm1_enable == 0 {
                app.set_fan_is_auto(false);
                app.set_fan_slider_pct(100);
                app.set_fan_slider_est_rpm_str("~5,600 RPM Turbo".into());
                app.set_fan_slider_est_watts_str("~5.0 W".into());
                app.set_fan_slider_color(Color::from_argb_u8(255, 255, 82, 82));
            } else {
                app.set_fan_is_auto(false);
                let pct = (pwm1 as f32 / 255.0 * 100.0).round() as i32;
                app.set_fan_slider_pct(pct);
                let (rpm_str, w_str, col) = fan_pct_meta(pct as u8);
                app.set_fan_slider_est_rpm_str(rpm_str.into());
                app.set_fan_slider_est_watts_str(w_str.into());
                app.set_fan_slider_color(col);
            }

            // GPU with power-state aware color
            let is_d3 = telem.gpu.is_d3cold;
            let gpu_str = if is_d3 { "D3cold (0.0W Sleep)" } else { "D0 Active (~4.1W)" };
            let gpu_color = gpu_status_color(is_d3, pwr.ac_online);
            app.set_gpu_status_str(gpu_str.into());
            app.set_gpu_color(gpu_color);

            // Display
            let override_setting = DisplayController::get_override_setting();
            app.set_display_mode_str(override_setting.into());
            app.set_display_hz_str(telem.display_hz.into());

            // Power Dial
            let lvl = pwr.level.unwrap_or(5);
            app.set_dial_level(lvl as i32);
            app.set_dial_name_str(pwr.level_name.clone().into());
            app.set_dial_freq_str(dial_freq_str(lvl).into());
            if (1..=10).contains(&lvl) {
                app.set_dial_watts_str(DIAL_CONFIGS[(lvl - 1) as usize].est_watts.into());
            }
        }
    };

    // Initial load
    update_ui();

    // 1-Second Precision Slint Timer for live smooth updates
    let timer = slint::Timer::default();
    let update_ui_timer = update_ui.clone();
    timer.start(slint::TimerMode::Repeated, std::time::Duration::from_millis(1000), move || {
        update_ui_timer();
    });

    // Wire Callbacks with non-blocking execution & instant UI reflection
    {
        let app_weak = app.as_weak();
        let pending_dial = Arc::new(AtomicU8::new(0));
        app.on_dial_selected(move |lvl| {
            let l = lvl.clamp(1, 10) as u8;
            if pending_dial.swap(l, Ordering::SeqCst) == l {
                return;
            }
            if let Some(app) = app_weak.upgrade() {
                app.set_dial_level(l as i32);
                let name = DIAL_CONFIGS.get((l.saturating_sub(1)) as usize).map(|c| c.name).unwrap_or("Custom");
                app.set_dial_name_str(name.into());
                app.set_dial_freq_str(dial_freq_str(l).into());
                if (1..=10).contains(&l) {
                    app.set_dial_watts_str(DIAL_CONFIGS[(l - 1) as usize].est_watts.into());
                }
                app.set_banner_text(format!("⚡ Applying Power Dial Level {}: {} ({})...", l, name, dial_freq_str(l)).into());
            }
            let app_weak_async = app_weak.clone();
            let pending_async = pending_dial.clone();
            std::thread::spawn(move || {
                let _ = PowerController::set_dial(l);
                pending_async.store(0, Ordering::SeqCst);
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(app) = app_weak_async.upgrade() {
                        let name = DIAL_CONFIGS.get((l.saturating_sub(1)) as usize).map(|c| c.name).unwrap_or("Custom");
                        app.set_banner_text(format!("⚡ Applied Power Dial Level {}: {} ({})", l, name, dial_freq_str(l)).into());
                        app.set_dial_level(l as i32);
                        let telem = TelemetryCollector::collect();
                        let pwr = &telem.power;
                        app.set_dial_name_str(pwr.level_name.clone().into());
                        app.set_dial_freq_str(dial_freq_str(l).into());
                        if (1..=10).contains(&l) {
                            app.set_dial_watts_str(DIAL_CONFIGS[(l - 1) as usize].est_watts.into());
                        }
                        app.set_cpu_freq_str(format!("{} MHz", pwr.current_freq_mhz).into());
                        app.set_cpu_epp_str(pwr.current_epp.clone().into());
                        let override_setting = DisplayController::get_override_setting();
                        app.set_display_mode_str(override_setting.into());
                        app.set_display_hz_str(telem.display_hz.into());
                    }
                });
            });
        });
    }

    {
        let app_weak = app.as_weak();
        let pending_fan = Arc::new(AtomicU8::new(255));
        app.on_fan_slider_changed(move |pct| {
            let p = pct.clamp(0, 100) as u8;
            if pending_fan.swap(p, Ordering::SeqCst) == p {
                return;
            }
            if let Some(app) = app_weak.upgrade() {
                app.set_fan_slider_pct(p as i32);
                app.set_fan_is_auto(false);
                let (rpm_str, w_str, col) = fan_pct_meta(p);
                app.set_fan_slider_est_rpm_str(rpm_str.into());
                app.set_fan_slider_est_watts_str(w_str.into());
                app.set_fan_slider_color(col);
                app.set_banner_text(format!("🌪️ Adjusting fans to {}% PWM (Est. {} · {})...", p, rpm_str, w_str).into());
            }
            let app_weak_async = app_weak.clone();
            let pending_async = pending_fan.clone();
            std::thread::spawn(move || {
                let _ = FanController::set_percent(p);
                pending_async.store(255, Ordering::SeqCst);
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(app) = app_weak_async.upgrade() {
                        let telem = TelemetryCollector::collect();
                        if let Some(ref f) = telem.fan {
                            app.set_fan_mode_str(f.mode.as_str().into());
                            app.set_fan_speeds_str(format!("CPU {} RPM · GPU {} RPM", f.cpu_rpm, f.gpu_rpm).into());
                            app.set_fan_watts_str(format!("{:.1} W", f.est_power_watts).into());
                        }
                        let (rpm_str, w_str, col) = fan_pct_meta(p);
                        app.set_fan_slider_est_rpm_str(rpm_str.into());
                        app.set_fan_slider_est_watts_str(w_str.into());
                        app.set_fan_slider_color(col);
                        app.set_banner_text(format!("🌪️ Fan speed set to {}% PWM ({} · {})", p, rpm_str, w_str).into());
                    }
                });
            });
        });
    }

    {
        let app_weak = app.as_weak();
        app.on_set_fan_mode(move |mode| {
            let m = mode.to_string();
            if let Some(app) = app_weak.upgrade() {
                if m == "auto" {
                    app.set_fan_is_auto(true);
                    app.set_fan_slider_color(Color::from_argb_u8(255, 0, 230, 118));
                } else if m == "silent" {
                    app.set_fan_is_auto(false);
                    app.set_fan_slider_pct(0);
                    let (rpm, w, col) = fan_pct_meta(0);
                    app.set_fan_slider_est_rpm_str(rpm.into());
                    app.set_fan_slider_est_watts_str(w.into());
                    app.set_fan_slider_color(col);
                } else if m == "max" {
                    app.set_fan_is_auto(false);
                    app.set_fan_slider_pct(100);
                    let (rpm, w, col) = fan_pct_meta(100);
                    app.set_fan_slider_est_rpm_str(rpm.into());
                    app.set_fan_slider_est_watts_str(w.into());
                    app.set_fan_slider_color(col);
                }
                app.set_banner_text(format!("🌪️ Setting fans to: {}...", m).into());
            }
            let app_weak_async = app_weak.clone();
            std::thread::spawn(move || {
                match m.as_str() {
                    "silent" => { let _ = FanController::set_silent(); }
                    "max" => { let _ = FanController::set_max(); }
                    _ => { let _ = FanController::set_auto(); }
                }
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(app) = app_weak_async.upgrade() {
                        let telem = TelemetryCollector::collect();
                        if let Some(ref f) = telem.fan {
                            app.set_fan_mode_str(f.mode.as_str().into());
                            app.set_fan_speeds_str(format!("CPU {} RPM · GPU {} RPM", f.cpu_rpm, f.gpu_rpm).into());
                            app.set_fan_watts_str(format!("{:.1} W", f.est_power_watts).into());
                        }
                        app.set_banner_text(format!("🌪️ Fans updated to: {}", m).into());
                    }
                });
            });
        });
    }

    {
        let app_weak = app.as_weak();
        app.on_set_display_hz(move |hz| {
            let h = hz.to_string();
            if let Some(app) = app_weak.upgrade() {
                app.set_display_mode_str(h.clone().into());
                if h == "40" || h == "60" {
                    app.set_display_hz_str(h.clone().into());
                }
                let banner = if h == "auto" {
                    "🖥️ Switching display to Auto Sync (60Hz on AC / 40Hz on Battery)..."
                } else {
                    "🖥️ Switching display refresh rate..."
                };
                app.set_banner_text(banner.into());
            }
            let app_weak_async = app_weak.clone();
            std::thread::spawn(move || {
                let _ = DisplayController::set_refresh_rate(&h);
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(app) = app_weak_async.upgrade() {
                        let override_setting = DisplayController::get_override_setting();
                        let telem = TelemetryCollector::collect();
                        app.set_display_mode_str(override_setting.clone().into());
                        app.set_display_hz_str(telem.display_hz.clone().into());
                        let banner = if override_setting == "auto" {
                            format!("🖥️ Display in Auto Sync: {} Hz active", telem.display_hz)
                        } else {
                            format!("🖥️ Display locked to {} Hz", telem.display_hz)
                        };
                        app.set_banner_text(banner.into());
                    }
                });
            });
        });
    }

    {
        let app_weak = app.as_weak();
        app.on_clean_gpu_sleep(move || {
            let app_weak_async = app_weak.clone();
            std::thread::spawn(move || {
                let _ = GpuController::clean_sleep();
                std::thread::sleep(std::time::Duration::from_millis(300));
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(app) = app_weak_async.upgrade() {
                        let telem = TelemetryCollector::collect();
                        let is_d3 = telem.gpu.is_d3cold;
                        let gpu_str = if is_d3 { "D3cold (0.0W Sleep)" } else { "D0 Active (~4.1W)" };
                        let gpu_color = gpu_status_color(is_d3, telem.power.ac_online);
                        app.set_gpu_status_str(gpu_str.into());
                        app.set_gpu_color(gpu_color);
                        app.set_banner_text(if is_d3 {
                            "🛡️ GPU power cut cleanly to 0.0W D3cold!".into()
                        } else {
                            "⚠️ GPU still in D0 state".into()
                        });
                    }
                });
            });
        });
    }

    {
        let app_weak = app.as_weak();
        app.on_apply_system_tune(move || {
            let app_weak_async = app_weak.clone();
            std::thread::spawn(move || {
                let report = SystemTuner::tune_all();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(app) = app_weak_async.upgrade() {
                        app.set_banner_text(format!("🚀 60 FPS Tuning applied cleanly! ({} PIDs reniced)", report.scheduler_tuning.interactive_pids.len()).into());
                    }
                });
            });
        });
    }

    {
        app.on_close_window(move || {
            std::process::exit(0);
        });
    }

    app.run()?;
    Ok(())
}
