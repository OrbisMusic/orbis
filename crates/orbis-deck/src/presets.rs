use crate::layout_tree::{DeckLayout, DockSide, LayoutNode, SlotKind, SplitDir, sanitize_slug};
use crate::theme_tokens::{DeckTheme, ShaderMode};
use anyhow::{Result, bail};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

const MAX_DECK_FILE_BYTES: u64 = 64 * 1024;

fn read_regular_deck_file(path: &Path) -> Option<String> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.file_type().is_file() || meta.len() > MAX_DECK_FILE_BYTES {
        return None;
    }
    let mut out = String::new();
    File::open(path).ok()?.take(MAX_DECK_FILE_BYTES + 1).read_to_string(&mut out).ok()?;
    (out.len() as u64 <= MAX_DECK_FILE_BYTES).then_some(out)
}

fn write_regular_deck_file(path: &Path, content: &str) -> Result<()> {
    if content.len() as u64 > MAX_DECK_FILE_BYTES {
        bail!("deck file exceeds {MAX_DECK_FILE_BYTES} bytes limit");
    }
    if let Ok(meta) = fs::symlink_metadata(path) && !meta.file_type().is_file() {
        bail!("refusing to overwrite non-regular file {}", path.display());
    }
    // Temp + rename so the hot-reload watcher never reads a half-written file; `.tmp` is ignored by the watcher.
    let tmp = path.with_extension("tmp");
    let _ = fs::remove_file(&tmp);
    // create_new refuses to follow a pre-planted symlink at the temp path.
    fs::OpenOptions::new().write(true).create_new(true).open(&tmp)?.write_all(content.as_bytes())?;
    fs::rename(&tmp, path).inspect_err(|_| { let _ = fs::remove_file(&tmp); })?;
    Ok(())
}

#[derive(Debug, Clone)]
pub struct DeckBundle {
    pub layout: DeckLayout,
    pub theme: DeckTheme,
    pub widget_js: Option<String>,
}

pub fn studio_reference_layout() -> DeckLayout {
    DeckLayout {
        id: "studio-reference".into(),
        name: "Studio Reference".into(),
        builtin: true,
        root: LayoutNode::Split {
            id: "root".into(),
            direction: SplitDir::Vertical,
            ratio: 0.88,
            visible: true,
            children: vec![
                LayoutNode::Dock {
                    id: "sidebar-dock".into(),
                    side: DockSide::Left,
                    size_px: 248.0,
                    visible: true,
                    child: Box::new(LayoutNode::Slot { id: "sidebar".into(), slot: SlotKind::Sidebar, visible: true }),
                },
                LayoutNode::Stack {
                    id: "main-stage".into(),
                    visible: true,
                    children: vec![
                        LayoutNode::Slot { id: "hero".into(), slot: SlotKind::Hero, visible: true },
                        LayoutNode::Slot { id: "shelf".into(), slot: SlotKind::Shelf, visible: true },
                        LayoutNode::Slot { id: "up-next".into(), slot: SlotKind::UpNext, visible: true },
                    ],
                },
                LayoutNode::Slot { id: "player-bar".into(), slot: SlotKind::PlayerBar, visible: true },
            ],
        },
    }
}

pub fn builtin_decks() -> Vec<DeckBundle> {
    let mut vu_layout = studio_reference_layout();
    vu_layout.id = "analog-vu-rack".into();
    vu_layout.name = "Analog VU Rack".into();
    if let LayoutNode::Split { ref mut children, .. } = vu_layout.root {
        children.insert(1, LayoutNode::Slot { id: "vu-rack".into(), slot: SlotKind::VuRack, visible: true });
    }

    let compact_layout = DeckLayout {
        id: "compact-bar".into(),
        name: "Minimal Compact Bar".into(),
        builtin: true,
        root: LayoutNode::Stack {
            id: "compact-root".into(),
            visible: true,
            children: vec![
                LayoutNode::Slot { id: "player-bar".into(), slot: SlotKind::PlayerBar, visible: true },
                LayoutNode::Slot { id: "vu-strip".into(), slot: SlotKind::VuRack, visible: true },
            ],
        },
    };

    let mut retro_layout = vu_layout.clone();
    retro_layout.id = "retro-rack".into();
    retro_layout.name = "Retro Phosphor Rack".into();
    if let LayoutNode::Split { ref mut children, .. } = retro_layout.root {
        children.insert(2, LayoutNode::Slot { id: "spectrum".into(), slot: SlotKind::Spectrum, visible: true });
    }

    vec![
        DeckBundle { layout: studio_reference_layout(), theme: DeckTheme::default(), widget_js: None },
        DeckBundle {
            layout: vu_layout,
            theme: DeckTheme {
                id: "analog-vu-rack".into(),
                name: "McIntosh Warm Amber".into(),
                accent_hex: 0xF59E0B,
                canvas_hex: 0x100E0C,
                surface_hex: 0x1B1713,
                shader_mode: ShaderMode::AnalogVu,
                ..DeckTheme::default()
            },
            widget_js: None,
        },
        DeckBundle {
            layout: compact_layout,
            theme: DeckTheme {
                id: "compact-bar".into(),
                name: "Minimal Graphite Studio".into(),
                accent_hex: 0x94A3B8,
                shader_mode: ShaderMode::None,
                ..DeckTheme::default()
            },
            widget_js: None,
        },
        DeckBundle {
            layout: retro_layout,
            theme: DeckTheme {
                id: "retro-rack".into(),
                name: "Midnight Phosphor Cyan".into(),
                accent_hex: 0x22D3EE,
                canvas_hex: 0x091016,
                surface_hex: 0x0F1A24,
                shader_mode: ShaderMode::PhosphorSpectrum,
                ..DeckTheme::default()
            },
            widget_js: None,
        },
    ]
}

