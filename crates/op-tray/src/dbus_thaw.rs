use op_core::HibernationController;
use zbus::blocking::connection::Builder;

struct OpThaw;

#[zbus::interface(name = "org.dgpl.OpThaw")]
impl OpThaw {
    fn thaw_pid(&self, pid: u32) -> bool {
        HibernationController::thaw_by_pid(pid)
    }

    fn ping(&self) -> String {
        "pong".to_string()
    }
}

pub fn ensure_kwin_script_installed() {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/home/vikas".to_string());
    let script_dir = std::path::PathBuf::from(&home).join(".local/share/kwin/scripts/op-focus-thaw/contents/code");
    let script_file = script_dir.join("main.js");
    let meta_file = std::path::PathBuf::from(&home).join(".local/share/kwin/scripts/op-focus-thaw/metadata.json");

    if !script_file.exists() || !meta_file.exists() {
        let _ = std::fs::create_dir_all(&script_dir);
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
        let script_content = r#"console.info("OP-FOCUS-THAW: KWin Script active");

workspace.windowActivated.connect(function(client) {
    if (client && client.pid > 0) {
        callDBus("org.dgpl.OpThaw", "/org/dgpl/OpThaw", "org.dgpl.OpThaw", "ThawPid", client.pid);
    }
});"#;
        let _ = std::fs::write(&meta_file, meta_content);
        let _ = std::fs::write(&script_file, script_content);

        let _ = std::process::Command::new("kwriteconfig6")
            .args(["--file", "kwinrc", "--group", "Plugins", "--key", "op-focus-thawEnabled", "true"])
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
