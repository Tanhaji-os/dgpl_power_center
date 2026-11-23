use op_core::{
    DisplayController, GpuController, PcieController, PowerController,
    SensorController, TelemetryCollector,
};
use std::fs;
use std::path::Path;
use std::sync::Mutex;
use std::time::Instant;

// Hardware test mutex to serialize host hardware mutation across parallel test threads
static HARDWARE_MUTEX: Mutex<()> = Mutex::new(());

#[test]
fn test_dimension_1_boundary_and_negative() {
    let _guard = HARDWARE_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    // 1. Invalid power levels outside 1..=10 must return Err
    assert!(PowerController::set_dial(0).is_err(), "Level 0 must fail");
    assert!(PowerController::set_dial(11).is_err(), "Level 11 must fail");
    assert!(PowerController::set_dial(255).is_err(), "Level 255 must fail");

    // 2. Invalid display refresh rates must return Err
    let hw = op_core::HardwareProber::get_or_probe();
    let invalid_hz = (hw.max_refresh_hz + 999).to_string();
    assert!(DisplayController::set_refresh_rate(&invalid_hz).is_err(), "Invalid Hz must fail");
    assert!(DisplayController::set_refresh_rate("invalid").is_err(), "Invalid string must fail");
    assert!(DisplayController::set_refresh_rate("").is_err(), "Empty string must fail");
}

#[test]
fn test_dimension_2_idempotency() {
    let _guard = HARDWARE_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    // Idempotency: f(f(x)) == f(x)
    // 1. Dial level 5 set twice
    let res1 = PowerController::set_dial(5);
    assert!(res1.is_ok(), "Initial set_dial(5) must succeed");
    let status1 = PowerController::get_status().expect("Must read status");
    assert_eq!(status1.level, Some(5));

    let res2 = PowerController::set_dial(5);
    assert!(res2.is_ok(), "Idempotent set_dial(5) must succeed");
    let status2 = PowerController::get_status().expect("Must read status");
    assert_eq!(status2.level, Some(5));
    assert_eq!(status1.scaling_max_freq_mhz, status2.scaling_max_freq_mhz);

    // 2. Display rate set twice
    let d1 = DisplayController::set_refresh_rate("60");
    assert!(d1.is_ok(), "Initial 60Hz set must succeed");
    let d2 = DisplayController::set_refresh_rate("60");
    assert!(d2.is_ok(), "Idempotent 60Hz set must succeed");

    // Clean up test environment: restore display override to auto
    let _ = DisplayController::set_refresh_rate("auto");
}

#[test]
fn test_dimension_3_dynamic_hardware_discovery() {
    let _guard = HARDWARE_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    // 1. Embedded panel mode probe
    let (output_name, mode_max, mode_min, res) = DisplayController::probe_panel_modes();
    println!("Probed Panel: Output={}, ModeMax={}, ModeMin={}, Res={}", output_name, mode_max, mode_min, res);
    assert!(!output_name.is_empty(), "Panel output name must not be empty");
    assert!(!mode_max.is_empty(), "Mode Max ID must not be empty");
    assert!(!mode_min.is_empty(), "Mode Min ID must not be empty");
    assert!(!res.is_empty(), "Native panel resolution must not be empty");

    // 2. Battery directory discovery
    let bat_dir = PowerController::find_battery_dir();
    if let Some(p) = bat_dir {
        println!("Discovered Battery Path: {:?}", p);
        assert!(p.exists(), "Battery path must exist");

        // 3. Battery telemetry calculation
        let (cap, status, watts, energy_now, energy_full) = PowerController::get_battery_info();
        println!("Battery info: cap={}%, status={}, watts={:.2}W, energy={:.1}/{:.1}Wh",
                 cap, status, watts, energy_now, energy_full);
        assert!(cap <= 100, "Capacity must be <= 100%");
        assert!(energy_full > 10.0, "Battery full Wh must be realistic (>10Wh)");
        assert!(energy_now >= 0.0, "Remaining Wh must be non-negative");
    } else {
        println!("Desktop / VM mode: No physical battery present");
        assert!(PowerController::is_ac_online(), "Desktop without battery must report AC online");
    }

    // 4. GPU PCI directory discovery
    if GpuController::is_device_present() {
        let gpu_pci = GpuController::find_nvidia_pci_dir();
        println!("Discovered NVIDIA PCI Path: {:?}", gpu_pci);
        assert!(gpu_pci.exists(), "PCI directory must exist");
        let gpu_status = GpuController::get_status();
        println!("GPU Status: runtime={}, d3cold={}, power={:.1}W, apps={:?}",
                 gpu_status.runtime_status, gpu_status.is_d3cold, gpu_status.est_power_watts, gpu_status.active_processes);
    } else {
        println!("Non-NVIDIA system: discrete GPU reporting offline gracefully");
        let gpu_status = GpuController::get_status();
        assert!(gpu_status.runtime_status == "offline" || gpu_status.runtime_status.starts_with("iGPU Only"), "Status must be offline or iGPU Only");
    }

    // 5. Thermal reading
    let temp = TelemetryCollector::get_cpu_temp();
    println!("Live CPU Temp: {:.1}°C", temp);
    assert!(temp > 10.0 && temp < 105.0, "CPU temperature must be within realistic hardware range (10–105°C)");
}

