use serde::{Deserialize, Serialize};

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

fn default_size() -> f32 {
    13.0
}
fn default_row_h() -> f32 {
    32.0
}
fn default_bins() -> u8 {
    32
}

impl VirtualNode {
    pub fn error_card(title: impl Into<String>, detail: impl Into<String>) -> Self {
        Self::ErrorCard {
            title: title.into(),
            detail: detail.into(),
        }
    }
}
