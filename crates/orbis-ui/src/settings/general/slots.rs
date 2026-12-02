use orbis_types::LayoutSlots;

#[derive(Clone, Copy)]
pub struct LayoutSlotDef {
    pub id_suffix: &'static str,
    pub label_key: &'static str,
    pub desc_key: &'static str,
    pub get: fn(LayoutSlots) -> bool,
    pub toggle: fn(&mut LayoutSlots),
}

pub const LAYOUT_SLOT_DEFS: [LayoutSlotDef; 8] = [
    LayoutSlotDef {
        id_suffix: "blur",
        label_key: "modal.slot_sidebar_blur",
        desc_key: "settings.slot_sidebar_blur_desc",
        get: |s| s.sidebar_blur,
        toggle: |s| s.sidebar_blur = !s.sidebar_blur,
    },
    LayoutSlotDef {
        id_suffix: "logo",
        label_key: "modal.slot_logo_pulse",
        desc_key: "settings.slot_logo_pulse_desc",
        get: |s| s.logo_pulse,
        toggle: |s| s.logo_pulse = !s.logo_pulse,
    },
    LayoutSlotDef {
        id_suffix: "menubar",
        label_key: "modal.slot_menubar",
        desc_key: "settings.slot_menubar_desc",
        get: |s| s.show_menubar_marquee,
        toggle: |s| s.show_menubar_marquee = !s.show_menubar_marquee,
    },
    LayoutSlotDef {
        id_suffix: "dock",
        label_key: "modal.slot_dock_cover",
        desc_key: "settings.slot_dock_cover_desc",
        get: |s| s.dock_cover_art,
        toggle: |s| s.dock_cover_art = !s.dock_cover_art,
    },
    LayoutSlotDef {
        id_suffix: "hero",
        label_key: "modal.slot_hero",
        desc_key: "settings.slot_hero_desc",
        get: |s| s.show_hero,
        toggle: |s| s.show_hero = !s.show_hero,
    },
    LayoutSlotDef {
        id_suffix: "shelf",
        label_key: "modal.slot_shelf",
        desc_key: "settings.slot_shelf_desc",
        get: |s| s.show_shelf,
        toggle: |s| s.show_shelf = !s.show_shelf,
    },
    LayoutSlotDef {
        id_suffix: "next",
        label_key: "modal.slot_up_next",
        desc_key: "settings.slot_next_desc",
        get: |s| s.show_up_next,
        toggle: |s| s.show_up_next = !s.show_up_next,
    },
    LayoutSlotDef {
        id_suffix: "spectro",
        label_key: "modal.slot_player_spectrogram",
        desc_key: "settings.slot_player_spectrogram_desc",
        get: |s| s.player_spectrogram,
        toggle: |s| s.player_spectrogram = !s.player_spectrogram,
    },
];

pub const HOME_MODULE_DEFS: [LayoutSlotDef; 4] = [
    LayoutSlotDef {
        id_suffix: "home-recent",
        label_key: "home.recent_title",
        desc_key: "settings.home_recent_desc",
        get: |s| s.home_recent,
        toggle: |s| s.home_recent = !s.home_recent,
    },
    LayoutSlotDef {
        id_suffix: "home-artists",
        label_key: "home.artists_title",
        desc_key: "settings.home_artists_desc",
        get: |s| s.home_artists,
        toggle: |s| s.home_artists = !s.home_artists,
    },
    LayoutSlotDef {
        id_suffix: "home-rated",
        label_key: "home.rated_title",
        desc_key: "settings.home_rated_desc",
        get: |s| s.home_rated,
        toggle: |s| s.home_rated = !s.home_rated,
    },
    LayoutSlotDef {
        id_suffix: "home-stats",
        label_key: "home.stats_title",
        desc_key: "settings.home_stats_desc",
        get: |s| s.home_stats,
        toggle: |s| s.home_stats = !s.home_stats,
    },
];