#[test]
fn test_dimension_4_persistence_sync() {
    let _guard = HARDWARE_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let rt = op_core::get_runtime_dir();
    let _ = PowerController::set_dial(6);
    let user_mode = fs::read_to_string(rt.join("op-power-mode")).expect("Must read user mode file");
    assert_eq!(user_mode.trim(), "6");

    let user_rate = fs::read_to_string(rt.join("op-refresh-rate")).expect("Must read user rate file");
    let expected_rate = if PowerController::is_ac_online() { "60" } else { "40" };
    assert_eq!(user_rate.trim(), expected_rate);

    let detected = PowerController::detect_current_dial_level();
    assert_eq!(detected, Some(6));

    // Test Level 10 (AC Max Unleashed) does not get clamped/stuck at Level 6
    let _ = PowerController::set_dial(10);
    let user_mode_10 = fs::read_to_string(rt.join("op-power-mode")).expect("Must read user mode file");
    assert_eq!(user_mode_10.trim(), "10");
    let detected_10 = PowerController::detect_current_dial_level();
    assert_eq!(detected_10, Some(10), "Level 10 must persist and not be stuck at 6");

    // Clean up test environment: restore power policy and display override to auto
    let _ = PowerController::set_power_policy("auto");
    let _ = DisplayController::set_refresh_rate("auto");
}

#[test]
fn test_dimension_5_telemetry_performance_benchmark() {
    let _guard = HARDWARE_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    // Settle system after display switches
    std::thread::sleep(std::time::Duration::from_millis(150));
    // Warm-up initial hardware cache
    let _ = TelemetryCollector::collect();

    // Benchmark steady-state 1-second telemetry loop performance (<1000ms budget)
    let t0 = Instant::now();
    let telem = TelemetryCollector::collect();
    let elapsed = t0.elapsed();
    println!("Steady-state telemetry collected in: {:?}", elapsed);
    assert!(elapsed.as_millis() < 1000, "Steady-state telemetry must finish in <1000ms (real-time 1s loop budget)");

    assert!(telem.power.energy_full_wh > 0.0);
    assert!(!telem.display_hz.is_empty());
}

