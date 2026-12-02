use crate::error::Result;
use std::fs;
use std::path::{Path, PathBuf};

pub const ORBIS_DECK_DTS: &str = r#"// Auto-generated Orbis Deck Sandboxed QuickJS Widget Typings
export interface OrbisWidgetState {
  playing: boolean;
  elapsed: number;
  duration: number;
  volume: number;
  trackTitle: string;
  trackArtist: string;
  format: string;
  sampleRate: number;
  integrityTier: "BitPerfect" | "StudioDsp64" | "SystemResampled" | "LossyDecoded";
  peakL: number;
  peakR: number;
  activeDeck: string;
}

export type VirtualNode =
  | { type: "flex"; direction?: "row" | "column"; gap?: number; children: VirtualNode[] }
  | { type: "text"; value: string; size?: number; accent?: boolean }
  | { type: "virtual_list"; items: string[]; row_height?: number }
  | { type: "slider"; label: string; value: number; min: number; max: number; command: string }
  | { type: "rotary_knob"; label: string; value: number; unit: string; command: string }
  | { type: "vu_meter"; label?: string }
  | { type: "spectrum_bar"; bins?: number }
  | { type: "action_button"; label: string; command: string };

declare function render(state: OrbisWidgetState): VirtualNode;
"#;

/// Sample widget state with exactly the fields the UI sends (keep in sync with `OrbisWidgetState`).
pub const PREVIEW_STATE_JSON: &str = r#"{"playing":true,"elapsed":42,"duration":240,"volume":75,"trackTitle":"Preview","trackArtist":"Orbis","format":"FLAC","sampleRate":96000,"integrityTier":"BitPerfect","peakL":0.4,"peakR":0.4,"activeDeck":"studio-reference"}"#;

pub fn export_orbis_deck_dts(decks_dir: &Path) -> Result<PathBuf> {
    fs::create_dir_all(decks_dir)?;
    let out = decks_dir.join("orbis-deck.d.ts");
    fs::write(&out, ORBIS_DECK_DTS)?;
    Ok(out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::{ORBIS_DECK_DTS, PREVIEW_STATE_JSON};

    #[test]
    fn preview_state_matches_dts_fields() {
        let v: serde_json::Value = serde_json::from_str(PREVIEW_STATE_JSON).unwrap();
        let iface = ORBIS_DECK_DTS.split("interface OrbisWidgetState {").nth(1).unwrap().split('}').next().unwrap();
        let dts_fields: Vec<&str> = iface.lines().filter_map(|l| l.trim().split(':').next()).filter(|f| !f.is_empty()).collect();
        let mut json_fields: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
        let mut dts_sorted = dts_fields.clone();
        json_fields.sort_unstable();
        dts_sorted.sort_unstable();
        assert_eq!(json_fields, dts_sorted);
    }
}
