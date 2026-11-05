console.info("OP-FOCUS-THAW: KWin Script active");

workspace.windowActivated.connect(function(client) {
    if (client && client.pid > 0) {
        // Instantly unfreeze the cgroup of this focused window via OP Tray D-Bus
        callDBus("org.dgpl.OpThaw", "/org/dgpl/OpThaw", "org.dgpl.OpThaw", "ThawPid", client.pid);
    }
});