#[test]
fn test_dimension_6_sensors_shield() {
    let _guard = HARDWARE_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    // Preserve user's original policies before testing
    let orig_mic = SensorController::read_policy("mic", "disabled");
    let orig_cam = SensorController::read_policy("camera", "disabled");
    let orig_loc = SensorController::read_policy("location", "disabled");
    let orig_bt = SensorController::read_policy("bluetooth", "disabled");

    // 1. Boundary / Negative tests
    assert!(SensorController::set_mic_policy("invalid").is_err(), "Invalid mic policy must fail");
    assert!(SensorController::set_camera_policy("invalid").is_err(), "Invalid camera policy must fail");
    assert!(SensorController::set_location_policy("invalid").is_err(), "Invalid location policy must fail");
    assert!(SensorController::set_bluetooth_policy("invalid").is_err(), "Invalid bluetooth policy must fail");

    // 2. Microphone Control & Idempotency
    assert!(SensorController::set_mic_policy("disabled").is_ok(), "Muting mic must succeed");
    assert!(SensorController::is_mic_muted(), "Mic must report muted");
    assert!(SensorController::set_mic_policy("disabled").is_ok(), "Idempotent mute must succeed");
    assert!(SensorController::set_mic_policy("enabled").is_ok(), "Unmuting mic must succeed");
    assert!(!SensorController::is_mic_muted(), "Mic must report active");

    // 3. Camera Driver Kill & Rebind
    assert!(SensorController::set_camera_policy("disabled").is_ok(), "Disabling camera must succeed");
    let has_camera = Path::new("/dev/video0").exists();
    let has_uvc = Path::new("/sys/bus/usb/drivers/uvcvideo").exists();
    let can_elevate = unsafe { libc::getuid() == 0 }
        || std::process::Command::new("sudo").args(["-n", "true"]).status().map(|s| s.success()).unwrap_or(false);

    if has_camera && has_uvc && can_elevate {
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert!(SensorController::is_camera_killed(), "Camera device must be killed/unbound");
        assert!(!Path::new("/dev/video0").exists(), "/dev/video0 must not exist when camera is killed");

        assert!(SensorController::set_camera_policy("enabled").is_ok(), "Re-enabling camera must succeed");
        std::thread::sleep(std::time::Duration::from_millis(250));
        assert!(!SensorController::is_camera_killed(), "Camera device must be rebound");
        assert!(Path::new("/dev/video0").exists(), "/dev/video0 must exist when camera is enabled");
    } else {
        println!("Camera hardware unbind bypassed (unprivileged user or headless/virtual system)");
        assert!(SensorController::set_camera_policy("enabled").is_ok(), "Re-enabling camera must succeed");
    }

    // 4. Location Policy
    assert!(SensorController::set_location_policy("disabled").is_ok());
    assert!(SensorController::is_location_blocked());
    assert!(SensorController::set_location_policy("enabled").is_ok());
    assert!(!SensorController::is_location_blocked());

    // 5. Bluetooth Control
    assert!(SensorController::set_bluetooth_policy("disabled").is_ok());
    assert!(SensorController::is_bluetooth_off());
    assert!(SensorController::set_bluetooth_policy("enabled").is_ok());
    assert!(!SensorController::is_bluetooth_off());

    // 6. Aggregated Status Check
    let st = SensorController::get_status();
    println!("Aggregated Sensor Status: {:?}", st);
    assert_eq!(st.mic_policy, "enabled");
    assert_eq!(st.camera_policy, "enabled");
    assert_eq!(st.location_policy, "enabled");
    assert_eq!(st.bluetooth_policy, "enabled");

    // 7. Mandatory Teardown: Restore user's exact prior production policies
    let _ = SensorController::set_mic_policy(&orig_mic);
    let _ = SensorController::set_camera_policy(&orig_cam);
    let _ = SensorController::set_location_policy(&orig_loc);
    let _ = SensorController::set_bluetooth_policy(&orig_bt);
}

