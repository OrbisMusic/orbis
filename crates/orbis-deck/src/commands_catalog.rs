/// Metadata entry describing a built-in UI/control command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandDescriptor {
    pub name: &'static str,
    pub group: &'static str,
    pub description: &'static str,
    pub args_schema: &'static str,
}

const fn cmd(
    name: &'static str,
    group: &'static str,
    description: &'static str,
    args_schema: &'static str,
) -> CommandDescriptor {
    CommandDescriptor {
        name,
        group,
        description,
        args_schema,
    }
}

/// Authoritative catalog of UI, playback, queue, DSP, theme, layout, mod, and app commands.
pub const COMMAND_CATALOG: &[CommandDescriptor] = &[
    cmd(
        "playback.play",
        "playback",
        "Start or resume playback",
        "{}",
    ),
    cmd("playback.pause", "playback", "Pause active playback", "{}"),
    cmd(
        "playback.toggle",
        "playback",
        "Toggle play/pause state",
        "{}",
    ),
    cmd("playback.next", "playback", "Advance to next track", "{}"),
    cmd(
        "playback.prev",
        "playback",
        "Return to previous track",
        "{}",
    ),
    cmd(
        "playback.seek",
        "playback",
        "Seek position or delta",
        "{ seconds?: number >= 0, delta?: number }",
    ),
    cmd(
        "playback.volume",
        "playback",
        "Set volume percentage",
        "{ volume: number (0..=100) }",
    ),
    cmd(
        "playback.mute",
        "playback",
        "Set or toggle mute",
        "{ muted?: boolean }",
    ),
    cmd(
        "queue.play_track",
        "queue",
        "Play track immediately",
        "{ track_id: string }",
    ),
    cmd(
        "queue.enqueue",
        "queue",
        "Enqueue track",
        "{ track_id: string, position?: \"next\" | \"last\" }",
    ),
    cmd(
        "queue.orbit_radio",
        "queue",
        "Seed or start Orbit Radio",
        "{ seed_track_id?: string, limit?: 1..=100 }",
    ),
    cmd(
        "dsp.apply_profile",
        "dsp",
        "Apply DSP/gear profile",
        "{ profile_id: string }",
    ),
    cmd(
        "dsp.toggle_crossfeed",
        "dsp",
        "Toggle headphone crossfeed",
        "{ enabled?: boolean }",
    ),
    cmd(
        "theme.switch",
        "theme",
        "Switch active theme",
        "{ id: slug }",
    ),
    cmd(
        "theme.clone",
        "theme",
        "Clone theme to user slug",
        "{ slug: slug, id?: slug }",
    ),
    cmd(
        "theme.reset",
        "theme",
        "Restore studio-reference theme",
        "{}",
    ),
    cmd(
        "layout.toggle",
        "layout",
        "Toggle layout node visibility",
        "{ node_id: string }",
    ),
    cmd(
        "layout.show",
        "layout",
        "Show a layout node",
        "{ node_id: string }",
    ),
    cmd(
        "layout.hide",
        "layout",
        "Hide a layout node",
        "{ node_id: string }",
    ),
    cmd(
        "layout.resize",
        "layout",
        "Resize split or dock node",
        "{ node_id: string, size: number > 0 }",
    ),
    cmd(
        "layout.select",
        "layout",
        "Select active stack child",
        "{ stack_id: string, active: string | uint }",
    ),
    cmd(
        "layout.clone",
        "layout",
        "Clone layout to user slug",
        "{ slug: slug, id?: slug }",
    ),
    cmd("layout.reset", "layout", "Reset layout click state", "{}"),
    cmd(
        "mod.enable",
        "mod",
        "Enable mod in settings",
        "{ name: slug }",
    ),
    cmd(
        "mod.disable",
        "mod",
        "Disable mod in settings",
        "{ name: slug }",
    ),
    cmd(
        "mod.open",
        "mod",
        "Open or focus a mod",
        "{ name: slug, props?: object }",
    ),
    cmd(
        "mod.clone",
        "mod",
        "Clone mod to user slug",
        "{ name: slug, slug: slug }",
    ),
    cmd(
        "mod.reload",
        "mod",
        "Reload one or all mods",
        "{ name?: slug }",
    ),
    cmd(
        "overlay.close",
        "overlay",
        "Close active overlay",
        "{ id?: string }",
    ),
    cmd("window.reload", "window", "Reload workspace configs", "{}"),
    cmd(
        "window.resize",
        "window",
        "Resize the main window",
        "{ width: number, height?: number }",
    ),
    cmd("queue.shuffle", "queue", "Toggle shuffle", "{}"),
    cmd("queue.repeat", "queue", "Cycle repeat off/queue/one", "{}"),
    cmd(
        "dsp.set_band",
        "dsp",
        "Set one PEQ band gain (-15..15 dB)",
        "{ index: number, gain_db: number }",
    ),
    cmd(
        "dsp.set_preamp",
        "dsp",
        "Set PEQ preamp gain (-15..15 dB)",
        "{ gain_db: number }",
    ),
    cmd(
        "app.settings",
        "app",
        "Open or toggle Settings",
        "{ tab?: string }",
    ),
    cmd(
        "app.palette",
        "app",
        "Open Cmd+K command palette",
        "{ query?: string }",
    ),
    cmd("app.reset", "app", "Safe-reset workspace configs", "{}"),
    cmd("widgets.edit", "widgets", "Enter Edit Desktop Widgets mode", "{}"),
    cmd("widgets.add", "widgets", "Add a desktop widget in the first free cell", "{ kind: string }"),
    cmd("widgets.remove", "widgets", "Remove a desktop widget by id", "{ id: string }"),
    cmd("widgets.skin", "widgets", "Set the skin for all desktop widgets (glass|analog|neon|default)", "{ skin: string }"),
    cmd(
        "app.zoom_in",
        "app",
        "Increase UI zoom factor",
        "{ step?: number > 0 }",
    ),
    cmd(
        "app.zoom_out",
        "app",
        "Decrease UI zoom factor",
        "{ step?: number > 0 }",
    ),
    cmd("app.zoom_reset", "app", "Reset UI zoom to 1.0", "{}"),
];

/// Looks up a command descriptor by exact name.
pub fn find_command(name: &str) -> Option<&'static CommandDescriptor> {
    COMMAND_CATALOG.iter().find(|entry| entry.name == name)
}
