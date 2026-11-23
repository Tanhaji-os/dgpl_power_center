slint::include_modules!();

use op_core::{
    DisplayController, FanController, GpuController, HardwareProber, HibernationController, HibernationMode,
    PcieController, PowerController, SensorController, TelemetryCollector, DIAL_CONFIGS,
};
use op_tune::SystemTuner;
use slint::{Color, ModelRc, VecModel};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

static LAST_USER_FAN_INTERACTION_MS: AtomicU64 = AtomicU64::new(0);
static FAN_IS_APPLYING: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, Debug, PartialEq)]
enum FanCommand {
    Auto,
    Silent,
    Max,
    Percent(u8),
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
    let app = match AppWindow::new() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("⚠️ Slint backend init error ({:?}). Attempting X11 fallback...", e);
            std::env::remove_var("WAYLAND_DISPLAY");
            match AppWindow::new() {
                Ok(a) => a,
                Err(e2) => {
                    eprintln!("❌ Failed to initialize Slint UI backend (headless or display server unavailable): {:?}", e2);
                    return Err(Box::new(e2));
                }
            }
        }
    };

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
            app.set_battery_end_time_str(pwr.est_end_clock.clone().into());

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

            let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64;
            let last_interaction = LAST_USER_FAN_INTERACTION_MS.load(Ordering::Relaxed);
            let user_busy = now.saturating_sub(last_interaction) < 3000 || FAN_IS_APPLYING.load(Ordering::Relaxed);

            if !user_busy {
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

            // Sensors Shield
            app.set_mic_muted(telem.sensors.mic_muted);
            app.set_mic_policy(telem.sensors.mic_policy.clone().into());
            app.set_camera_killed(telem.sensors.camera_killed);
            app.set_camera_policy(telem.sensors.camera_policy.clone().into());
            app.set_location_blocked(telem.sensors.location_blocked);
            app.set_location_policy(telem.sensors.location_policy.clone().into());
            app.set_bluetooth_off(telem.sensors.bluetooth_off);
            app.set_bluetooth_policy(telem.sensors.bluetooth_policy.clone().into());

            // PCIe Devices
            if let Some(eth) = telem.pcie.iter().find(|d| d.id == "eth") {
                app.set_eth_status(eth.extra_info.clone().into());
                app.set_eth_policy(eth.policy.clone().into());
            }
            if let Some(sd) = telem.pcie.iter().find(|d| d.id == "sd") {
                app.set_sd_status(sd.extra_info.clone().into());
                app.set_sd_policy(sd.policy.clone().into());
            }
            if let Some(wifi) = telem.pcie.iter().find(|d| d.id == "wifi") {
                app.set_wifi_status(wifi.extra_info.clone().into());
                app.set_wifi_policy(wifi.policy.clone().into());
            }
            if let Some(gpu) = telem.pcie.iter().find(|d| d.id == "gpu") {
                app.set_gpu_pcie_status(gpu.extra_info.clone().into());
                app.set_gpu_pcie_policy(gpu.policy.clone().into());
            }
            if let Some(usb) = telem.pcie.iter().find(|d| d.id == "usb") {
                app.set_usb_status(usb.extra_info.clone().into());
                app.set_usb_policy(usb.policy.clone().into());
            }

            // Dynamic Hardware Capabilities
            let hw = HardwareProber::get_or_probe();
            app.set_system_summary_str(hw.system_summary().into());
            app.set_has_battery(hw.has_battery);
            app.set_has_cpufreq(hw.has_cpufreq);
            app.set_has_eth(hw.has_eth);
            app.set_eth_name_str(hw.eth_name.clone().into());
            app.set_has_wifi(hw.has_wifi);
            app.set_wifi_name_str(hw.wifi_name.clone().into());
            app.set_has_sd(hw.has_sd);
            app.set_has_dgpu(hw.has_dgpu);
            app.set_dgpu_model_str(hw.dgpu_model.clone().into());
            let gpu_title = if hw.has_dgpu {
                format!("{} & DISPLAY", hw.dgpu_model.to_uppercase())
            } else {
                "INTEGRATED GRAPHICS & DISPLAY".to_string()
            };
            app.set_gpu_card_title(gpu_title.into());
            app.set_can_switch_hz(hw.can_switch_hz);
            app.set_min_hz_str(hw.min_refresh_hz.to_string().into());
            app.set_max_hz_str(hw.max_refresh_hz.to_string().into());
            app.set_has_fans(hw.has_fans);
            app.set_can_control_fans(hw.can_control_pwm);
            let fan_title = if hw.has_fans {
                let pwm_str = if hw.can_control_pwm { "ACTIVE COOLING & RPM CONTROLLER" } else { "BIOS MANAGED FANS (READ ONLY)" };
                format!("{} ({} FAN{})", pwm_str, hw.fan_count, if hw.fan_count > 1 { "S" } else { "" })
            } else {
                "PASSIVE SYSTEM COOLING (FANLESS)".to_string()
            };
            app.set_fan_card_title(fan_title.into());

            // Dynamic Dial Ticks (1..10)
            app.set_tick_1_str(PowerController::get_dynamic_freq_str(1).replace(" GHz", "G").into());
            app.set_tick_2_str(PowerController::get_dynamic_freq_str(2).replace(" GHz", "G").into());
            app.set_tick_3_str(PowerController::get_dynamic_freq_str(3).replace(" GHz", "G").into());
            app.set_tick_4_str(PowerController::get_dynamic_freq_str(4).replace(" GHz", "G").into());
            app.set_tick_5_str(PowerController::get_dynamic_freq_str(5).replace(" GHz", "G").into());
            app.set_tick_6_str(PowerController::get_dynamic_freq_str(6).replace(" GHz", "G").into());
            app.set_tick_7_str(PowerController::get_dynamic_freq_str(7).replace(" GHz", "G").into());
            app.set_tick_8_str(PowerController::get_dynamic_freq_str(8).replace(" GHz", "G").into());
            app.set_tick_9_str(PowerController::get_dynamic_freq_str(9).replace(" GHz", "G").into());
            app.set_tick_10_str(PowerController::get_dynamic_freq_str(10).replace(" GHz", "G").into());

            // Power Dial
            let lvl = pwr.level.unwrap_or(5);
            app.set_power_policy_str(pwr.power_policy.clone().into());
            app.set_dial_level(lvl as i32);
            app.set_dial_name_str(pwr.level_name.clone().into());
            app.set_dial_freq_str(PowerController::get_dynamic_freq_str(lvl).into());
            if (1..=10).contains(&lvl) {
                app.set_dial_watts_str(DIAL_CONFIGS[(lvl - 1) as usize].est_watts.into());
            }

            // Hibernation Telemetry
            let hib_telem = HibernationController::evaluate_and_sync(lvl, pwr.ac_online);
            app.set_hibernation_mode_str(hib_telem.mode.as_str().into());
            app.set_hibernation_timeout_mins((hib_telem.inactivity_threshold_secs / 60) as i32);
            app.set_hibernation_frozen_count(hib_telem.frozen_count as i32);
            app.set_hibernation_saved_watts_str(format!("{:.1} W", hib_telem.est_watts_saved).into());
            let apps_summary = if hib_telem.frozen_apps.is_empty() {
                "None".to_string()
            } else {
                hib_telem.frozen_apps.iter().map(|a| a.display_name.as_str()).collect::<Vec<_>>().join(", ")
            };
            app.set_hibernation_frozen_apps_str(apps_summary.into());

            // Whitelisted Apps
            let whitelisted = HibernationController::list_whitelisted_apps();
            app.set_hibernation_whitelisted_count(whitelisted.len() as i32);
            let wh_str = if whitelisted.is_empty() {
                "None".to_string()
            } else {
                whitelisted.iter().map(|w| w.display_name.as_str()).collect::<Vec<_>>().join(", ")
            };
            app.set_hibernation_whitelisted_apps_str(wh_str.into());

            // Populate Interactive Frozen Process Model
            let f_query = app.get_frozen_search_query().to_string().to_lowercase();
            let mut f_items = Vec::new();
            for f in &hib_telem.frozen_apps {
                let pids_str = f.pids.iter().map(|p| p.to_string()).collect::<Vec<_>>().join(", ");
                let first_pid = f.pids.first().copied().unwrap_or(0) as i32;
                let is_wh = whitelisted.iter().any(|w| w.display_name.eq_ignore_ascii_case(&f.display_name));
                let dur_str = format!("{}m", f.frozen_duration_secs / 60);

                if !f_query.is_empty() && !f.display_name.to_lowercase().contains(&f_query) && !pids_str.contains(&f_query) {
                    continue;
                }

                f_items.push(FrozenAppItem {
                    cgroup_name: f.cgroup_name.clone().into(),
                    display_name: f.display_name.clone().into(),
                    pids_str: pids_str.into(),
                    first_pid,
                    memory_mb_str: format!("{:.0}", f.memory_mb).into(),
                    duration_str: dur_str.into(),
                    is_whitelisted: is_wh,
                });
            }
            let frozen_model: ModelRc<FrozenAppItem> = std::rc::Rc::new(VecModel::from(f_items)).into();
            app.set_frozen_apps_model(frozen_model);
        }
    };

    // Enforce saved hardware privacy and PCIe policies on GUI launch
    let _ = SensorController::enforce_saved_policies();
    let _ = PcieController::enforce_saved_policies();
    if PowerController::get_power_policy() == "auto" {
        let _ = PowerController::sync_auto_power();
    }

    // Initial load
    update_ui();

    // 2-Second Precision Slint Timer for live smooth updates without ACPI thrashing
    let timer = slint::Timer::default();
    let update_ui_timer = update_ui.clone();
    timer.start(slint::TimerMode::Repeated, std::time::Duration::from_millis(2000), move || {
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
                app.set_power_policy_str("manual".into());
                app.set_dial_level(l as i32);
                let name = DIAL_CONFIGS.get((l.saturating_sub(1)) as usize).map(|c| c.name).unwrap_or("Custom");
                app.set_dial_name_str(name.into());
                let freq_str = PowerController::get_dynamic_freq_str(l);
                app.set_dial_freq_str(freq_str.as_str().into());
                if (1..=10).contains(&l) {
                    app.set_dial_watts_str(DIAL_CONFIGS[(l - 1) as usize].est_watts.into());
                }
                app.set_banner_text(format!("⚡ Applying Power Dial Level {}: {} ({})...", l, name, freq_str).into());
            }
            let app_weak_async = app_weak.clone();
            let pending_async = pending_dial.clone();
            std::thread::spawn(move || {
                let _ = PowerController::set_dial(l);
                pending_async.store(0, Ordering::SeqCst);
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(app) = app_weak_async.upgrade() {
                        let name = DIAL_CONFIGS.get((l.saturating_sub(1)) as usize).map(|c| c.name).unwrap_or("Custom");
                        let freq_str = PowerController::get_dynamic_freq_str(l);
                        app.set_banner_text(format!("⚡ Applied Power Dial Level {}: {} ({})", l, name, freq_str).into());
                        app.set_dial_level(l as i32);
                        let telem = TelemetryCollector::collect();
                        let pwr = &telem.power;
                        app.set_power_policy_str(pwr.power_policy.clone().into());
                        app.set_dial_name_str(pwr.level_name.clone().into());
                        app.set_dial_freq_str(PowerController::get_dynamic_freq_str(l).into());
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
        app.on_set_power_policy(move |policy| {
            let p = policy.to_string();
            if let Some(app) = app_weak.upgrade() {
                app.set_power_policy_str(p.clone().into());
                let is_ac = PowerController::is_ac_online();
                let target_lvl = if is_ac { 10 } else { 5 };
                app.set_dial_level(target_lvl as i32);
                let name = DIAL_CONFIGS[(target_lvl - 1) as usize].name;
                app.set_dial_name_str(name.into());
                app.set_dial_freq_str(PowerController::get_dynamic_freq_str(target_lvl).into());
                app.set_dial_watts_str(DIAL_CONFIGS[(target_lvl - 1) as usize].est_watts.into());
                app.set_banner_text(format!("🔄 Switching to Auto Power Sync (Level {} on {})...", target_lvl, if is_ac { "AC" } else { "Battery" }).into());
            }
            let app_weak_async = app_weak.clone();
            std::thread::spawn(move || {
                let _ = PowerController::set_power_policy(&p);
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(app) = app_weak_async.upgrade() {
                        let telem = TelemetryCollector::collect();
                        let pwr = &telem.power;
                        let lvl = pwr.level.unwrap_or(1);
                        app.set_power_policy_str(pwr.power_policy.clone().into());
                        app.set_dial_level(lvl as i32);
                        app.set_dial_name_str(pwr.level_name.clone().into());
                        app.set_dial_freq_str(PowerController::get_dynamic_freq_str(lvl).into());
                        if (1..=10).contains(&lvl) {
                            app.set_dial_watts_str(DIAL_CONFIGS[(lvl - 1) as usize].est_watts.into());
                        }
                        app.set_cpu_freq_str(format!("{} MHz", pwr.current_freq_mhz).into());
                        app.set_cpu_epp_str(pwr.current_epp.clone().into());
                        let override_setting = DisplayController::get_override_setting();
                        app.set_display_mode_str(override_setting.into());
                        app.set_display_hz_str(telem.display_hz.into());
                        app.set_banner_text(format!("🔄 Auto Power Sync Active: Level {} ({} on {})", lvl, pwr.level_name, if pwr.ac_online { "AC" } else { "Battery" }).into());
                    }
                });
            });
        });
    }

    // Shared channel for coalescing fan commands (0 thread pileup, <50ms hardware latency)
    let pending_fan_command = Arc::new(Mutex::new(None::<FanCommand>));
    let pending_fan_condvar = Arc::new(Condvar::new());

    // Single dedicated background worker for fans
    std::thread::spawn({
        let pending_cmd = pending_fan_command.clone();
        let condvar = pending_fan_condvar.clone();
        let app_weak = app.as_weak();
        move || {
            loop {
                let cmd = {
                    let mut guard = pending_cmd.lock().unwrap();
                    while guard.is_none() {
                        guard = condvar.wait(guard).unwrap();
                    }
                    // Trailing edge debounce: coalesce rapid slider drags within 45ms window
                    drop(guard);
                    std::thread::sleep(Duration::from_millis(45));
                    let mut guard2 = pending_cmd.lock().unwrap();
                    guard2.take()
                };

                let Some(cmd) = cmd else { continue };

                match cmd {
                    FanCommand::Auto => { let _ = FanController::set_auto(); }
                    FanCommand::Silent => { let _ = FanController::set_silent(); }
                    FanCommand::Max => { let _ = FanController::set_max(); }
                    FanCommand::Percent(p) => { let _ = FanController::set_percent(p); }
                }

                FAN_IS_APPLYING.store(false, Ordering::Relaxed);

                let _ = slint::invoke_from_event_loop({
                    let app_weak = app_weak.clone();
                    move || {
                        if let Some(app) = app_weak.upgrade() {
                            app.set_fan_is_applying(false);
                            let banner = match cmd {
                                FanCommand::Auto => "✅ Fans synced: Dynamic Auto Curve".to_string(),
                                FanCommand::Silent => "✅ Fans synced: Silent (0 RPM · 0.0W)".to_string(),
                                FanCommand::Max => "✅ Fans synced: Max Turbo (100% PWM · ~5.0W)".to_string(),
                                FanCommand::Percent(p) => {
                                    let (rpm_str, w_str, _) = fan_pct_meta(p);
                                    format!("✅ Fans synced: {}% PWM ({} · {})", p, rpm_str, w_str)
                                }
                            };
                            app.set_banner_text(banner.into());
                        }
                    }
                });
            }
        }
    });

    {
        let app_weak = app.as_weak();
        let pending_cmd = pending_fan_command.clone();
        let condvar = pending_fan_condvar.clone();
        app.on_fan_slider_changed(move |pct| {
            let p = pct.clamp(0, 100) as u8;
            let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64;
            LAST_USER_FAN_INTERACTION_MS.store(now, Ordering::Relaxed);
            FAN_IS_APPLYING.store(true, Ordering::Relaxed);

            let (rpm_str, w_str, col) = fan_pct_meta(p);
            if let Some(app) = app_weak.upgrade() {
                app.set_fan_slider_pct(p as i32);
                app.set_fan_is_auto(false);
                app.set_fan_is_applying(true);
                app.set_fan_slider_est_rpm_str(rpm_str.into());
                app.set_fan_slider_est_watts_str(w_str.into());
                app.set_fan_slider_color(col);
                app.set_banner_text(format!("🌪️ Adjusting fans to {}% PWM (Est. {} · {})...", p, rpm_str, w_str).into());
            }

            {
                let mut guard = pending_cmd.lock().unwrap();
                *guard = Some(FanCommand::Percent(p));
            }
            condvar.notify_one();
        });
    }

    {
        let app_weak = app.as_weak();
        let pending_cmd = pending_fan_command.clone();
        let condvar = pending_fan_condvar.clone();
        app.on_set_fan_mode(move |mode| {
            let m = mode.to_string();
            let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64;
            LAST_USER_FAN_INTERACTION_MS.store(now, Ordering::Relaxed);
            FAN_IS_APPLYING.store(true, Ordering::Relaxed);

            let cmd = match m.as_str() {
                "silent" => FanCommand::Silent,
                "max" => FanCommand::Max,
                _ => FanCommand::Auto,
            };

            if let Some(app) = app_weak.upgrade() {
                app.set_fan_is_applying(true);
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

            {
                let mut guard = pending_cmd.lock().unwrap();
                *guard = Some(cmd);
            }
            condvar.notify_one();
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
        let app_weak = app.as_weak();
        app.on_set_sensor_policy(move |sensor, policy| {
            let s_str = sensor.to_string();
            let p_str = policy.to_string();
            if let Some(app) = app_weak.upgrade() {
                match s_str.as_str() {
                    "mic" => {
                        app.set_mic_policy(p_str.clone().into());
                        app.set_banner_text(format!("🎤 Setting microphone policy: {}...", p_str).into());
                    }
                    "camera" => {
                        app.set_camera_policy(p_str.clone().into());
                        app.set_banner_text(format!("📷 Setting webcam policy: {}...", p_str).into());
                    }
                    "location" => {
                        app.set_location_policy(p_str.clone().into());
                        app.set_banner_text(format!("📍 Setting geolocation policy: {}...", p_str).into());
                    }
                    "bluetooth" => {
                        app.set_bluetooth_policy(p_str.clone().into());
                        app.set_banner_text(format!("📶 Setting bluetooth policy: {}...", p_str).into());
                    }
                    _ => {}
                }
            }
            let app_weak_async = app_weak.clone();
            std::thread::spawn(move || {
                let res = match s_str.as_str() {
                    "mic" => SensorController::set_mic_policy(&p_str),
                    "camera" => SensorController::set_camera_policy(&p_str),
                    "location" => SensorController::set_location_policy(&p_str),
                    "bluetooth" => SensorController::set_bluetooth_policy(&p_str),
                    _ => Err("Unknown sensor".to_string()),
                };
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(app) = app_weak_async.upgrade() {
                        match res {
                            Ok(_) => app.set_banner_text(format!("✅ Sensor '{}' set to '{}'", s_str, p_str).into()),
                            Err(e) => app.set_banner_text(format!("❌ Failed: {}", e).into()),
                        }
                    }
                });
            });
        });
    }

    {
        let app_weak = app.as_weak();
        app.on_set_pcie_policy(move |dev, policy| {
            let d_str = dev.to_string();
            let p_str = policy.to_string();
            if let Some(app) = app_weak.upgrade() {
                match d_str.as_str() {
                    "eth" => app.set_eth_policy(p_str.clone().into()),
                    "sd" => app.set_sd_policy(p_str.clone().into()),
                    "wifi" => app.set_wifi_policy(p_str.clone().into()),
                    "gpu" => app.set_gpu_pcie_policy(p_str.clone().into()),
                    "usb" => app.set_usb_policy(p_str.clone().into()),
                    _ => {}
                }
                app.set_banner_text(format!("⚡ Configuring PCIe '{}' -> {}...", d_str, p_str).into());
            }
            let app_weak_async = app_weak.clone();
            std::thread::spawn(move || {
                let res = PcieController::set_device_policy(&d_str, &p_str);
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(app) = app_weak_async.upgrade() {
                        match res {
                            Ok(_) => app.set_banner_text(format!("✅ PCIe device '{}' set to '{}'", d_str, p_str).into()),
                            Err(e) => app.set_banner_text(format!("❌ Failed: {}", e).into()),
                        }
                    }
                });
            });
        });
    }

    {
        let app_weak = app.as_weak();
        app.on_force_reprobe_hardware(move || {
            if let Some(app) = app_weak.upgrade() {
                app.set_is_reprobing_hardware(true);
                app.set_banner_text("🔄 Dynamic Hardware Detection: Probing CPU, Display, GPU, Fans, Battery...".into());
            }
            let app_weak_async = app_weak.clone();
            std::thread::spawn(move || {
                let new_prof = HardwareProber::force_reprobe();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(app) = app_weak_async.upgrade() {
                        app.set_is_reprobing_hardware(false);
                        app.set_system_summary_str(new_prof.system_summary().into());
                        app.set_has_battery(new_prof.has_battery);
                        app.set_has_cpufreq(new_prof.has_cpufreq);
                        app.set_has_eth(new_prof.has_eth);
                        app.set_eth_name_str(new_prof.eth_name.clone().into());
                        app.set_has_wifi(new_prof.has_wifi);
                        app.set_wifi_name_str(new_prof.wifi_name.clone().into());
                        app.set_has_sd(new_prof.has_sd);
                        app.set_has_dgpu(new_prof.has_dgpu);
                        app.set_dgpu_model_str(new_prof.dgpu_model.clone().into());
                        let gpu_title = if new_prof.has_dgpu {
                            format!("{} & DISPLAY", new_prof.dgpu_model.to_uppercase())
                        } else {
                            "INTEGRATED GRAPHICS & DISPLAY".to_string()
                        };
                        app.set_gpu_card_title(gpu_title.into());
                        app.set_can_switch_hz(new_prof.can_switch_hz);
                        app.set_min_hz_str(new_prof.min_refresh_hz.to_string().into());
                        app.set_max_hz_str(new_prof.max_refresh_hz.to_string().into());
                        app.set_has_fans(new_prof.has_fans);
                        app.set_can_control_fans(new_prof.can_control_pwm);
                        let fan_title = if new_prof.has_fans {
                            let pwm_str = if new_prof.can_control_pwm { "ACTIVE COOLING & RPM CONTROLLER" } else { "BIOS MANAGED FANS (READ ONLY)" };
                            format!("{} ({} FAN{})", pwm_str, new_prof.fan_count, if new_prof.fan_count > 1 { "S" } else { "" })
                        } else {
                            "PASSIVE SYSTEM COOLING (FANLESS)".to_string()
                        };
                        app.set_fan_card_title(fan_title.into());

                        app.set_tick_1_str(PowerController::get_dynamic_freq_str(1).replace(" GHz", "G").into());
                        app.set_tick_2_str(PowerController::get_dynamic_freq_str(2).replace(" GHz", "G").into());
                        app.set_tick_3_str(PowerController::get_dynamic_freq_str(3).replace(" GHz", "G").into());
                        app.set_tick_4_str(PowerController::get_dynamic_freq_str(4).replace(" GHz", "G").into());
                        app.set_tick_5_str(PowerController::get_dynamic_freq_str(5).replace(" GHz", "G").into());
                        app.set_tick_6_str(PowerController::get_dynamic_freq_str(6).replace(" GHz", "G").into());
                        app.set_tick_7_str(PowerController::get_dynamic_freq_str(7).replace(" GHz", "G").into());
                        app.set_tick_8_str(PowerController::get_dynamic_freq_str(8).replace(" GHz", "G").into());
                        app.set_tick_9_str(PowerController::get_dynamic_freq_str(9).replace(" GHz", "G").into());
                        app.set_tick_10_str(PowerController::get_dynamic_freq_str(10).replace(" GHz", "G").into());

                        let telem = TelemetryCollector::collect();
                        app.set_display_hz_str(telem.display_hz.into());
                        let hz_str = if new_prof.can_switch_hz {
                            format!("{}-{}Hz", new_prof.min_refresh_hz, new_prof.max_refresh_hz)
                        } else {
                            format!("{}Hz", new_prof.max_refresh_hz)
                        };
                        let gpu_info = if new_prof.has_dgpu { &new_prof.dgpu_model } else { "iGPU Only" };
                        app.set_banner_text(format!("✅ Hardware detected: {} ({} Cores · {} · {})", new_prof.cpu_model, new_prof.cpu_cores, gpu_info, hz_str).into());
                    }
                });
            });
        });
    }

    {
        let app_weak = app.as_weak();
        app.on_set_hibernation_mode(move |mode_str| {
            let m = HibernationMode::from_str_loose(&mode_str);
            let _ = HibernationController::set_mode(m);
            if let Some(app) = app_weak.upgrade() {
                app.set_hibernation_mode_str(m.as_str().into());
                app.set_banner_text(format!("❄️ Hibernation mode set to '{}'", m.as_str()).into());
            }
        });
    }

    {
        let app_weak = app.as_weak();
        app.on_set_hibernation_timeout(move |mins| {
            let secs = (mins.clamp(1, 60) * 60) as u64;
            let _ = HibernationController::set_inactivity_threshold(secs);
            if let Some(app) = app_weak.upgrade() {
                app.set_hibernation_timeout_mins(mins);
                app.set_banner_text(format!("⏱️ Inactivity threshold set to {} minutes", mins).into());
            }
        });
    }

    {
        let app_weak = app.as_weak();
        app.on_resume_all_hibernated_apps(move || {
            let resumed = HibernationController::resume_all();
            if let Some(app) = app_weak.upgrade() {
                app.set_hibernation_frozen_count(0);
                app.set_hibernation_frozen_apps_str("None".into());
                app.set_banner_text(format!("⚡ Resumed {} hibernated application(s) instantly!", resumed).into());
            }
        });
    }

    {
        let app_weak = app.as_weak();
        app.on_whitelist_frozen_apps(move || {
            let telem = HibernationController::evaluate_and_sync(5, false);
            let mut whitelisted_names = Vec::new();
            for f_app in &telem.frozen_apps {
                if HibernationController::whitelist_app(&f_app.cgroup_name, &f_app.display_name).is_ok() {
                    whitelisted_names.push(f_app.display_name.clone());
                }
            }
            let _ = HibernationController::resume_all();
            if let Some(app) = app_weak.upgrade() {
                let whitelisted = HibernationController::list_whitelisted_apps();
                app.set_hibernation_whitelisted_count(whitelisted.len() as i32);
                let wh_str = if whitelisted.is_empty() {
                    "None".to_string()
                } else {
                    whitelisted.iter().map(|w| w.display_name.as_str()).collect::<Vec<_>>().join(", ")
                };
                app.set_hibernation_whitelisted_apps_str(wh_str.into());
                app.set_hibernation_frozen_count(0);
                app.set_hibernation_frozen_apps_str("None".into());
                if whitelisted_names.is_empty() {
                    app.set_banner_text("ℹ️ No apps were currently frozen to whitelist.".into());
                } else {
                    app.set_banner_text(format!("🛡️ Permanently whitelisted & resumed: {}!", whitelisted_names.join(", ")).into());
                }
            }
        });
    }

    {
        let app_weak = app.as_weak();
        app.on_clear_whitelist(move || {
            let whitelisted = HibernationController::list_whitelisted_apps();
            let count = whitelisted.len();
            for w in &whitelisted {
                let _ = HibernationController::remove_from_whitelist(&w.app_identifier);
            }
            if let Some(app) = app_weak.upgrade() {
                app.set_hibernation_whitelisted_count(0);
                app.set_hibernation_whitelisted_apps_str("None".into());
                app.set_banner_text(format!("🛡️ Cleared {} whitelisted exemption(s). All apps subject to deep sleep.", count).into());
            }
        });
    }

    {
        let app_weak = app.as_weak();
        app.on_thaw_single_app(move |pid| {
            if pid > 0 {
                let thawed = HibernationController::thaw_by_pid(pid as u32);
                if let Some(app) = app_weak.upgrade() {
                    if thawed {
                        app.set_banner_text(format!("🔥 Woke up process PID {} instantly!", pid).into());
                    } else {
                        app.set_banner_text(format!("⚠️ Could not thaw PID {} (already awake or terminated).", pid).into());
                    }
                }
            }
        });
    }

    {
        let app_weak = app.as_weak();
        app.on_toggle_app_whitelist(move |app_name| {
            let app_name_str = app_name.as_str();
            let whitelisted = HibernationController::list_whitelisted_apps();
            let already_wh = whitelisted.iter().any(|w| w.display_name.eq_ignore_ascii_case(app_name_str));

            if already_wh {
                let _ = HibernationController::remove_from_whitelist(app_name_str);
            } else {
                let _ = HibernationController::whitelist_app(app_name_str, app_name_str);
                let _ = HibernationController::resume_all();
            }

            if let Some(app) = app_weak.upgrade() {
                let updated = HibernationController::list_whitelisted_apps();
                app.set_hibernation_whitelisted_count(updated.len() as i32);
                let wh_str = if updated.is_empty() {
                    "None".to_string()
                } else {
                    updated.iter().map(|w| w.display_name.as_str()).collect::<Vec<_>>().join(", ")
                };
                app.set_hibernation_whitelisted_apps_str(wh_str.into());
                if already_wh {
                    app.set_banner_text(format!("🛡️ Removed [{}] from whitelist.", app_name_str).into());
                } else {
                    app.set_banner_text(format!("🛡️ Added [{}] to whitelist (never freeze).", app_name_str).into());
                }
            }
        });
    }

    {
        let app_weak = app.as_weak();
        app.on_set_frozen_search_query(move |query| {
            if let Some(app) = app_weak.upgrade() {
                app.set_frozen_search_query(query);
            }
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