#[test]
fn test_dimension_7_pcie_granular() {
    let _guard = HARDWARE_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    // Preserve user's original PCIe policies before testing
    let orig_eth = PcieController::read_policy("eth", "auto_plug");
    let orig_sd = PcieController::read_policy("sd", "auto_plug");
    let orig_wifi = PcieController::read_policy("wifi", "auto_plug");
    let orig_gpu = PcieController::read_policy("gpu", "auto_plug");
    let orig_usb = PcieController::read_policy("usb", "auto_plug");

    // 1. Boundary / Negative tests
    assert!(PcieController::set_device_policy("nonexistent", "auto").is_err(), "Invalid device must fail");
    assert!(PcieController::set_device_policy("eth", "invalid_policy").is_err(), "Invalid policy must fail");

    // 2. Real PCIe Device Enumeration
    let devs = PcieController::list_devices();
    println!("Enumerated PCIe Devices ({}):", devs.len());
    for d in &devs {
        println!(" - {} [{}]: status={}, policy={}, info={}", d.display_name, d.bdf, d.runtime_status, d.policy, d.extra_info);
    }
    let profile = op_core::HardwareProber::get_or_probe();
    if profile.has_eth {
        assert!(devs.iter().any(|d| d.id == "eth"), "Must discover Ethernet interface");
    }
    if profile.has_sd {
        assert!(devs.iter().any(|d| d.id == "sd"), "Must discover SD Card reader");
    }
    if profile.has_wifi {
        assert!(devs.iter().any(|d| d.id == "wifi"), "Must discover Wi-Fi interface");
    }
    if profile.has_dgpu {
        assert!(devs.iter().any(|d| d.id == "gpu"), "Must discover discrete GPU");
    }

    // 3. SD Card Reader Driver Unbind & Rebind
    assert!(PcieController::set_sd_policy("disabled").is_ok(), "Unbinding SD reader must succeed");
    assert!(!PcieController::is_sd_bound(), "SD reader must report unbound");

    assert!(PcieController::set_sd_policy("auto_plug").is_ok(), "Rebinding SD reader must succeed");
    assert!(PcieController::is_sd_bound(), "SD reader must report bound");

    // 4. Wi-Fi PowerSave Toggle
    assert!(PcieController::set_wifi_policy("auto_plug").is_ok(), "Auto IEEE PS must succeed");
    assert!(PcieController::is_wifi_powersave_on(), "Wi-Fi powersave must be ON in auto_plug");

    assert!(PcieController::set_wifi_policy("full_power").is_ok(), "Low-ping full power must succeed");
    assert!(!PcieController::is_wifi_powersave_on(), "Wi-Fi powersave must be OFF in full_power");

    // 5. Ethernet Carrier Detection & Policy
    assert!(PcieController::set_eth_policy("auto_plug").is_ok(), "Setting eth auto_plug must succeed");
    let is_bound = PcieController::is_eth_bound();
    assert!(is_bound, "Ethernet driver must be bound in auto_plug");

    // 6. AMD USB4 / xHCI Host Controllers Autosuspend
    assert!(PcieController::set_usb_policy("full_power").is_ok(), "Setting usb full_power must succeed");
    assert!(PcieController::set_usb_policy("auto_plug").is_ok(), "Setting usb auto_plug must succeed");
    assert!(PcieController::is_usb_autosuspend_on(), "USB autosuspend must be on in auto_plug");

    // 7. Discrete GPU & Audio Dual-Function Power Gating
    if profile.has_dgpu {
        assert!(PcieController::set_gpu_policy("disabled").is_ok(), "Setting gpu disabled must succeed");
        let vga_pci = GpuController::find_nvidia_pci_dir();
        let audio_pci = GpuController::find_nvidia_audio_pci_dir();
        if vga_pci.exists() {
            let vga_ctrl = std::fs::read_to_string(vga_pci.join("power/control")).unwrap_or_default();
            assert_eq!(vga_ctrl.trim(), "auto", "VGA power/control must be auto on disabled/sleep");
        }
        if audio_pci.exists() {
            let audio_ctrl = std::fs::read_to_string(audio_pci.join("power/control")).unwrap_or_default();
            assert_eq!(audio_ctrl.trim(), "auto", "Audio power/control must be auto on disabled/sleep");
        }
    }

    // 8. Mandatory Teardown: Restore user's exact prior production policies
    let _ = PcieController::set_eth_policy(&orig_eth);
    let _ = PcieController::set_sd_policy(&orig_sd);
    let _ = PcieController::set_wifi_policy(&orig_wifi);
    let _ = PcieController::set_gpu_policy(&orig_gpu);
    let _ = PcieController::set_usb_policy(&orig_usb);
}