/// Manages shipped immutable decks and user/AI personal decks on disk.
pub struct DeckStore {
    root_dir: PathBuf,
}

impl DeckStore {
    pub fn open(root_dir: &Path) -> Result<Self> {
        fs::create_dir_all(root_dir.join("personal"))?;
        Ok(Self { root_dir: root_dir.to_path_buf() })
    }

    pub fn root_dir(&self) -> &Path {
        &self.root_dir
    }

    pub fn list_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = builtin_decks().into_iter().map(|d| d.layout.id).collect();
        if let Ok(entries) = fs::read_dir(self.root_dir.join("personal")) {
            for e in entries.flatten() {
                if e.file_type().is_ok_and(|t| t.is_dir()) {
                    ids.push(format!("personal/{}", e.file_name().to_string_lossy()));
                }
            }
        }
        ids
    }

    pub fn deck_dir(&self, deck_id: &str) -> Option<PathBuf> {
        if builtin_decks().iter().any(|d| d.layout.id == deck_id) {
            return None;
        }
        let slug = deck_id.strip_prefix("personal/").unwrap_or(deck_id);
        Some(self.root_dir.join("personal").join(sanitize_slug(slug)))
    }

    pub fn load(&self, deck_id: &str) -> DeckBundle {
        if let Some(found) = builtin_decks().into_iter().find(|d| d.layout.id == deck_id) {
            return found;
        }
        let slug = deck_id.strip_prefix("personal/").unwrap_or(deck_id);
        let dir = self.root_dir.join("personal").join(sanitize_slug(slug));
        let layout = read_regular_deck_file(&dir.join("layout.json"))
            .map(|s| DeckLayout::from_json_or_safe(&s))
            .unwrap_or_else(studio_reference_layout);
        let theme = read_regular_deck_file(&dir.join("theme.json"))
            .map(|s| DeckTheme::from_json_or_default(&s))
            .unwrap_or_default();
        let widget_js = read_regular_deck_file(&dir.join("main.js"));
        DeckBundle { layout, theme, widget_js }
    }

    /// Saves a personal deck — never mutates shipped built-in presets (auto-clones into `personal/<slug>`).
    pub fn save_personal(
        &self,
        slug: &str,
        mut layout: DeckLayout,
        mut theme: DeckTheme,
        widget_js: Option<&str>,
    ) -> Result<String> {
        let clean = sanitize_slug(slug);
        let full_id = format!("personal/{clean}");
        layout.id = full_id.clone();
        layout.builtin = false;
        layout.root.normalize();
        theme.id = full_id.clone();
        theme.builtin = false;
        theme.normalize();

        let dir = self.root_dir.join("personal").join(&clean);
        fs::create_dir_all(&dir)?;
        write_regular_deck_file(&dir.join("layout.json"), &serde_json::to_string_pretty(&layout)?)?;
        write_regular_deck_file(&dir.join("theme.json"), &serde_json::to_string_pretty(&theme)?)?;
        let js_path = dir.join("main.js");
        if let Some(js) = widget_js {
            write_regular_deck_file(&js_path, js)?;
        } else if fs::symlink_metadata(&js_path).is_ok_and(|m| m.file_type().is_file()) {
            let _ = fs::remove_file(&js_path);
        }
        Ok(full_id)
    }

    /// Saves under a fresh `personal/<slug>[-N]` (never overwrites an existing personal deck); returns the final id.
    pub fn save_new_personal(
        &self,
        slug: &str,
        layout: DeckLayout,
        theme: DeckTheme,
        widget_js: Option<&str>,
    ) -> Result<String> {
        let base = sanitize_slug(slug);
        let personal = self.root_dir.join("personal");
        for n in 1..1000 {
            let candidate = if n == 1 { base.clone() } else { format!("{base}-{n}") };
            // create_dir (not _all) atomically claims the slug, so concurrent saves can't collide.
            match fs::create_dir(personal.join(&candidate)) {
                Ok(()) => return self.save_personal(&candidate, layout, theme, widget_js),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e.into()),
            }
        }
        bail!("no free deck slug for {base}")
    }
}
