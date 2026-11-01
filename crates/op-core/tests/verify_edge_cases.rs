use op_core::{
    DisplayController, GpuController, PowerController,
    TelemetryCollector,
};
use std::fs;
use std::time::Instant;

#[test]
fn test_dimension_1_boundary_and_negative() {
    // 1. Invalid power levels outside 1..=10 must return Err
    assert!(PowerController::set_dial(0).is_err(), "Level 0 must fail");
    assert!(PowerController::set_dial(11).is_err(), "Level 11 must fail");
    assert!(PowerController::set_dial(255).is_err(), "Level 255 must fail");

    // 2. Invalid display refresh rates must return Err
    assert!(DisplayController::set_refresh_rate("120").is_err(), "120Hz must fail");
    assert!(DisplayController::set_refresh_rate("invalid").is_err(), "Invalid string must fail");
    assert!(DisplayController::set_refresh_rate("").is_err(), "Empty string must fail");
}

#[test]
fn test_dimension_2_idempotency() {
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
    // 1. Embedded panel mode probe
    let (output_name, mode_60, mode_40) = DisplayController::probe_panel_modes();
    println!("Probed Panel: Output={}, Mode60={}, Mode40={}", output_name, mode_60, mode_40);
    assert!(!output_name.is_empty(), "Panel output name must not be empty");
    assert!(!mode_60.is_empty(), "Mode 60 ID must not be empty");
    assert!(!mode_40.is_empty(), "Mode 40 ID must not be empty");

    // 2. Battery directory discovery
    let bat_dir = PowerController::find_battery_dir();
    assert!(bat_dir.is_some(), "Battery directory must be found on laptop");
    let p = bat_dir.unwrap();
    println!("Discovered Battery Path: {:?}", p);
    assert!(p.exists(), "Battery path must exist");

    // 3. Battery telemetry calculation
    let (cap, status, watts, energy_now, energy_full) = PowerController::get_battery_info();
    println!("Battery info: cap={}%, status={}, watts={:.2}W, energy={:.1}/{:.1}Wh",
             cap, status, watts, energy_now, energy_full);
    assert!(cap <= 100, "Capacity must be <= 100%");
    assert!(energy_full > 10.0, "Battery full Wh must be realistic (>10Wh)");
    assert!(energy_now >= 0.0, "Remaining Wh must be non-negative");

    // 4. GPU PCI directory discovery
    let gpu_pci = GpuController::find_nvidia_pci_dir();
    println!("Discovered NVIDIA PCI Path: {:?}", gpu_pci);
    assert!(gpu_pci.exists(), "PCI directory must exist");
    let gpu_status = GpuController::get_status();
    println!("GPU Status: runtime={}, d3cold={}, power={:.1}W, apps={:?}",
             gpu_status.runtime_status, gpu_status.is_d3cold, gpu_status.est_power_watts, gpu_status.active_processes);

    // 5. Thermal reading
    let temp = TelemetryCollector::get_cpu_temp();
    println!("Live CPU Temp: {:.1}°C", temp);
    assert!(temp > 15.0 && temp < 105.0, "CPU temperature must be within realistic hardware range (15–105°C)");
}

#[test]
fn test_dimension_4_persistence_sync() {
    let _ = PowerController::set_dial(6);
    let user_mode = fs::read_to_string("/run/user/1000/op-power-mode").expect("Must read user mode file");
    assert_eq!(user_mode.trim(), "6");

    let user_rate = fs::read_to_string("/run/user/1000/op-refresh-rate").expect("Must read user rate file");
    assert_eq!(user_rate.trim(), "60");

    let detected = PowerController::detect_current_dial_level();
    assert_eq!(detected, Some(6));

    // Test Level 10 (AC Max Unleashed) does not get clamped/stuck at Level 6
    let _ = PowerController::set_dial(10);
    let user_mode_10 = fs::read_to_string("/run/user/1000/op-power-mode").expect("Must read user mode file");
    assert_eq!(user_mode_10.trim(), "10");
    let detected_10 = PowerController::detect_current_dial_level();
    assert_eq!(detected_10, Some(10), "Level 10 must persist and not be stuck at 6");

    // Clean up test environment: restore power policy and display override to auto
    let _ = PowerController::set_power_policy("auto");
    let _ = DisplayController::set_refresh_rate("auto");
}

#[test]
fn test_dimension_5_telemetry_performance_benchmark() {
    // Warm-up initial hardware cache
    let _ = TelemetryCollector::collect();

    // Benchmark steady-state 1-second telemetry loop performance
    let t0 = Instant::now();
    let telem = TelemetryCollector::collect();
    let elapsed = t0.elapsed();
    println!("Steady-state telemetry collected in: {:?}", elapsed);
    assert!(elapsed.as_millis() < 200, "Steady-state telemetry must finish in <200ms (real-time 1s loop budget)");

    assert!(telem.power.energy_full_wh > 0.0);
    assert!(!telem.display_hz.is_empty());
}