#[test]
fn test_dimension_8_app_hibernation_and_cgroup_freeze_lifecycle() {
    use op_core::{HibernationController, HibernationMode};
    use std::collections::HashSet;

    let _guard = HARDWARE_MUTEX.lock().unwrap_or_else(|e| e.into_inner());

    // 1. Boundary: Loose Mode Parsing
    assert_eq!(HibernationMode::from_str_loose("auto"), HibernationMode::Auto);
    assert_eq!(HibernationMode::from_str_loose("AUTOMATIC"), HibernationMode::Auto);
    assert_eq!(HibernationMode::from_str_loose("always"), HibernationMode::Always);
    assert_eq!(HibernationMode::from_str_loose("forced"), HibernationMode::Always);
    assert_eq!(HibernationMode::from_str_loose("disabled"), HibernationMode::Disabled);
    assert_eq!(HibernationMode::from_str_loose("off"), HibernationMode::Disabled);
    assert_eq!(HibernationMode::from_str_loose("invalid_mode"), HibernationMode::Disabled);

    // 2. Boundary: Inactivity Threshold Clamp Bounds
    let orig_timeout = HibernationController::get_inactivity_threshold();
    assert!(HibernationController::set_inactivity_threshold(10).is_ok());
    assert_eq!(HibernationController::get_inactivity_threshold(), 30, "Values < 30s must clamp to 30s");
    assert!(HibernationController::set_inactivity_threshold(5000).is_ok());
    assert_eq!(HibernationController::get_inactivity_threshold(), 3600, "Values > 3600s must clamp to 3600s");
    assert!(HibernationController::set_inactivity_threshold(300).is_ok());
    assert_eq!(HibernationController::get_inactivity_threshold(), 300);

    // 3. Audio Immunity Shield: Active Audio PIDs are strictly immune from deep sleep
    let mut audio_pids = HashSet::new();
    audio_pids.insert(12345);
    assert!(
        HibernationController::is_exempt("app-spotify-scope", &[12345], &audio_pids),
        "Process playing audio MUST be strictly exempt from hibernation!"
    );
    assert!(
        !HibernationController::is_exempt("app-spotify-scope", &[99999], &audio_pids),
        "Process not in audio_pids is not automatically exempt"
    );

    // 4. System Services, Hotkey Handlers & Developer Tools Exemption
    assert!(HibernationController::is_exempt("app-antigravity-ide.service", &[100], &HashSet::new()));
    assert!(HibernationController::is_exempt("app-qterminal.service", &[101], &HashSet::new()));
    assert!(HibernationController::is_exempt("app-systemd.scope", &[1], &HashSet::new()));
    assert!(HibernationController::is_exempt("pipewire", &[102], &HashSet::new()));
    assert!(HibernationController::is_exempt("wireplumber", &[103], &HashSet::new()));
    assert!(HibernationController::is_exempt("kwin_wayland", &[104], &HashSet::new()));
    assert!(HibernationController::is_exempt("app-org.kde.spectacle-1234.scope", &[105], &HashSet::new()), "Spectacle must be strictly exempt");
    assert!(HibernationController::is_exempt("flameshot", &[106], &HashSet::new()), "Flameshot must be strictly exempt");
    assert!(HibernationController::is_exempt("app-krunner.scope", &[107], &HashSet::new()), "KRunner must be strictly exempt");
    assert!(HibernationController::is_exempt("klipper", &[108], &HashSet::new()), "Klipper must be strictly exempt");

    // 5. App Slice Cgroup Directory Resolution
    let app_slice = HibernationController::get_app_slice_dir();
    assert!(app_slice.exists(), "User app.slice cgroup directory must exist on cgroup v2 Linux hosts");

    // 6. Idempotent Policy Transitions
    let orig_mode = HibernationController::get_mode();
    assert!(HibernationController::set_mode(HibernationMode::Disabled).is_ok());
    assert_eq!(HibernationController::get_mode(), HibernationMode::Disabled);

    let telem_disabled = HibernationController::evaluate_and_sync(5, false);
    assert!(!telem_disabled.enabled);
    assert_eq!(telem_disabled.frozen_count, 0);

    assert!(HibernationController::set_mode(HibernationMode::Auto).is_ok());
    assert_eq!(HibernationController::get_mode(), HibernationMode::Auto);

    let telem_auto = HibernationController::evaluate_and_sync(5, false);
    assert!(telem_auto.enabled);

    // 7. Emergency Resume All
    let resumed = HibernationController::resume_all();
    println!("Resumed {} apps during test teardown", resumed);

    // 8. Mandatory Teardown: Restore user prior policies
    let _ = HibernationController::set_mode(orig_mode);
    let _ = HibernationController::set_inactivity_threshold(orig_timeout);
}

