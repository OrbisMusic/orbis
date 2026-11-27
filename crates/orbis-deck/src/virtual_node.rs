use serde::{Deserialize, Serialize};

pub const MAX_VIRTUAL_NODES: usize = 128;
pub const MAX_VIRTUAL_DEPTH: usize = 16;
pub const MAX_VIRTUAL_TEXT_BYTES: usize = 1_024;
pub const MAX_LIST_ITEMS: usize = 24;

/// Strict allowlist of safe playback/DSP commands that sandboxed QuickJS widgets may trigger.
pub fn is_safe_widget_command(raw: &str) -> bool {
    let trimmed = raw.trim();
    let Some(rest) = trimmed.strip_prefix('/') else {
        return false;
    };
    let head = rest.split_whitespace().next().unwrap_or("").to_ascii_lowercase();
    matches!(
        head.as_str(),
        "play" | "pause" | "toggle" | "next" | "prev" | "vol" | "volume" | "seek" | "peq" | "lens"
    )
}

/// Declarative virtual UI node emitted by sandboxed QuickJS widgets and materialized natively into GPUI.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum VirtualNode {
    Flex {
        #[serde(default)]
        direction: String,
        #[serde(default)]
        gap: f32,
        #[serde(default)]
        children: Vec<VirtualNode>,
    },
    Text {
        value: String,
        #[serde(default = "default_size")]
        size: f32,
        #[serde(default)]
        accent: bool,
    },
    VirtualList {
        items: Vec<String>,
        #[serde(default = "default_row_h")]
        row_height: f32,
    },
    Slider {
        label: String,
        value: f32,
        min: f32,
        max: f32,
        command: String,
    },
    RotaryKnob {
        label: String,
        value: f32,
        unit: String,
        command: String,
    },
    VuMeter {
        #[serde(default)]
        label: String,
    },
    SpectrumBar {
        #[serde(default = "default_bins")]
        bins: u8,
    },
    ActionButton {
        label: String,
        command: String,
    },
    ErrorCard {
        title: String,
        detail: String,
    },
}

fn default_size() -> f32 { 13.0 }
fn default_row_h() -> f32 { 32.0 }
fn default_bins() -> u8 { 32 }

fn cap_text(s: String) -> String {
    if s.len() <= MAX_VIRTUAL_TEXT_BYTES {
        return s;
    }
    let mut end = MAX_VIRTUAL_TEXT_BYTES;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    s[..end].to_string()
}

fn finite_or(v: f32, fallback: f32) -> f32 {
    if v.is_finite() { v } else { fallback }
}

impl VirtualNode {
    pub fn error_card(title: impl Into<String>, detail: impl Into<String>) -> Self {
        Self::ErrorCard { title: title.into(), detail: detail.into() }
    }

    /// Validates depth, total node budget, text length, finite floats, and safe widget command allowlist.
    pub fn sanitize(self) -> Result<Self, String> {
        let mut count = 0_usize;
        self.sanitize_inner(0, &mut count)
    }

    fn sanitize_inner(self, depth: usize, count: &mut usize) -> Result<Self, String> {
        if depth > MAX_VIRTUAL_DEPTH {
            return Err(format!("widget tree exceeds max depth {MAX_VIRTUAL_DEPTH}"));
        }
        *count += 1;
        if *count > MAX_VIRTUAL_NODES {
            return Err(format!("widget tree exceeds max node count {MAX_VIRTUAL_NODES}"));
        }
        Ok(match self {
            Self::Flex { direction, gap, children } => {
                let mut clean_children = Vec::with_capacity(children.len().min(MAX_VIRTUAL_NODES));
                for c in children {
                    clean_children.push(c.sanitize_inner(depth + 1, count)?);
                }
                Self::Flex {
                    direction: cap_text(direction),
                    gap: finite_or(gap, 8.0).clamp(0.0, 48.0),
                    children: clean_children,
                }
            }
            Self::Text { value, size, accent } => Self::Text {
                value: cap_text(value),
                size: finite_or(size, 13.0).clamp(9.0, 36.0),
                accent,
            },
            Self::VirtualList { items, row_height } => Self::VirtualList {
                items: items.into_iter().take(MAX_LIST_ITEMS).map(cap_text).collect(),
                row_height: finite_or(row_height, 32.0).clamp(20.0, 64.0),
            },
            Self::Slider { label, value, min, max, command } => {
                let safe_cmd = if is_safe_widget_command(&command) { cap_text(command) } else { String::new() };
                Self::Slider {
                    label: cap_text(label),
                    value: finite_or(value, 0.0),
                    min: finite_or(min, 0.0),
                    max: finite_or(max, 1.0),
                    command: safe_cmd,
                }
            }
            Self::RotaryKnob { label, value, unit, command } => {
                let safe_cmd = if is_safe_widget_command(&command) { cap_text(command) } else { String::new() };
                Self::RotaryKnob {
                    label: cap_text(label),
                    value: finite_or(value, 0.0),
                    unit: cap_text(unit),
                    command: safe_cmd,
                }
            }
            Self::VuMeter { label } => Self::VuMeter { label: cap_text(label) },
            Self::SpectrumBar { bins } => Self::SpectrumBar { bins: bins.clamp(4, 64) },
            Self::ActionButton { label, command } => {
                let safe_cmd = if is_safe_widget_command(&command) { cap_text(command) } else { String::new() };
                Self::ActionButton { label: cap_text(label), command: safe_cmd }
            }
            Self::ErrorCard { title, detail } => Self::ErrorCard {
                title: cap_text(title),
                detail: cap_text(detail),
            },
        })
    }
}
