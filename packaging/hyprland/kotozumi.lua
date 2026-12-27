-- For Hyprland Lua configurations (v0.57+). Enable only one variant at a time.
hl.window_rule({
    name = "kotozumi-reader-panel",
    match = { title = "^(Kotozumi Reader)$" },
    float = true,
    pin = true,
    no_initial_focus = true,
    size = "(monitor_w*0.26) (monitor_h*0.94)",
    move = "(monitor_w*0.735) (monitor_h*0.04)",
    opacity = "0.94 0.88",
    rounding = 10,
})
-- Adjust `size` and `move` to leave space for Waybar or Quickshell.
-- hl.window_rule({ match = { title = "^(Kotozumi Reader)$" }, tile = true, workspace = "8 silent", no_initial_focus = true })
-- hl.window_rule({ match = { title = "^(Kotozumi Reader)$" }, workspace = "special:kotozumi silent", no_initial_focus = true })
-- hl.bind("SUPER + R", hl.dsp.workspace.toggle_special("kotozumi"))