#[test]
fn test_dimension_9_hibernation_sqlite_db_and_whitelisting() {
    use op_core::{HibernationController, HibernationDb};
    use std::fs;
    use std::path::PathBuf;

    let _guard = HARDWARE_MUTEX.lock().unwrap_or_else(|e| e.into_inner());

    let test_db_path = PathBuf::from(format!("/tmp/test_op_hibernation_{}.db", std::process::id()));
    if test_db_path.exists() {
        let _ = fs::remove_file(&test_db_path);
    }

    // 1. Database Creation & Schema Verification
    let db = HibernationDb::open_from_path(&test_db_path)
        .expect("Failed to open SQLite database in WAL mode");

    // 2. Boundary: Reject invalid identifiers
    assert!(db.set_policy("", "Empty App", "never_freeze").is_err(), "Empty identifier must be rejected");
    assert!(db.set_policy(" ", "Space App", "never_freeze").is_err(), "Whitespace identifier must be rejected");
    assert!(db.set_policy("a", "Short App", "never_freeze").is_err(), "Single character identifier must be rejected");

    // 3. Insert and Idempotent Update
    assert!(db.set_policy("  chrome  ", " Google Chrome ", "never_freeze").is_ok());
    assert_eq!(db.get_policy("chrome"), Some("never_freeze".to_string()));
    assert_eq!(db.get_policy("CHROME"), Some("never_freeze".to_string()));

    // Idempotent update with new display name
    assert!(db.set_policy("chrome", "Google Chrome Enterprise", "never_freeze").is_ok());
    let list_wh = db.list_whitelisted();
    assert_eq!(list_wh.len(), 1);
    assert_eq!(list_wh[0].app_identifier, "chrome");
    assert_eq!(list_wh[0].display_name, "Google Chrome Enterprise");

    // 4. Multi-Vector Whitelist Matching
    assert!(db.is_whitelisted("chrome"), "Exact match must succeed");
    assert!(db.is_whitelisted("app-chrome-1234.scope"), "Substring cgroup scope match must succeed");
    assert!(db.is_whitelisted("app-google-chrome.scope"), "Cgroup scope match containing identifier must succeed");
    assert!(db.is_whitelisted("Google Chrome Enterprise"), "Display name match must succeed");
    assert!(!db.is_whitelisted("firefox"), "Unrelated app must not be whitelisted");
    assert!(!db.is_whitelisted(""), "Empty string check must return false");
    assert!(!db.is_whitelisted("c"), "Single char check must return false without matching");

    // 5. Freeze Event Analytics Recording
    db.record_freeze_event("firefox", "Mozilla Firefox");
    let policies = db.list_all_policies();
    let ff = policies.iter().find(|p| p.app_identifier == "firefox").expect("Firefox must be recorded");
    assert_eq!(ff.times_frozen, 1);
    assert_eq!(ff.policy, "auto");

    // Record again to verify increment
    db.record_freeze_event("firefox", "Mozilla Firefox");
    let policies2 = db.list_all_policies();
    let ff2 = policies2.iter().find(|p| p.app_identifier == "firefox").unwrap();
    assert_eq!(ff2.times_frozen, 2);

    // 6. Whitelist Filtering
    let only_wh = db.list_whitelisted();
    assert_eq!(only_wh.len(), 1);
    assert_eq!(only_wh[0].app_identifier, "chrome");

    // 7. Policy Removal
    assert!(db.remove_policy("chrome").is_ok());
    assert!(!db.is_whitelisted("chrome"));
    assert_eq!(db.list_whitelisted().len(), 0);
    assert!(db.remove_policy("nonexistent").is_ok());
    assert!(db.remove_policy("").is_ok());

    // 8. HibernationController Live Integration Test
    let live_id = "test_live_app_immunity";
    assert!(HibernationController::whitelist_app(live_id, "Test Live Immunity").is_ok());
    let all_live = HibernationController::list_whitelisted_apps();
    assert!(all_live.iter().any(|a| a.app_identifier == live_id));
    assert!(HibernationController::remove_from_whitelist(live_id).is_ok());
    let all_live_after = HibernationController::list_whitelisted_apps();
    assert!(!all_live_after.iter().any(|a| a.app_identifier == live_id));

    // 9. Teardown
    let _ = fs::remove_file(&test_db_path);
    let _ = fs::remove_file(format!("{}-wal", test_db_path.display()));
    let _ = fs::remove_file(format!("{}-shm", test_db_path.display()));
}

