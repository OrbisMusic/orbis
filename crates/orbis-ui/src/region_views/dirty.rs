//! Why views redraw ([`Dirty`]) and which ones ([`Region`]); [`OrbisApp::dirty_regions`] is the one table between them.

use crate::native_slots::{SlotSurface, classify_slot};
use crate::render_counters::{LayerKind, ViewKey};
use crate::state::{ActiveNav, OrbisApp};
use gpui::SharedString;
use orbis_deck::NativeSlot;
use std::ops::{BitOr, BitOrAssign};

// Bits 0..31 are the native slots in `NativeSlot` order, then the root, the player bar and its four parts, the ten
// layers, one bit for every mod block, and one for those of them that move.
const ROOT: u32 = 31;
const PLAYER_BAR: u32 = 32;
const LAYER0: u32 = 37;
const MODS: u32 = 47;
const MODS_LIVE: u32 = 48;
const _: () = assert!(NativeSlot::ALL.len() == ROOT as usize, "one region bit per native slot");

/// A set of views ([`ViewKey`]s), one bit each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Region(u64);

impl Region {
    pub const NONE: Self = Self(0);
    pub const ALL: Self = Self(u64::MAX);
    /// Every mod block.
    pub const MOD_ALL: Self = Self(1 << MODS);
    /// The mod blocks that move by themselves; the others keep their picture. No view hosts it, so the root pass
    /// always runs for those it draws inline.
    pub const MOD_LIVE: Self = Self(1 << MODS_LIVE);
    /// The player bar's four parts (the bar itself is an uncached row of the root pass).
    pub const PLAYER: Self = Self(0b1_1110 << PLAYER_BAR);

    #[must_use]
    pub fn of(k: &ViewKey) -> Self {
        Self(1 << bit(k))
    }

    #[must_use]
    pub fn contains(self, k: &ViewKey) -> bool {
        self.intersects(Self::of(k))
    }

    #[must_use]
    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    #[must_use]
    pub fn intersects(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }

    #[must_use]
    pub fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    /// Every slot that shows a page: the stage router, the fixed pages, the playlist and the library of the amp skins.
    #[must_use]
    pub fn stage() -> Self {
        let page = |s: &&NativeSlot| {
            matches!(classify_slot(**s), SlotSurface::Stage | SlotSurface::Page(_) | SlotSurface::Playlist)
                || matches!(s, NativeSlot::ClassicAmp | NativeSlot::FloatAmp | NativeSlot::CobaltAmp)
        };
        NativeSlot::ALL.iter().filter(page).fold(Self::NONE, |r, s| r | Self::of(&ViewKey::Slot(*s)))
    }

    /// Adds the views that draw another view's content: the compact sidebar drawer (the sidebar), the settings modal
    /// (the Settings page), and the blocks of the small players (the mini player layer).
    #[must_use]
    pub fn with_mirrors(self) -> Self {
        let of = |k: ViewKey| Self::of(&k);
        let mirror = |r: Self, from: Self, to: Self| if r.intersects(from) { r | to } else { r };
        let mini = of(ViewKey::Layer(LayerKind::MiniPlayer));
        let r = mirror(self, of(ViewKey::Slot(NativeSlot::Sidebar)), of(ViewKey::Layer(LayerKind::Drawers)));
        let r = mirror(r, of(ViewKey::Slot(NativeSlot::Settings)), of(ViewKey::Layer(LayerKind::SettingsModal)));
        [NativeSlot::MiniPlayer, NativeSlot::BoomboxAmp, NativeSlot::PocketAmp, NativeSlot::HeadAmp]
            .into_iter()
            .fold(r, |r, s| mirror(r, mini, of(ViewKey::Slot(s))))
    }
}

impl BitOr for Region {
    type Output = Self;
    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

impl BitOrAssign for Region {
    fn bitor_assign(&mut self, other: Self) {
        self.0 |= other.0;
    }
}

fn bit(k: &ViewKey) -> u32 {
    match k {
        ViewKey::Slot(s) => *s as u32,
        ViewKey::Root => ROOT,
        ViewKey::PlayerBar => PLAYER_BAR,
        ViewKey::PlayerMeta => PLAYER_BAR + 1,
        ViewKey::PlayerTransport => PLAYER_BAR + 2,
        ViewKey::PlayerClock => PLAYER_BAR + 3,
        ViewKey::PlayerRight => PLAYER_BAR + 4,
        ViewKey::Layer(l) => LAYER0 + *l as u32,
        ViewKey::Mod(_) => MODS,
    }
}

/// What changed, so [`OrbisApp::invalidate`] redraws only the views that show it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dirty {
    /// The clock's whole second moved.
    ClockSecond,
    /// The seek-bar head moved to another column, or the playing track's waveform landed.
    BarColumn,
    /// The whole percent played moved.
    PlayedPercent,
    /// Playing, paused or previewing.
    Transport,
    /// Another current track.
    Track,
    /// Volume, mute or volume mode.
    Volume,
    /// The queue's content or position.
    Queue,
    /// DSP, fidelity ledger or output device.
    Fidelity,
    /// Catalog rows or a library listing.
    Library,
    /// Another page.
    Nav,
    /// A toast came, went or moved.
    Toast,
    /// An overlay layer opened, closed or changed.
    Layer(LayerKind),
    /// State only one view draws; a page slot means that page wherever it shows.
    Local(ViewKey),
    /// Page state shared by every page (popover menus, selects, filters): whichever page slots are placed.
    Pages,
    /// Live audio levels.
    Meter,
    /// One mod block's tree.
    Mod(SharedString),
    /// Theme, zoom, locale, layout: every view.
    All,
}

