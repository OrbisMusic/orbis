use crate::layout_tree::{DeckLayout, DockSide, LayoutNode, SlotKind, SplitDir, sanitize_slug};
use crate::theme_tokens::{DeckTheme, ShaderMode};
use anyhow::Result;
use std::fs;
use std::path::{Path, PathBuf};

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
                    child: Box::new(LayoutNode::Slot {
                        id: "sidebar".into(),
                        slot: SlotKind::Sidebar,
                        visible: true,
                    }),
                },
                LayoutNode::Stack {
                    id: "main-stage".into(),
                    visible: true,
                    children: vec![
                        LayoutNode::Slot {
                            id: "hero".into(),
                            slot: SlotKind::Hero,
                            visible: true,
                        },
                        LayoutNode::Slot {
                            id: "shelf".into(),
                            slot: SlotKind::Shelf,
                            visible: true,
                        },
                        LayoutNode::Slot {
                            id: "up-next".into(),
                            slot: SlotKind::UpNext,
                            visible: true,
                        },
                    ],
                },
                LayoutNode::Slot {
                    id: "player-bar".into(),
                    slot: SlotKind::PlayerBar,
                    visible: true,
                },
            ],
        },
    }
}

pub fn builtin_decks() -> Vec<DeckBundle> {
    let mut vu_layout = studio_reference_layout();
    vu_layout.id = "analog-vu-rack".into();
    vu_layout.name = "Analog VU Rack".into();
    if let LayoutNode::Split {
        ref mut children, ..
    } = vu_layout.root
    {
        children.insert(
            1,
            LayoutNode::Slot {
                id: "vu-rack".into(),
                slot: SlotKind::VuRack,
                visible: true,
            },
        );
    }

    let compact_layout = DeckLayout {
        id: "compact-bar".into(),
        name: "Minimal Compact Bar".into(),
        builtin: true,
        root: LayoutNode::Stack {
            id: "compact-root".into(),
            visible: true,
            children: vec![
                LayoutNode::Slot {
                    id: "player-bar".into(),
                    slot: SlotKind::PlayerBar,
                    visible: true,
                },
                LayoutNode::Slot {
                    id: "vu-strip".into(),
                    slot: SlotKind::VuRack,
                    visible: true,
                },
            ],
        },
    };

    let mut retro_layout = vu_layout.clone();
    retro_layout.id = "retro-rack".into();
    retro_layout.name = "Retro Phosphor Rack".into();
    if let LayoutNode::Split {
        ref mut children, ..
    } = retro_layout.root
    {
        children.insert(
            2,
            LayoutNode::Slot {
                id: "spectrum".into(),
                slot: SlotKind::Spectrum,
                visible: true,
            },
        );
    }

    vec![
        DeckBundle {
            layout: studio_reference_layout(),
            theme: DeckTheme::default(),
            widget_js: None,
        },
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
        Ok(Self {
            root_dir: root_dir.to_path_buf(),
        })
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

    pub fn load(&self, deck_id: &str) -> DeckBundle {
        if let Some(found) = builtin_decks().into_iter().find(|d| d.layout.id == deck_id) {
            return found;
        }
        let slug = deck_id.strip_prefix("personal/").unwrap_or(deck_id);
        let dir = self.root_dir.join("personal").join(sanitize_slug(slug));
        let layout = fs::read_to_string(dir.join("layout.json"))
            .map(|s| DeckLayout::from_json_or_safe(&s))
            .unwrap_or_else(|_| studio_reference_layout());
        let theme = fs::read_to_string(dir.join("theme.json"))
            .map(|s| DeckTheme::from_json_or_default(&s))
            .unwrap_or_default();
        let widget_js = fs::read_to_string(dir.join("main.js")).ok();
        DeckBundle {
            layout,
            theme,
            widget_js,
        }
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

        let dir = self.root_dir.join("personal").join(&clean);
        fs::create_dir_all(&dir)?;
        fs::write(
            dir.join("layout.json"),
            serde_json::to_string_pretty(&layout)?,
        )?;
        fs::write(
            dir.join("theme.json"),
            serde_json::to_string_pretty(&theme)?,
        )?;
        if let Some(js) = widget_js {
            fs::write(dir.join("main.js"), js)?;
        }
        Ok(full_id)
    }
}
