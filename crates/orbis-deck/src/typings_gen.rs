use anyhow::Result;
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

pub fn export_orbis_deck_dts(decks_dir: &Path) -> Result<PathBuf> {
    fs::create_dir_all(decks_dir)?;
    let out = decks_dir.join("orbis-deck.d.ts");
    fs::write(&out, ORBIS_DECK_DTS)?;
    Ok(out)
}
