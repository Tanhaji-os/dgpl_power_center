// OP Workstation - Minimize-Driven Deep Sleep & Auto-Thaw KWin 6 Script
// Enforces:
// 1. Freeze on minimize ONLY if all windows of the application are minimized.
// 2. Instantaneous Zero-Latency Auto-Thaw (<0.05ms) on window restore, activation, or click.
// 3. Strict immunity for passive hotkey tools and background daemons.

console.info("OP-FOCUS-THAW: KWin 6 Script active");

var EXEMPT_PATTERNS = [
    "spectacle", "org.kde.spectacle", "flameshot", "krunner", "org.kde.krunner",
    "klipper", "copyq", "gpaste", "clipman", "polkit", "polkit-kde",
    "plasma", "plasmashell", "systemsettings", "op-power", "op-core",
    "antigravity", "code", "vscode", "konsole", "alacritty", "kitty",
    "wezterm", "gnome-terminal", "tmux", "xwaylandvideobridge",
    "notification", "dunst", "mako", "syncthing", "warpinator",
    "wireplumber", "pipewire", "pulseaudio", "geoclue", "upower"
];

function isExemptClient(client) {
    if (!client) return true;
    var rc = (client.resourceClass || "").toString().toLowerCase();
    var rn = (client.resourceName || "").toString().toLowerCase();
    var cap = (client.caption || "").toString().toLowerCase();

    for (var i = 0; i < EXEMPT_PATTERNS.length; i++) {
        var p = EXEMPT_PATTERNS[i];
        if (rc.indexOf(p) !== -1 || rn.indexOf(p) !== -1 || cap.indexOf(p) !== -1) {
            return true;
        }
    }
    return false;
}

function hasOtherUnminimizedWindow(client) {
    if (!client || !client.pid) return false;
    var list = workspace.windowList ? workspace.windowList() : (workspace.stackingOrder || []);
    for (var i = 0; i < list.length; i++) {
        var w = list[i];
        if (w && w !== client && w.normalWindow && !w.minimized) {
            // Check same PID
            if (w.pid === client.pid) {
                return true;
            }
            // Check same application resourceClass (e.g. org.kde.dolphin)
            if (client.resourceClass && w.resourceClass === client.resourceClass) {
                return true;
            }
        }
    }
    return false;
}

function registerWindow(client) {
    if (!client || !client.normalWindow) return;

    client.minimizedChanged.connect(function() {
        if (!client || client.pid <= 0) return;

        console.info("OP-FOCUS-THAW: minimizedChanged PID=" + client.pid + " caption=" + client.caption + " min=" + client.minimized);

        if (client.minimized) {
            // Edge Case 1: Check if exempt utility or hotkey tool
            if (isExemptClient(client)) {
                return;
            }
            // Edge Case 2: Multi-window check (do NOT freeze if another sibling window is open/visible)
            if (hasOtherUnminimizedWindow(client)) {
                console.info("OP-FOCUS-THAW: PID=" + client.pid + " has visible sibling window, skipping freeze");
                return;
            }
            // All windows of this app are minimized -> enter deep sleep
            callDBus("org.dgpl.OpThaw", "/org/dgpl/OpThaw", "org.dgpl.OpThaw", "FreezePid", client.pid);
        } else {
            // Restored / Unminimized -> Instantly wake up!
            callDBus("org.dgpl.OpThaw", "/org/dgpl/OpThaw", "org.dgpl.OpThaw", "ThawPid", client.pid);
        }
    });
}

// Register existing and newly opened windows
workspace.windowAdded.connect(registerWindow);
if (workspace.windowList) {
    workspace.windowList().forEach(registerWindow);
} else if (workspace.stackingOrder) {
    workspace.stackingOrder.forEach(registerWindow);
}

// Window activated / focused / clicked -> Instantly Thaw!
workspace.windowActivated.connect(function(client) {
    if (client && client.pid > 0) {
        callDBus("org.dgpl.OpThaw", "/org/dgpl/OpThaw", "org.dgpl.OpThaw", "ThawPid", client.pid);
    }
});

// Window closed / removed -> Thaw to ensure graceful process termination
workspace.windowRemoved.connect(function(client) {
    if (client && client.pid > 0) {
        callDBus("org.dgpl.OpThaw", "/org/dgpl/OpThaw", "org.dgpl.OpThaw", "ThawPid", client.pid);
    }
});
