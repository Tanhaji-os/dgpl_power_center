pub mod tray;

use ksni::blocking::TrayMethods;
use std::thread;
use std::time::Duration;

pub use tray::OpTray;

pub fn run_tray_daemon() -> Result<(), Box<dyn std::error::Error>> {
    println!("👑 Starting OP Native Rust Tray Daemon (KDE StatusNotifierItem)...");

    let tray = OpTray::new();
    let handle = tray
        .assume_sni_available(true)
        .spawn()
        .map_err(|e| format!("Failed to spawn StatusNotifierItem tray: {}", e))?;

    println!("✅ OP Tray Daemon active on D-Bus. Streaming telemetry every 3s (<3MB RAM)...");

    // Background loop to refresh telemetry every 3 seconds
    while !handle.is_closed() {
        thread::sleep(Duration::from_secs(3));
        handle.update(|t| {
            t.refresh();
        });
    }

    Ok(())
}
