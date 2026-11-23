use op_core::HibernationController;
use zbus::blocking::connection::Builder;

struct OpThaw;

#[zbus::interface(name = "org.dgpl.OpThaw")]
impl OpThaw {
    /// Thaw/unfreeze application by PID using standard signed 32-bit integer (Qt/QJSEngine 'i')
    fn thaw_pid(&self, pid: i32) -> bool {
        if pid <= 0 {
            return false;
        }
        HibernationController::thaw_by_pid(pid as u32)
    }

    /// Freeze application by PID using standard signed 32-bit integer (Qt/QJSEngine 'i')
    fn freeze_pid(&self, pid: i32) -> bool {
        if pid <= 0 {
            return false;
        }
        HibernationController::freeze_by_pid(pid as u32)
    }

    /// Thaw/unfreeze application by PID using unsigned 32-bit integer ('u')
    fn thaw_pid_u(&self, pid: u32) -> bool {
        HibernationController::thaw_by_pid(pid)
    }

    /// Freeze application by PID using unsigned 32-bit integer ('u')
    fn freeze_pid_u(&self, pid: u32) -> bool {
        HibernationController::freeze_by_pid(pid)
    }

    fn ping(&self) -> String {
        "pong".to_string()
    }
}

pub fn ensure_kwin_script_installed() {
    let home = std::env::var("HOME").unwrap_or_else(|_| {
        let uid = unsafe { libc::getuid() };
        let pw = unsafe { libc::getpwuid(uid) };
        if !pw.is_null() {
            let dir = unsafe { std::ffi::CStr::from_ptr((*pw).pw_dir) };
            dir.to_string_lossy().to_string()
        } else {
            "/tmp".to_string()
        }
    });
    let script_dir = std::path::PathBuf::from(&home).join(".local/share/kwin/scripts/op-focus-thaw/contents/code");
    let script_file = script_dir.join("main.js");
    let meta_file = std::path::PathBuf::from(&home).join(".local/share/kwin/scripts/op-focus-thaw/metadata.json");

    let meta_content = r#"{
    "KPackageStructure": "KWin/Script",
    "KPlugin": {
        "Description": "Instantly unfreezes hibernated applications upon window focus or click",
        "Icon": "preferences-system-power-symbolic",
        "Id": "op-focus-thaw",
        "Name": "OP Hibernation Focus Auto-Thaw",
        "Authors": [{ "Name": "DGPL" }]
    },
    "X-Plasma-API": "javascript"
}"#;

    let script_content = include_str!("../kwin-scripts/op-focus-thaw/contents/code/main.js");

    let needs_update = if !script_file.exists() || !meta_file.exists() {
        true
    } else {
        match std::fs::read_to_string(&script_file) {
            Ok(cur) => cur != script_content,
            Err(_) => true,
        }
    };

    if needs_update {
        let _ = std::fs::create_dir_all(&script_dir);
        let _ = std::fs::write(&meta_file, meta_content);
        let _ = std::fs::write(&script_file, script_content);

        let _ = std::process::Command::new("kwriteconfig6")
            .args(["--file", "kwinrc", "--group", "Plugins", "--key", "op-focus-thawEnabled", "true"])
            .status();
        let _ = std::process::Command::new("busctl")
            .args(["--user", "call", "org.kde.KWin", "/Scripting", "org.kde.kwin.Scripting", "unloadScript", "s", "op-focus-thaw"])
            .status();
        let _ = std::process::Command::new("busctl")
            .args(["--user", "call", "org.kde.KWin", "/KWin", "org.kde.KWin", "reconfigure"])
            .status();
    }
}

pub fn start_thaw_dbus_server() {
    ensure_kwin_script_installed();

    std::thread::Builder::new()
        .name("op-dbus-thaw".to_string())
        .spawn(|| {
            let _conn = match Builder::session()
                .and_then(|b| b.name("org.dgpl.OpThaw"))
                .and_then(|b| b.serve_at("/org/dgpl/OpThaw", OpThaw))
                .and_then(|b| b.build())
            {
                Ok(c) => c,
                Err(e) => {
                    eprintln!("⚠️ Failed to initialize org.dgpl.OpThaw D-Bus service: {}", e);
                    return;
                }
            };

            println!("⚡ OpThaw D-Bus server active on org.dgpl.OpThaw (/org/dgpl/OpThaw)");

            // Loop to handle D-Bus events for OpThaw
            loop {
                // In blocking mode, Connection keeps processing incoming messages while referenced
                std::thread::park();
            }
        })
        .expect("Failed to spawn op-dbus-thaw thread");
}