#[test]
fn test_dimension_10_freeze_thaw_by_pid_and_edge_cases() {
    use op_core::{HibernationController, HibernationMode};

    let _guard = HARDWARE_MUTEX.lock().unwrap_or_else(|e| e.into_inner());

    // 1. Boundary: PID 0 must return false immediately
    assert!(!HibernationController::freeze_by_pid(0), "freeze_by_pid(0) must return false");
    assert!(!HibernationController::thaw_by_pid(0), "thaw_by_pid(0) must return false");

    // 2. Boundary: Non-existent PID must return false safely without panic
    assert!(!HibernationController::freeze_by_pid(99_999_999), "Non-existent PID must return false");
    assert!(!HibernationController::thaw_by_pid(99_999_999), "Non-existent PID must return false");

    // 3. System Immunity: PID 1 (systemd / init) must NEVER freeze
    assert!(!HibernationController::freeze_by_pid(1), "PID 1 must NEVER be frozen");

    // 4. Developer / Test Process Immunity: Current test process MUST NEVER freeze
    let my_pid = std::process::id();
    assert!(!HibernationController::freeze_by_pid(my_pid), "Cargo test runner process must be strictly exempt");

    // 5. Audio Immunity: Active audio PIDs are protected
    let audio_pids = HibernationController::get_audio_playing_pids();
    for &apid in &audio_pids {
        assert!(!HibernationController::freeze_by_pid(apid), "Active audio PID must never freeze");
    }

    // 6. Mode Disabled Immunity: When mode is Disabled, freeze_by_pid must reject
    let orig_mode = HibernationController::get_mode();
    let _ = HibernationController::set_mode(HibernationMode::Disabled);
    assert!(!HibernationController::freeze_by_pid(my_pid));

    // 7. Verify evaluate_and_sync NEVER freezes running applications based on idle CPU
    let _ = HibernationController::set_mode(HibernationMode::Auto);
    let telem_before = HibernationController::evaluate_and_sync(5, false);
    // Running evaluate_and_sync again must NOT increase frozen_count since no windows were minimized
    let telem_after = HibernationController::evaluate_and_sync(5, false);
    assert_eq!(telem_before.frozen_count, telem_after.frozen_count,
               "evaluate_and_sync must NEVER freeze active applications based on CPU idle");

    // 8. Idempotency: Calling thaw_by_pid on an already unfreezed process is safe
    let _ = HibernationController::thaw_by_pid(my_pid);

    // 9. Teardown: Restore prior mode
    let _ = HibernationController::set_mode(orig_mode);
}

#[test]
fn test_dimension_11_media_stream_immunity_and_dynamic_config_dir() {
    use op_core::HibernationController;

    println!("\n============================================================");
    println!("🧪 DIMENSION 11: MULTI-MEDIA STREAM IMMUNITY & DYNAMIC CONFIG DIR");
    println!("============================================================");

    // 1. Dynamic Config Directory Resolution
    let cfg_dir = op_core::get_config_dir();
    println!("Resolved op config directory: {:?}", cfg_dir);
    assert!(!cfg_dir.to_string_lossy().is_empty());
    assert!(
        cfg_dir.to_string_lossy().contains(".config/op"),
        "Config directory must resolve to user .config/op: {:?}",
        cfg_dir
    );

    // 2. Multi-Media Stream Immunity Verification
    let mut media_pids = std::collections::HashSet::new();
    let fake_media_pid = 77777;
    media_pids.insert(fake_media_pid);

    let is_exempt = HibernationController::is_exempt("app.slice/user-app.service", &[fake_media_pid], &media_pids);
    assert!(is_exempt, "Process with active media/audio stream MUST be strictly exempt from deep sleep");

    let is_not_exempt = HibernationController::is_exempt("app.slice/user-app.service", &[88888], &media_pids);
    assert!(!is_not_exempt, "Generic user app without active media stream is not exempt by audio shield");
}
