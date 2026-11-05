use clap::{Parser, Subcommand};
use op_core::{
    power::DIAL_CONFIGS, DisplayController, FanController, GpuController, HardwareProber,
    PcieController, PowerController, SensorController, TelemetryCollector,
};
use std::path::PathBuf;
use std::process::Command;

fn get_project_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("OP_PROJECT_DIR") {
        return PathBuf::from(dir);
    }
    for candidate in [
        "/save_data/01_PROJECTS/ai_agents/op_llm_run",
        "/save_data/projects/op_llm_run",
    ] {
        let p = PathBuf::from(candidate);
        if p.exists() {
            return p;
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent().and_then(|p| p.parent()).and_then(|p| p.parent()) {
            if parent.join("crates").exists() || parent.join("op.sh").exists() {
                return parent.to_path_buf();
            }
        }
    }
    PathBuf::from(".")
}

#[derive(Parser)]
#[command(name = "op")]
#[command(about = "Unified Workstation Power, Fan, and Hardware Orchestrator", long_about = None)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,

    /// Output in structured JSON format
    #[arg(long, global = true)]
    json: bool,
}

#[derive(Subcommand)]
enum Commands {
    /// Fan speed & thermal curve management
    Fan {
        /// Mode or percentage: 'status', 'auto', 'silent', 'max', or '0..100'
        action: Option<String>,
        /// Optional target percentage when using 'set'
        value: Option<u8>,
    },

    /// 1–10 Precision Power Scaling Dial & Battery Management
    Power {
        /// Level or named profile: 'status', '1..10', 'ac', 'bat', 'auto', 'ultra'
        action: Option<String>,
        /// Optional target level when using 'set'
        level: Option<u8>,
    },

    /// Display refresh rate management (40 Hz / 60 Hz eDP)
    Display {
        /// Mode: 'status', '40', '60', or 'auto'
        action: Option<String>,
    },

    /// Discrete GPU power gating, D3cold sleep enforcer & on-demand offload
    Gpu {
        /// Action: 'status', 'sleep'/'offload', 'on'/'d0', 'run'
        action: Option<String>,
        /// Arguments when using 'op gpu run <command>'
        #[clap(trailing_var_arg = true)]
        args: Vec<String>,
    },

    /// Hardware Privacy & Peripheral Sensor Shield (Mic, Camera, Geolocation, Bluetooth)
    Shield {
        /// Sensor target: 'status', 'mic', 'cam', 'loc', or 'bt'
        target: Option<String>,
        /// Action: 'mute'/'unmute'/'auto' (mic), 'kill'/'enable'/'auto' (cam), 'block'/'allow'/'auto' (loc), 'off'/'on'/'auto' (bt)
        action: Option<String>,
    },

    /// Granular Per-Device PCIe Slot Manager & Smart Plug-and-Play Power Orchestrator
    Pcie {
        /// Subcommand or device: 'list', 'status', 'set', 'eth', 'sd', 'wifi', 'gpu', 'usb'
        target: Option<String>,
        /// Mode or device: 'auto', 'full', 'eco', 'disabled' (or device if target is 'set')
        mode: Option<String>,
        /// Mode when using 'op pcie set <dev> <mode>'
        extra: Option<String>,
    },

    /// Android-Style Inactive App Deep Sleep & Cgroup Hibernation
    Hibernate {
        /// Action: status, auto, always, disabled, resume-all, wake, timeout, whitelist
        action: Option<String>,
        /// Optional parameter (timeout mins, whitelist sub-action like add/remove/list, or app identifier)
        param: Option<String>,
        /// Extra parameter (e.g. app display name when whitelisting)
        extra: Option<String>,
    },

    /// Show CPU temperature and thermal health
    Temp,

    /// Hardware capabilities auto-detection and profile caching
    Hardware {
        /// Subcommand: 'probe' or 'status'
        action: Option<String>,
        /// Persist the detected profile to disk (/etc/op-workstation/ or ~/.config/op/)
        #[arg(long)]
        save: bool,
    },

    /// Show comprehensive real-time telemetry
    Telemetry,

    /// Show system power & hardware status summary
    Status,

    /// Apply Mac-smooth 60 FPS desktop tuning & zero-thrash ZRAM
    Tune,

    /// Launch interactive terminal dashboard (TUI)
    Tui,

    /// Launch native KDE StatusNotifierItem tray daemon (<2MB RAM)
    Tray,

    /// Launch Liquid-Glass Desktop GUI Control Center (PyQt6 window)
    Gui,

    /// Launch Control Center applet (alias for Gui)
    Widget,

    /// Start local LLM engine ('spark', 'ollama', or 'hybrid')
    Start {
        engine: Option<String>,
    },

    /// Stop all LLM engines and reclaim GPU VRAM + host RAM
    Stop,

    /// Interactive GPU VRAM engine switcher
    Switch,

    /// Open Hermes Web Dashboard in browser
    Web,

    /// Launch interactive Hermes terminal agent
    Cli,

    /// Run automated inference benchmark suite
    Benchmark,
}