impl Dirty {
    /// The Settings page, shown as a page or as the settings modal.
    pub(crate) fn settings() -> [Self; 2] {
        [Self::Local(ViewKey::Slot(NativeSlot::Settings)), Self::Layer(LayerKind::SettingsModal)]
    }

    /// Core answers that pages, modals and the titlebar's bookmark star read while they draw (lens, tags, credits,
    /// editions, bookmarks).
    pub(crate) fn lookups() -> [Self; 3] {
        [Self::Library, Self::Layer(LayerKind::Modal), Self::Layer(LayerKind::Titlebar)]
    }
}

impl OrbisApp {
    /// The one table from a reason to the views that draw what changed.
    pub(crate) fn dirty_regions(&self, d: Dirty) -> Region {
        use ActiveNav as N;
        use LayerKind as L;
        use NativeSlot as S;
        let key = |k: ViewKey| Region::of(&k);
        let layer = |l: LayerKind| key(ViewKey::Layer(l));
        let slot = |s: NativeSlot| key(ViewKey::Slot(s));
        // Widgets, overlays and mods that show the playing track and its transport.
        let now_playing = slot(S::Hero)
            | slot(S::Shelf)
            | slot(S::UpNext)
            | slot(S::Waveform)
            | slot(S::FidelityPill)
            | layer(L::MiniPlayer)
            | layer(L::Karaoke)
            | layer(L::Titlebar)
            | Region::MOD_ALL;
        match d {
            Dirty::ClockSecond => {
                key(ViewKey::PlayerClock)
                    | self.page_views(&[N::Home, N::Queue, N::History])
                    | slot(S::Waveform)
                    | layer(L::MiniPlayer)
                    | layer(L::Karaoke)
                    | layer(L::Drawers)
                    | layer(L::NotifPanel)
                    | Region::MOD_ALL
            }
            Dirty::BarColumn => key(ViewKey::PlayerClock) | slot(S::Waveform) | layer(L::MiniPlayer),
            Dirty::PlayedPercent => self.page_views(&[N::Queue, N::History]),
            // Track rows and album cards mark what plays; the sidebar logo pulses only while playing.
            Dirty::Transport => {
                let logo = if self.session.slots.logo_pulse { slot(S::Sidebar) } else { Region::NONE };
                key(ViewKey::PlayerTransport) | Region::stage() | now_playing | logo | layer(L::Modal)
            }
            Dirty::Track => Region::PLAYER | Region::stage() | now_playing | layer(L::Drawers) | layer(L::Modal),
            // Before the core's ledger lands, the player's fidelity pill derives the tier from the volume.
            Dirty::Volume => {
                key(ViewKey::PlayerRight)
                    | self.page_views(&[N::Home, N::Settings])
                    | layer(L::MiniPlayer)
                    | layer(L::Titlebar)
                    | layer(L::Modal)
                    | layer(L::SettingsModal)
                    | Region::MOD_ALL
            }
            // Every track row's hover bar shows the time left in the queue.
            Dirty::Queue => Region::stage() | slot(S::UpNext) | layer(L::MiniPlayer) | layer(L::Modal) | Region::MOD_ALL,
            Dirty::Fidelity => {
                key(ViewKey::PlayerRight)
                    | self.page_views(&[N::Home, N::Settings])
                    | slot(S::FidelityPill)
                    | slot(S::Peq)
                    | layer(L::MiniPlayer)
                    | layer(L::Modal)
                    | layer(L::SettingsModal)
                    | layer(L::Menus)
                    | layer(L::VizOverlay)
                    | Region::MOD_ALL
            }
            // Widgets and modals show catalog rows, mods get them in the host snapshot, the avatar menu counts albums.
            Dirty::Library => {
                let avatar = if self.avatar_menu_open { layer(L::Menus) } else { Region::NONE };
                // Head Amp's playlist drawer names the rows of the queue.
                let drawer = if self.mini_player.head.open { layer(L::MiniPlayer) } else { Region::NONE };
                Region::stage() | slot(S::Hero) | slot(S::Shelf) | slot(S::UpNext) | layer(L::Modal) | Region::MOD_ALL | avatar | drawer
            }
            // The player's queue button lights up on the queue page; opening a page closes the menus.
            Dirty::Nav => slot(S::Sidebar) | Region::stage() | key(ViewKey::PlayerRight) | layer(L::Titlebar) | layer(L::Menus),
            Dirty::Toast => layer(L::Toast) | layer(L::NotifPanel) | layer(L::Titlebar),
            Dirty::Layer(l) => layer(l),
            Dirty::Local(ViewKey::Slot(s)) => match classify_slot(s) {
                SlotSurface::Page(nav) => self.page_views(&[nav]),
                _ => slot(s),
            },
            Dirty::Local(k) => Region::of(&k),
            Dirty::Pages => Region::stage(),
            Dirty::Meter => slot(S::VuRack) | slot(S::Spectrum) | slot(S::Waveform) | layer(L::MiniPlayer) | Region::MOD_LIVE,
            Dirty::Mod(_) => Region::MOD_ALL,
            Dirty::All => Region::ALL,
        }
    }

    /// The views that show any of `navs`: their fixed page slots, and the stage while it routes to one of them.
    fn page_views(&self, navs: &[ActiveNav]) -> Region {
        let stage = if navs.contains(&self.nav) { Region::of(&ViewKey::Slot(NativeSlot::Stage)) } else { Region::NONE };
        let shows = |s: &&NativeSlot| matches!(classify_slot(**s), SlotSurface::Page(n) if navs.contains(&n));
        NativeSlot::ALL.iter().filter(shows).fold(stage, |r, s| r | Region::of(&ViewKey::Slot(*s)))
    }
}
