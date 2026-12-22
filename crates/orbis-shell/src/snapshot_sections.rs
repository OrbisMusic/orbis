//! The host snapshot in parts: a mod is handed only the parts it asks for, and renders again only when one of those
//! that its last render read has changed.

use crate::host_bridge::OrbisHostSnapshot;
use serde::Serialize;

/// Part names as `"orbis"` asks for them; a part's place here is its bit in [`SnapshotParts::read`].
const PARTS: [&str; 18] = [
    "playback",
    "currentTrack",
    "queue",
    "tracks",
    "albums",
    "playlists",
    "ledger",
    "dsp",
    "targets",
    "theme",
    "themes",
    "mods",
    "settings",
    "layout",
    "placement",
    "window",
    "keys",
    SHARED,
];
pub(crate) const SHARED: &str = "shared";

/// Copies each field of `next` that differs over `held`, setting its bit in `changed`.
macro_rules! take_part {
    ($held:expr, $next:expr, $changed:expr, $($i:literal $field:ident),+) => {
        $(if $held.$field != $next.$field {
            $held.$field = $next.$field.clone();
            $changed |= 1 << $i;
        })+
    };
}

fn json<T: Serialize>(part: &T) -> String {
    serde_json::to_string(part).unwrap_or_else(|_| "null".into())
}

/// The snapshot one mod sees, and which parts of it the mod uses.
pub(crate) struct SnapshotParts {
    pub snap: OrbisHostSnapshot,
    /// How many times each part has changed.
    revs: [u32; PARTS.len()],
    /// Parts read since the last render began.
    read: u32,
}

impl SnapshotParts {
    pub fn new(snap: OrbisHostSnapshot) -> Self {
        Self { snap, revs: [0; PARTS.len()], read: 0 }
    }

    /// Takes over what differs in `next`; `true` when that is something the last render read.
    pub fn update(&mut self, next: &OrbisHostSnapshot) -> bool {
        let mut changed = 0_u32;
        take_part!(
            self.snap, next, changed, 0 playback, 1 current_track, 2 queue, 3 tracks, 4 albums, 5 playlists, 6 ledger, 7 dsp, 8 targets, 9 theme,
            10 themes, 11 mods, 12 settings, 13 layout, 14 placement, 15 window, 16 keys, 17 shared
        );
        self.snap.revision = next.revision;
        for (i, rev) in self.revs.iter_mut().enumerate() {
            *rev += (changed >> i) & 1;
        }
        changed & self.read != 0
    }

    pub fn begin_render(&mut self) {
        self.read = 0;
    }

    /// Notes that the mod uses `name` and returns how many times it has changed; an unknown name never does.
    pub fn rev(&mut self, name: &str) -> u32 {
        let Some(i) = PARTS.iter().position(|p| *p == name) else { return 0 };
        self.read |= 1 << i;
        self.revs[i]
    }

    pub fn json(&self, name: &str) -> String {
        let s = &self.snap;
        match PARTS.iter().position(|p| *p == name) {
            Some(0) => json(&s.playback),
            Some(1) => json(&s.current_track),
            Some(2) => json(&s.queue),
            Some(3) => json(&s.tracks),
            Some(4) => json(&s.albums),
            Some(5) => json(&s.playlists),
            Some(6) => json(&s.ledger),
            Some(7) => json(&s.dsp),
            Some(8) => json(&s.targets),
            Some(9) => json(&s.theme),
            Some(10) => json(&s.themes),
            Some(11) => json(&s.mods),
            Some(12) => json(&s.settings),
            Some(13) => json(&s.layout),
            Some(14) => json(&s.placement),
            Some(15) => json(&s.window),
            Some(16) => json(&s.keys),
            Some(17) => json(&s.shared),
            _ => "null".into(),
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    #[test]
    fn only_a_change_of_what_was_read_counts() {
        let mut held = SnapshotParts::new(OrbisHostSnapshot::default());
        held.begin_render();
        assert_eq!(held.rev("theme"), 0);
        let mut next = OrbisHostSnapshot { revision: 1, playback: json!({ "elapsed": 1 }), ..Default::default() };
        assert!(!held.update(&next), "the clock moved, but the mod shows none");
        next.theme = json!({ "id": "x" });
        assert!(held.update(&next));
        assert_eq!((held.rev("theme"), held.json("theme").as_str(), held.json("nope").as_str()), (1, r#"{"id":"x"}"#, "null"));
    }

    #[test]
    fn every_part_has_its_own_name_and_place() {
        let snap = OrbisHostSnapshot { shared: [("k".to_string(), json!(1))].into(), ..Default::default() };
        let whole = serde_json::to_value(&snap).unwrap();
        let held = SnapshotParts::new(snap);
        for name in PARTS {
            assert_eq!(serde_json::from_str::<Value>(&held.json(name)).unwrap(), whole[name], "{name}");
        }
    }
}