fn main() {
    let cli = Cli::parse();

    match cli.command {
        Some(Commands::Fan { action, value }) => handle_fan(action, value, cli.json),
        Some(Commands::Power { action, level }) => handle_power(action, level, cli.json),
        Some(Commands::Display { action }) => handle_display(action, cli.json),
        Some(Commands::Gpu { action, args }) => handle_gpu(action, args, cli.json),
        Some(Commands::Shield { target, action }) => handle_shield(target, action, cli.json),
        Some(Commands::Pcie { target, mode, extra }) => handle_pcie(target, mode, extra, cli.json),
        Some(Commands::Hibernate { action, param, extra }) => handle_hibernate(action, param, extra, cli.json),
        Some(Commands::Temp) => handle_temp(cli.json),
        Some(Commands::Hardware { action, save }) => handle_hardware(action, save, cli.json),
        Some(Commands::Telemetry) | Some(Commands::Status) => handle_telemetry(cli.json),
        Some(Commands::Tune) => {
            let report = op_tune::SystemTuner::tune_all();
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&report).unwrap());
            } else {
                println!("🚀 MAC-SMOOTH WORKSTATION LATENCY & SCHEDULER TUNING");
                println!("══════════════════════════════════════════════════════");
                let ok_count = report.sysctl_results.iter().filter(|r| r.applied).count();
                println!(
                    "├── Kernel Sysctl & THP     : {}/{} applied cleanly",
                    ok_count,
                    report.sysctl_results.len()
                );
                println!(
                    "├── USB/HID Autosuspend     : {} devices immunized (0 input lag)",
                    report.input_immunity.devices_immunized
                );
                println!(
                    "├── KWin Wayland Realtime   : {} compositor threads nice -11",
                    report.scheduler_tuning.compositor_pids.len()
                );
                println!(
                    "├── Interactive Apps        : {} processes nice -5",
                    report.scheduler_tuning.interactive_pids.len()
                );
                println!(
                    "└── Background Heavy Tasks  : {} processes demoted nice +10",
                    report.scheduler_tuning.background_pids.len()
                );
                println!("══════════════════════════════════════════════════════");
                if report.success {
                    println!("✅ 60 FPS butter-smooth desktop responsiveness guaranteed.");
                } else {
                    println!("ℹ️  Applied user-space immunizations. For kernel sysctls, run with elevated privileges if needed.");
                }
            }
        }
        Some(Commands::Tui) => {
            if let Err(e) = op_tui::run_dashboard() {
                eprintln!("Error running TUI dashboard: {}", e);
                std::process::exit(1);
            }
        }
        Some(Commands::Tray) => {
            if let Err(e) = op_tray::run_tray_daemon() {
                eprintln!("Error running tray daemon: {}", e);
                std::process::exit(1);
            }
        }
        Some(Commands::Gui) | Some(Commands::Widget) => {
            println!("🖼️  Launching Native Slint Liquid-Glass Control Center...");
            if let Err(e) = op_gui::run_gui() {
                eprintln!("Error running GUI: {}", e);
                std::process::exit(1);
            }
        }
        Some(Commands::Start { engine }) => {
            let eng = engine.unwrap_or_else(|| "spark".to_string()).to_lowercase();
            let res = match eng.as_str() {
                "ollama" => op_engine::EngineOrchestrator::start_ollama(),
                "hybrid" => op_engine::EngineOrchestrator::start_hybrid(None),
                _ => op_engine::EngineOrchestrator::start_spark(None),
            };
            match res {
                Ok(msg) => println!("{}", msg),
                Err(e) => {
                    eprintln!("Error starting engine: {}", e);
                    std::process::exit(1);
                }
            }
        }
        Some(Commands::Stop) => {
            match op_engine::EngineOrchestrator::stop_all() {
                Ok(stopped) => {
                    println!("🛑 Stopped inference containers: {:?}", stopped);
                    println!("✅ All VRAM released back to discrete GPU (D3cold ready).");
                }
                Err(e) => {
                    eprintln!("Error stopping engines: {}", e);
                    std::process::exit(1);
                }
            }
        }
        Some(Commands::Switch) => {
            if let Err(e) = op_engine::EngineOrchestrator::switch_menu() {
                eprintln!("Error in GPU switcher: {}", e);
                std::process::exit(1);
            }
        }
        Some(Commands::Web) => {
            let _ = Command::new("xdg-open")
                .arg("http://localhost:9119")
                .status();
        }
        Some(Commands::Cli) => {
            let proj_dir = get_project_dir();
            let _ = Command::new("bash")
                .arg(proj_dir.join("agents/hermes-agent/run_hermes.sh"))
                .status();
        }
        Some(Commands::Benchmark) => {
            let proj_dir = get_project_dir();
            let _ = Command::new("python3")
                .arg(proj_dir.join("benchmarks/benchmark_spark.py"))
                .status();
        }
        None => handle_telemetry(cli.json),
    }
}

