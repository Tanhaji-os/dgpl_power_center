pub mod fan;
pub mod power;
pub mod display;
pub mod gpu;
pub mod telemetry;
pub mod sensors;
pub mod pcie;
pub mod hardware;
pub mod hibernation;
pub mod hibernation_db;

pub use fan::{FanController, FanStatus};
pub use power::{PowerController, PowerStatus, DIAL_CONFIGS};
pub use display::DisplayController;
pub use gpu::{GpuController, GpuStatus};
pub use telemetry::{TelemetryCollector, FullTelemetry};
pub use sensors::{SensorController, SensorStatus};
pub use pcie::{PcieController, PcieDeviceStatus};
pub use hardware::{HardwareProfile, HardwareProber};
pub use hibernation::{HibernationController, HibernationMode, HibernationTelemetry, FrozenAppInfo};
pub use hibernation_db::{HibernationDb, HibernationPolicyRecord};

use std::path::PathBuf;

/// Dynamic runtime directory resolution adhering to XDG standards and per-user isolation
pub fn get_runtime_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("XDG_RUNTIME_DIR") {
        let p = PathBuf::from(dir);
        if p.exists() {
            return p;
        }
    }
    let uid = unsafe { libc::getuid() };
    let fallback = PathBuf::from(format!("/run/user/{}", uid));
    if fallback.exists() {
        return fallback;
    }
    std::env::temp_dir()
}

/// Dynamic config directory resolution adhering to XDG standards
pub fn get_config_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("XDG_CONFIG_HOME") {
        return PathBuf::from(dir).join("op");
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join(".config").join("op");
    }
    std::env::temp_dir().join(".config").join("op")
}