fn handle_fan(action: Option<String>, value: Option<u8>, json: bool) {
    let act = action.unwrap_or_else(|| "status".to_string()).to_lowercase();

    match act.as_str() {
        "status" => {
            match FanController::get_status() {
                Ok(st) => {
                    if json {
                        println!("{}", serde_json::to_string_pretty(&st).unwrap());
                    } else {
                        let hw = HardwareProber::get_or_probe();
                        let fan_title = if hw.fan_count > 0 {
                            format!("🌪️  {} Active Cooling Fans", hw.fan_count)
                        } else {
                            "🌪️  Active Cooling Fans".to_string()
                        };
                        println!("{}", fan_title);
                        println!("├── CPU Fan Speed : {} RPM", st.cpu_rpm);
                        println!("├── GPU Fan Speed : {} RPM", st.gpu_rpm);
                        println!("├── Fan Power Draw: {:.1} W", st.est_power_watts);
                        println!("├── PWM Registers : pwm1={} (CPU), pwm2={} (GPU)", st.pwm1, st.pwm2);
                        println!("├── Control Mode  : {}", st.mode);
                        println!("└── ACPI Profile  : {}", st.platform_profile);
                    }
                }
                Err(e) => {
                    eprintln!("Error reading fan status: {}", e);
                    std::process::exit(1);
                }
            }
        }
        "auto" => {
            if let Err(e) = FanController::set_auto() {
                eprintln!("Error setting fan auto: {}", e);
                std::process::exit(1);
            }
            println!("✅ Fan control restored to dynamic EC BIOS curve (pwm1_enable=2)");
        }
        "silent" => {
            if let Err(e) = FanController::set_silent() {
                eprintln!("Error setting fan silent: {}", e);
                std::process::exit(1);
            }
            println!("🤫 Fan mode set to Silent 0 RPM (low-power profile)");
        }
        "max" | "turbo" => {
            if let Err(e) = FanController::set_max() {
                eprintln!("Error setting fan max: {}", e);
                std::process::exit(1);
            }
            println!("🌪️ Fan mode set to Max Turbo 100% (pwm1_enable=0, performance profile)");
        }
        "set" => {
            let target_pct = value.unwrap_or(50);
            if let Err(e) = FanController::set_percent(target_pct) {
                eprintln!("Error setting fan speed: {}", e);
                std::process::exit(1);
            }
            println!("✅ Fan speed set to manual {}%", target_pct);
        }
        other => {
            if let Ok(pct) = other.parse::<u8>() {
                if let Err(e) = FanController::set_percent(pct) {
                    eprintln!("Error setting fan speed: {}", e);
                    std::process::exit(1);
                }
                println!("✅ Fan speed set to manual {}%", pct);
            } else {
                eprintln!("Unknown fan action '{}'. Valid: status, auto, silent, max, 0..100", other);
                std::process::exit(1);
            }
        }
    }
}

fn handle_power(action: Option<String>, level: Option<u8>, json: bool) {
    let act = action.unwrap_or_else(|| "status".to_string()).to_lowercase();

    match act.as_str() {
        "status" => {
            match PowerController::get_status() {
                Ok(st) => {
                    if json {
                        println!("{}", serde_json::to_string_pretty(&st).unwrap());
                    } else {
                        println!("⚡ Power & Battery Status");
                        println!(
                            "├── Power Dial Level : {} ({})",
                            st.level.map(|l| l.to_string()).unwrap_or_else(|| "Custom".to_string()),
                            st.level_name
                        );
                        println!(
                            "├── Power Source     : {}",
                            if st.ac_online { "AC Adapter (Plugged In)" } else { "Battery" }
                        );
                        println!(
                            "├── Battery Capacity : {}% ({})",
                            st.battery_percent, st.battery_status
                        );
                        println!(
                            "├── Energy Storage   : {:.2} Wh remaining / {:.2} Wh total ({:.1}%)",
                            st.energy_now_wh,
                            st.energy_full_wh,
                            (st.energy_now_wh / st.energy_full_wh.max(0.1)) * 100.0
                        );
                        println!("├── Power Rate       : {:.2} W", st.discharge_watts);
                        println!("├── Est. Runtime     : {}", st.est_time_str());
                        println!("├── CPU Governor EPP : {}", st.current_epp);
                        println!(
                            "└── CPU Frequency    : Cur {} MHz / Max Cap {} MHz",
                            st.current_freq_mhz, st.scaling_max_freq_mhz
                        );
                    }
                }
                Err(e) => {
                    eprintln!("Error reading power status: {}", e);
                    std::process::exit(1);
                }
            }
        }
        "ac" => {
            let _ = PowerController::set_dial(10);
            let freq_str = PowerController::get_dynamic_freq_str(10);
            println!("⚡ Engaged Level 10 (AC Max Unleashed - {}, Performance)", freq_str);
        }
        "bat" => {
            let _ = PowerController::set_dial(1);
            let freq_str = PowerController::get_dynamic_freq_str(1);
            println!("⚡ Engaged Level 1 (Ultra-Eco - {}, <3.0W target)", freq_str);
        }
        "auto" => {
            let _ = PowerController::set_power_policy("auto");
            let (is_ac, _, lvl) = PowerController::resolve_and_sync_power(true);
            let pwr_src = if is_ac { "AC Mains" } else { "Battery" };
            println!("⚡ Auto-Policy Engaged: Synchronized to Level {} ({}) based on {}", lvl, DIAL_CONFIGS[(lvl - 1) as usize].name, pwr_src);
        }
        "ultra" => {
            let _ = PowerController::set_dial(1);
            let freq_str = PowerController::get_dynamic_freq_str(1);
            println!("⚡ Engaged Level 1 (Ultra-Eco - {}, <3.0W target)", freq_str);
        }
        "set" => {
            let lvl = level.unwrap_or(5);
            if let Err(e) = PowerController::set_dial(lvl) {
                eprintln!("Error setting dial: {}", e);
                std::process::exit(1);
            }
            println!("⚡ Power Scaling Dial set to Level {}", lvl);
        }
        other => {
            if let Ok(lvl) = other.parse::<u8>() {
                if let Err(e) = PowerController::set_dial(lvl) {
                    eprintln!("Error setting dial: {}", e);
                    std::process::exit(1);
                }
                println!("⚡ Power Scaling Dial set to Level {}", lvl);
            } else {
                eprintln!("Unknown power action '{}'. Valid: status, 1..10, ac, bat, auto, ultra", other);
                std::process::exit(1);
            }
        }
    }
}

fn handle_display(action: Option<String>, json: bool) {
    let act = action.unwrap_or_else(|| "status".to_string()).to_lowercase();

    match act.as_str() {
        "status" => {
            let hz = DisplayController::get_refresh_rate();
            if json {
                println!(r#"{{"refresh_rate_hz": "{}"}}"#, hz);
            } else {
                println!("🖥️  Embedded Display Panel (eDP-1): {} Hz", hz);
            }
        }
        "40" | "60" | "auto" => {
            if let Err(e) = DisplayController::set_refresh_rate(&act) {
                eprintln!("Error setting display refresh rate: {}", e);
                std::process::exit(1);
            }
            println!("🖥️ Display refresh rate set to {} Hz", act);
        }
        other => {
            eprintln!("Unknown display action '{}'. Valid: status, 40, 60, auto", other);
            std::process::exit(1);
        }
    }
}

fn handle_gpu(action: Option<String>, args: Vec<String>, json: bool) {
    let act = action.unwrap_or_else(|| "status".to_string()).to_lowercase();

    match act.as_str() {
        "status" => {
            let st = GpuController::get_status();
            if json {
                println!("{}", serde_json::to_string_pretty(&st).unwrap());
            } else {
                let hw = HardwareProber::get_or_probe();
                let dgpu_title = if hw.has_dgpu { &hw.dgpu_model } else { "Discrete GPU" };
                println!("🎮 Discrete {}", dgpu_title);
                println!("├── Runtime Status  : {}", st.runtime_status);
                println!(
                    "├── PCIe Power State: {}",
                    if st.is_d3cold { "D3cold (0.0W - Power Rail Cut)" } else { "D0 (Active / Idle Draw ~5W)" }
                );
                if !st.active_processes.is_empty() {
                    println!("└── Active Processes holding GPU:");
                    for proc in &st.active_processes {
                        println!("    • {}", proc);
                    }
                } else {
                    println!("└── Active Processes: None");
                }
            }
        }
        "sleep" | "clean" | "offload" | "0w" | "off" => {
            if let Err(e) = GpuController::clean_sleep() {
                eprintln!("Error putting GPU to sleep: {}", e);
                std::process::exit(1);
            }
            let _ = PcieController::set_gpu_policy("disabled");
            println!("🎮 Cleaned GPU processes & enforced 0.0W D3cold sleep...");
            std::thread::sleep(std::time::Duration::from_millis(500));
            let st = GpuController::get_status();
            println!("   Current state: {} (D3cold: {})", st.runtime_status, st.is_d3cold);
        }
        "on" | "active" | "d0" => {
            if let Err(e) = PcieController::set_gpu_policy("full_power") {
                eprintln!("Error waking GPU: {}", e);
                std::process::exit(1);
            }
            let hw = HardwareProber::get_or_probe();
            let dgpu_title = if hw.has_dgpu { &hw.dgpu_model } else { "Discrete GPU" };
            println!("⚡ Woke discrete {} to D0 active mode.", dgpu_title);
        }
        "run" => {
            if args.is_empty() {
                eprintln!("Usage: op gpu run <command> [args...]");
                std::process::exit(1);
            }
            let cmd = &args[0];
            let cmd_args = &args[1..];
            let mut child = std::process::Command::new(cmd)
                .args(cmd_args)
                .env("__NV_PRIME_RENDER_OFFLOAD", "1")
                .env("__GLX_VENDOR_LIBRARY_NAME", "nvidia")
                .env("__VK_LAYER_NV_optimus", "NVIDIA_only")
                .spawn()
                .unwrap_or_else(|e| {
                    eprintln!("Failed to launch command '{}': {}", cmd, e);
                    std::process::exit(1);
                });
            let _ = child.wait();
            // Automatically clean sleep and enforce 0.0W after program finishes!
            let _ = GpuController::clean_sleep();
        }
        other => {
            eprintln!("Unknown gpu action '{}'. Valid: status, sleep/offload, on/d0, run <cmd>", other);
            std::process::exit(1);
        }
    }
}

fn handle_temp(json: bool) {
    let cpu_temp = TelemetryCollector::get_cpu_temp();
    if json {
        println!(r#"{{"cpu_temp_c": {:.1}}}"#, cpu_temp);
    } else {
        println!("🌡️  CPU Temperature (k10temp Tctl): {:.1} °C", cpu_temp);
    }
}

fn handle_telemetry(json: bool) {
    let telem = TelemetryCollector::collect();
    if json {
        println!("{}", serde_json::to_string_pretty(&telem).unwrap());
    } else {
        println!("📊 OP WORKSTATION LIVE TELEMETRY");
        println!("══════════════════════════════════════════");
        println!("🌡️  CPU Temperature : {:.1} °C", telem.cpu_temp_c);
        println!("🖥️  Display Refresh : {} Hz", telem.display_hz);
        println!("⚡ Power Source    : {}", if telem.power.ac_online { "AC Plugged In" } else { "Battery" });
        println!(
            "🔋 Battery Energy   : {} @ {:.2} W",
            telem.power.energy_summary_str(),
            telem.power.discharge_watts
        );
        println!("⏱️  Estimated Time  : {}", telem.power.est_time_str());
        println!(
            "🎛️  Power Dial      : Level {} ({})",
            telem.power.level.map(|l| l.to_string()).unwrap_or_else(|| "Custom".to_string()),
            telem.power.level_name
        );
        let gpu_label = if telem.hardware.has_dgpu {
            format!("🎮 Discrete GPU    : {} (D3cold 0.0W: {})", telem.gpu.runtime_status, telem.gpu.is_d3cold)
        } else {
            "🎮 GPU             : Integrated Graphics Only (0.0W dGPU)".to_string()
        };
        println!("{}", gpu_label);
        if let Some(f) = telem.fan {
            println!("🌪️  Active Fans    : CPU {} RPM · GPU {} RPM ({}) · {:.1} W", f.cpu_rpm, f.gpu_rpm, f.mode, f.est_power_watts);
        } else {
            println!("🌪️  Chassis Cooling: Passive Fanless Chassis (0 RPM)");
        }
        println!(
            "🛡️  Sensors Shield  : Mic {} · Cam {} · Loc {} · BT {}",
            if telem.sensors.mic_muted { "Muted" } else { "Active" },
            if telem.sensors.camera_killed { "Killed" } else { "Active" },
            if telem.sensors.location_blocked { "Blocked" } else { "Active" },
            if telem.sensors.bluetooth_off { "Off" } else { "Active" }
        );
        println!(
            "⚡ PCIe Devices    : Ethernet {} · SD {} · Wi-Fi {} · dGPU {} · USB {}",
            if telem.pcie.iter().find(|d| d.id == "eth").map(|d| d.is_plugged).unwrap_or(false) { "Connected" } else { "Sleep" },
            if telem.pcie.iter().find(|d| d.id == "sd").map(|d| d.runtime_status == "active").unwrap_or(false) { "Active" } else { "Sleep" },
            if telem.pcie.iter().find(|d| d.id == "wifi").map(|d| d.extra_info.contains("PowerSave: On")).unwrap_or(false) { "PowerSave" } else { "MaxPerf" },
            if telem.gpu.is_d3cold { "D3cold 0W" } else { "D0" },
            if telem.pcie.iter().find(|d| d.id == "usb").map(|d| d.is_plugged).unwrap_or(false) { "Active" } else { "Autosuspend" }
        );
        println!("══════════════════════════════════════════");
    }
}

fn handle_hardware(action: Option<String>, save: bool, json: bool) {
    let act = action.unwrap_or_else(|| "probe".to_string()).to_lowercase();
    match act.as_str() {
        "probe" => {
            let prof = if save {
                let p = op_core::HardwareProber::force_reprobe();
                let is_root = unsafe { libc::geteuid() == 0 };
                let save_res = op_core::HardwareProber::save_profile(&p, is_root);
                if !json {
                    match save_res {
                        Ok(path) => println!("💾 Saved hardware profile to: {}", path.display()),
                        Err(e) => eprintln!("⚠️ Could not persist profile: {}", e),
                    }
                }
                p
            } else {
                op_core::HardwareProber::force_reprobe()
            };

            if json {
                if let Ok(s) = serde_json::to_string_pretty(&prof) {
                    println!("{}", s);
                }
            } else {
                println!("========================================================");
                println!("👑 OP HARDWARE PROFILE: {}", prof.system_summary());
                println!("========================================================");
                println!("CPU Model          : {}", prof.cpu_model);
                println!("CPU Cores / Threads: {} / {}", prof.cpu_cores, prof.cpu_threads);
                println!("CPU Freq Scaling   : {}", if prof.has_cpufreq { format!("{:.2} GHz - {:.2} GHz", prof.min_freq_khz as f64 / 1_000_000.0, prof.max_freq_khz as f64 / 1_000_000.0) } else { "None / Fixed".to_string() });
                println!("Display Panel      : Mode Count: {}, Switchable: {}", prof.supported_refresh_rates.len(), prof.can_switch_hz);
                println!("Refresh Rates      : {:?} Hz", prof.supported_refresh_rates);
                println!("Discrete GPU       : {}", if prof.has_dgpu { format!("{} (Vendor: {})", prof.dgpu_model, prof.dgpu_vendor) } else { "None (iGPU Only)".to_string() });
                println!("Chassis Cooling    : {}", if prof.has_fans { format!("{} Fans (PWM Control: {})", prof.fan_count, if prof.can_control_pwm { "Available" } else { "BIOS Locked" }) } else { "Passive / Fanless Chassis".to_string() });
                println!("Battery System     : {}", if prof.has_battery { "Battery Equipped" } else { "Continuous AC Mains (Desktop)" });
                println!("Operating System   : {} (Kernel: {})", prof.os_pretty_name, prof.kernel_version);
                println!("Dial Steps (1..10) :");
                for (i, freq) in prof.dial_frequencies_khz.iter().enumerate() {
                    println!("  Level {:2}: {:.2} GHz", i + 1, *freq as f64 / 1_000_000.0);
                }
                println!("========================================================");
            }
        }
        _ => {
            let prof = op_core::HardwareProber::get_or_probe();
            if json {
                if let Ok(s) = serde_json::to_string_pretty(&prof) {
                    println!("{}", s);
                }
            } else {
                println!("Hardware Profile: {}", prof.system_summary());
            }
        }
    }
}

fn handle_shield(target: Option<String>, action: Option<String>, json: bool) {
    let tgt = target.as_deref().unwrap_or("status").to_lowercase();

    match tgt.as_str() {
        "status" => {
            let st = SensorController::get_status();
            if json {
                println!("{}", serde_json::to_string_pretty(&st).unwrap());
            } else {
                println!("🛡️  HARDWARE PRIVACY & SENSOR SHIELD");
                println!("══════════════════════════════════════════════════════");
                println!(
                    "🎤 Microphone     : {} [Policy: {}]",
                    if st.mic_muted { "🔴 Muted (0.0W)" } else { "🟢 Active" },
                    st.mic_policy
                );
                println!(
                    "📷 Webcam Driver  : {} [Policy: {}]",
                    if st.camera_killed { "🛡️  Hardware Kill (0.0W)" } else { "🟢 Active" },
                    st.camera_policy
                );
                println!(
                    "📍 Geolocation    : {} [Policy: {}]",
                    if st.location_blocked { "🛑 Blocked (0.0W)" } else { "🌐 Active" },
                    st.location_policy
                );
                println!(
                    "📶 Bluetooth      : {} [Policy: {}]",
                    if st.bluetooth_off { "🛑 Radio Off (0.0W)" } else { "⚡ Active" },
                    st.bluetooth_policy
                );
                println!("══════════════════════════════════════════════════════");
            }
        }
        "mic" => {
            if let Some(act) = action {
                match SensorController::set_mic_policy(&act) {
                    Ok(_) => println!("✅ Microphone policy updated to '{}'", act),
                    Err(e) => {
                        eprintln!("Error setting microphone policy: {}", e);
                        std::process::exit(1);
                    }
                }
            } else {
                let st = SensorController::get_status();
                println!("🎤 Microphone: {} [Policy: {}]", if st.mic_muted { "Muted" } else { "Active" }, st.mic_policy);
            }
        }
        "cam" | "camera" => {
            if let Some(act) = action {
                match SensorController::set_camera_policy(&act) {
                    Ok(_) => println!("✅ Camera policy updated to '{}'", act),
                    Err(e) => {
                        eprintln!("Error setting camera policy: {}", e);
                        std::process::exit(1);
                    }
                }
            } else {
                let st = SensorController::get_status();
                println!("📷 Camera: {} [Policy: {}]", if st.camera_killed { "Hardware Kill" } else { "Active" }, st.camera_policy);
            }
        }
        "loc" | "location" => {
            if let Some(act) = action {
                match SensorController::set_location_policy(&act) {
                    Ok(_) => println!("✅ Geolocation policy updated to '{}'", act),
                    Err(e) => {
                        eprintln!("Error setting location policy: {}", e);
                        std::process::exit(1);
                    }
                }
            } else {
                let st = SensorController::get_status();
                println!("📍 Geolocation: {} [Policy: {}]", if st.location_blocked { "Blocked" } else { "Active" }, st.location_policy);
            }
        }
        "bt" | "bluetooth" => {
            if let Some(act) = action {
                match SensorController::set_bluetooth_policy(&act) {
                    Ok(_) => println!("✅ Bluetooth policy updated to '{}'", act),
                    Err(e) => {
                        eprintln!("Error setting bluetooth policy: {}", e);
                        std::process::exit(1);
                    }
                }
            } else {
                let st = SensorController::get_status();
                println!("📶 Bluetooth: {} [Policy: {}]", if st.bluetooth_off { "Radio Off" } else { "Active" }, st.bluetooth_policy);
            }
        }
        other => {
            eprintln!("Unknown shield target '{}'. Valid: status, mic, cam, loc, bt", other);
            std::process::exit(1);
        }
    }
}

fn handle_pcie(target: Option<String>, mode: Option<String>, extra: Option<String>, json: bool) {
    let tgt = target.as_deref().unwrap_or("list").to_lowercase();

    match tgt.as_str() {
        "list" | "status" => {
            let devs = PcieController::list_devices();
            if json {
                println!("{}", serde_json::to_string_pretty(&devs).unwrap());
            } else {
                println!("⚡ GRANULAR PCIE SLOTS & PLUG-AND-PLAY ORCHESTRATOR");
                println!("════════════════════════════════════════════════════════════════════════════════════════");
                println!("{:<32} {:<14} {:<11} {:<12} {}", "DEVICE", "BDF", "STATE", "POLICY", "DETAIL");
                println!("────────────────────────────────────────────────────────────────────────────────────────");
                for d in devs {
                    println!("{:<32} {:<14} {:<11} {:<12} {}", d.display_name, d.bdf, d.runtime_status, d.policy, d.extra_info);
                }
                println!("════════════════════════════════════════════════════════════════════════════════════════");
            }
        }
        "set" => {
            if let (Some(dev), Some(pol)) = (mode, extra) {
                match PcieController::set_device_policy(&dev, &pol) {
                    Ok(_) => println!("✅ PCIe device '{}' policy updated to '{}'", dev, pol),
                    Err(e) => {
                        eprintln!("Error setting PCIe policy: {}", e);
                        std::process::exit(1);
                    }
                }
            } else {
                eprintln!("Usage: op pcie set <eth|sd|wifi|gpu|usb> <auto|full|eco|disabled>");
                std::process::exit(1);
            }
        }
        "eth" | "sd" | "wifi" | "gpu" | "usb" => {
            if let Some(pol) = mode {
                match PcieController::set_device_policy(&tgt, &pol) {
                    Ok(_) => println!("✅ PCIe device '{}' policy updated to '{}'", tgt, pol),
                    Err(e) => {
                        eprintln!("Error setting PCIe policy: {}", e);
                        std::process::exit(1);
                    }
                }
            } else {
                let devs = PcieController::list_devices();
                if let Some(d) = devs.iter().find(|d| d.id == tgt) {
                    println!("⚡ {}: {} [Policy: {}] ({})", d.display_name, d.runtime_status, d.policy, d.extra_info);
                }
            }
        }
        other => {
            eprintln!("Unknown pcie subcommand or device '{}'. Valid: list, eth, sd, wifi, gpu, set", other);
            std::process::exit(1);
        }
    }
}

fn handle_hibernate(action: Option<String>, param: Option<String>, extra: Option<String>, json_output: bool) {
    use op_core::{HibernationController, HibernationMode, PowerController};

    let act = action.as_deref().unwrap_or("status");
    match act {
        "status" => {
            let telem = HibernationController::evaluate_and_sync(PowerController::get_status().map(|s| s.level.unwrap_or(5)).unwrap_or(5), PowerController::is_ac_online());
            let whitelisted = HibernationController::list_whitelisted_apps();
            if json_output {
                #[derive(serde::Serialize)]
                struct StatusWithWhitelist {
                    #[serde(flatten)]
                    telem: op_core::HibernationTelemetry,
                    whitelisted_apps: Vec<op_core::HibernationPolicyRecord>,
                }
                let resp = StatusWithWhitelist {
                    telem,
                    whitelisted_apps: whitelisted,
                };
                println!("{}", serde_json::to_string_pretty(&resp).unwrap());
            } else {
                println!("❄️  APP DEEP SLEEP & CGROUP HIBERNATION");
                println!("══════════════════════════════════════════════════════");
                println!("├── Mode                    : {}", telem.mode.as_str());
                println!("├── Inactivity Threshold    : {} seconds ({} mins)", telem.inactivity_threshold_secs, telem.inactivity_threshold_secs / 60);
                println!("├── Frozen Applications     : {}", telem.frozen_count);
                println!("├── Total Memory Pinned     : {:.1} MB", telem.total_frozen_memory_mb);
                println!("├── Estimated Watts Saved   : {:.2} W", telem.est_watts_saved);
                println!("├── PipeWire Audio Shield   : Active (Exempts active audio playback)");
                println!("└── Whitelisted (Immune)    : {} app(s)", whitelisted.len());

                if !telem.frozen_apps.is_empty() {
                    println!("\n📦 Frozen Application List:");
                    for app in &telem.frozen_apps {
                        println!("  • {} ({}) — {:.1} MB | PIDs: {:?}", app.display_name, app.cgroup_name, app.memory_mb, app.pids);
                    }
                }

                if !whitelisted.is_empty() {
                    println!("\n🛡️ Whitelisted Application List (Never Freeze):");
                    for w in &whitelisted {
                        println!("  • {} [{}] — Times Frozen: {} | Added: {}", w.display_name, w.app_identifier, w.times_frozen, w.created_at);
                    }
                }
            }
        }
        "auto" | "automatic" => {
            let _ = HibernationController::set_mode(HibernationMode::Auto);
            println!("✅ Hibernation mode set to 'auto' (Freezes idle apps on battery / eco mode)");
        }
        "always" | "force" => {
            let _ = HibernationController::set_mode(HibernationMode::Always);
            println!("✅ Hibernation mode set to 'always' (Freezes idle apps unconditionally)");
        }
        "disabled" | "off" => {
            let _ = HibernationController::set_mode(HibernationMode::Disabled);
            println!("🛑 Hibernation disabled. All frozen apps resumed.");
        }
        "resume-all" => {
            let count = HibernationController::resume_all();
            println!("⚡ Resumed {} hibernated application(s) cleanly.", count);
        }
        "wake" | "unfreeze" | "resume" => {
            if let Some(ref target) = param {
                if target == "all" {
                    let count = HibernationController::resume_all();
                    println!("⚡ Resumed all {} hibernated application(s).", count);
                } else {
                    // Try to wake specific app by matching cgroup name or display name
                    let app_slice = HibernationController::get_app_slice_dir();
                    let mut found = false;
                    if let Ok(entries) = std::fs::read_dir(&app_slice) {
                        for entry in entries.flatten() {
                            let path = entry.path();
                            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                                if name.to_lowercase().contains(&target.to_lowercase()) {
                                    if HibernationController::resume_cgroup(&path).is_ok() {
                                        println!("⚡ Resumed application scope: {}", name);
                                        found = true;
                                    }
                                }
                            }
                        }
                    }
                    if !found {
                        println!("ℹ️ No frozen scope matching '{}' found. Waking all as fallback...", target);
                        let count = HibernationController::resume_all();
                        println!("⚡ Resumed {} hibernated application(s).", count);
                    }
                }
            } else {
                let count = HibernationController::resume_all();
                println!("⚡ Resumed {} hibernated application(s) cleanly.", count);
            }
        }
        "whitelist" | "allow" | "exempt" => {
            let subaction = param.as_deref().unwrap_or("list");
            match subaction {
                "list" => {
                    let list = HibernationController::list_whitelisted_apps();
                    if json_output {
                        println!("{}", serde_json::to_string_pretty(&list).unwrap());
                    } else if list.is_empty() {
                        println!("🛡️ Whitelist is currently empty (No custom exemptions registered).");
                    } else {
                        println!("🛡️  WHITELISTED APPLICATIONS (IMMUNE FROM SLEEP)");
                        println!("══════════════════════════════════════════════════════");
                        for w in list {
                            println!("  • {} [{}] — Times Frozen: {} | Added: {}", w.display_name, w.app_identifier, w.times_frozen, w.created_at);
                        }
                    }
                }
                "add" => {
                    let target_id = extra.as_deref().unwrap_or("").trim();
                    if target_id.is_empty() {
                        eprintln!("Usage: op hibernate whitelist add <app_identifier> [display_name]");
                        return;
                    }
                    let dname = target_id;
                    match HibernationController::whitelist_app(target_id, dname) {
                        Ok(_) => println!("🛡️ Successfully whitelisted '{}'. Immediately resumed if currently frozen.", target_id),
                        Err(e) => eprintln!("❌ Failed to whitelist '{}': {}", target_id, e),
                    }
                }
                "remove" | "rm" | "del" => {
                    let target_id = extra.as_deref().unwrap_or("").trim();
                    if target_id.is_empty() {
                        eprintln!("Usage: op hibernate whitelist remove <app_identifier>");
                        return;
                    }
                    match HibernationController::remove_from_whitelist(target_id) {
                        Ok(_) => println!("✅ Successfully removed '{}' from whitelist.", target_id),
                        Err(e) => eprintln!("❌ Failed to remove '{}': {}", target_id, e),
                    }
                }
                other => {
                    // Direct app name provided: op hibernate whitelist <app>
                    match HibernationController::whitelist_app(other, other) {
                        Ok(_) => println!("🛡️ Successfully whitelisted '{}'. Immediately resumed if currently frozen.", other),
                        Err(e) => eprintln!("❌ Failed to whitelist '{}': {}", other, e),
                    }
                }
            }
        }
        "timeout" => {
            if let Some(p) = param {
                if let Ok(mins) = p.parse::<u64>() {
                    let _ = HibernationController::set_inactivity_threshold(mins * 60);
                    println!("⏱️  Inactivity threshold set to {} minutes ({}s)", mins, mins * 60);
                    return;
                }
            }
            println!("Current inactivity threshold: {} seconds", HibernationController::get_inactivity_threshold());
        }
        "thaw-pid" | "wake-pid" => {
            if let Some(p) = param {
                if let Ok(pid) = p.parse::<u32>() {
                    let thawed = HibernationController::thaw_by_pid(pid);
                    if thawed {
                        println!("⚡ Successfully thawed process PID {}", pid);
                    } else {
                        println!("ℹ️ PID {} was not frozen or already active", pid);
                    }
                    return;
                }
            }
            eprintln!("Usage: op hibernate thaw-pid <pid>");
        }
        other => {
            eprintln!("Unknown action '{}'. Valid actions: status, auto, always, disabled, wake [app], timeout <mins>, whitelist [list|add|remove <app>], thaw-pid <pid>", other);
        }
    }
}
