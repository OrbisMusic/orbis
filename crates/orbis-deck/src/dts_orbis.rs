use crate::COMMAND_CATALOG;

/// TypeScript declaration file (`orbis.d.ts`) written to `~/.config/orbis-music/orbis.d.ts`.
pub const ORBIS_API_DTS: &str = r#"// Auto-generated Orbis Music Host API Typings (`orbis` module)
declare module "orbis" {
  export type OrbisCommandName =
    | "playback.play" | "playback.pause" | "playback.toggle" | "playback.next"
    | "playback.prev" | "playback.seek" | "playback.volume" | "playback.mute"
    | "queue.play_track" | "queue.enqueue" | "queue.orbit_radio" | "dsp.apply_profile"
    | "dsp.toggle_crossfeed" | "theme.switch" | "theme.clone" | "theme.reset"
    | "layout.toggle" | "layout.show" | "layout.hide" | "layout.resize"
    | "layout.select" | "layout.clone" | "layout.reset" | "mod.enable"
    | "mod.disable" | "mod.open" | "mod.clone" | "mod.reload"
    | "overlay.close" | "window.reload" | "window.resize" | "queue.shuffle"
    | "queue.repeat" | "dsp.set_band" | "dsp.set_preamp" | "app.settings"
    | "app.palette" | "app.reset" | "widgets.edit" | "widgets.add"
    | "widgets.remove" | "widgets.skin" | "app.zoom_in" | "app.zoom_out"
    | "app.zoom_reset";

  export interface PlaybackState {
    playing: boolean; elapsed: number; duration: number; volume: number; muted: boolean;
    sampleRate: number; format: string; integrityTier: "BitPerfect" | "StudioDsp64" | "SystemResampled" | "LossyDecoded";
  }
  export interface TrackInfo {
    id: string; title: string; artist: string; album: string;
    duration: number; format: string; sampleRate: number; bitDepth: number; liked?: boolean;
  }
  export interface TrackFilter { query?: string; genre?: string; likedOnly?: boolean; limit?: number; }
  export interface QueueSnapshot { index: number; items: TrackInfo[]; repeat: string; shuffle: boolean; }
  export interface AlbumInfo { id: string; title: string; artist: string; year?: number; trackCount: number; }
  export interface AlbumFilter { query?: string; artist?: string; limit?: number; }
  export interface PlaylistInfo { id: string; name: string; trackIds: string[]; }
  export interface LedgerEntry { stage: string; detail: string; status: "ok" | "warn" | "bypass"; }
  export interface DspSnapshot { profileId: string | null; crossfeed: boolean; headroomDb: number; }
  export interface OutputTarget { id: string; name: string; active: boolean; exclusiveHog: boolean; }
  export interface ThemeSnapshot { id: string; name: string; mode: "dark" | "light" | "adaptive"; takeover: boolean; colors: Record<string, string>; }
  export interface ThemeSummary { id: string; name: string; author: string; version: string; }
  export interface ModInfo { name: string; title: string; version: string; enabled: boolean; place: string; }
  export interface SettingsSnapshot { zoom: number; appearance: "system" | "dark" | "light"; theme: string; locale: string; }
  export interface LayoutSnapshot { id: string; name: string; titlebar: "system" | "none"; }
  export interface PlacementInfo { id: string; place: string; width: number; height: number; }
  export interface WindowInfo { width: number; height: number; focused: boolean; fullscreen: boolean; }
  export type KeyBindingValue = string | { command: OrbisCommandName | string; args?: Record<string, unknown> };
  export interface ToastOptions { title: string; body?: string; level?: "info" | "success" | "warn" | "error"; durationMs?: number; }
  export interface FetchOptions { method?: string; headers?: Record<string, string>; body?: string; timeoutMs?: number; }
  export interface FetchResponse { ok: boolean; status: number; headers: Record<string, string>; body: string; json<T = unknown>(): T; }
  export interface ExecOptions { cwd?: string; env?: Record<string, string>; timeoutMs?: number; }
  export interface ExecResult { code: number; stdout: string; stderr: string; }
  export interface OrbisStorage { getItem(key: string): string | null; setItem(key: string, value: string): void; removeItem(key: string): void; clear(): void; }

  export function playback(): PlaybackState;
  export function currentTrack(): TrackInfo | null;
  export function queue(): QueueSnapshot;
  export function tracks(filter?: TrackFilter): TrackInfo[];
  export function albums(filter?: AlbumFilter): AlbumInfo[];
  export function playlists(): PlaylistInfo[];
  export function ledger(): LedgerEntry[];
  export function dsp(): DspSnapshot;
  export function targets(): OutputTarget[];
  export function theme(): ThemeSnapshot;
  export function themes(): ThemeSummary[];
  export function mods(): ModInfo[];
  export function settings(): SettingsSnapshot;
  export function layout(): LayoutSnapshot;
  export function placement(): PlacementInfo;
  export function props<T = Record<string, unknown>>(): T;
  export function window(): WindowInfo;
  export function keys(): Record<string, Record<string, KeyBindingValue>>;
  export function checking(): boolean;
  export function run<C extends OrbisCommandName>(command: C, args?: Record<string, unknown>): unknown;
  export function run(command: string, args?: Record<string, unknown>): unknown;
  export function openOverlay(modName: string, props?: Record<string, unknown>): void;
  export function closeOverlay(id?: string): void;
  export function notify(toast: ToastOptions | string): void;
  export function shared<T = unknown>(key: string): T | undefined;
  export function setShared(key: string, value: unknown): void;
  export const localStorage: OrbisStorage;
  export function fetch(url: string, opts?: FetchOptions): Promise<FetchResponse>;
  export function readTextFile(path: string): Promise<string>;
  export function writeTextFile(path: string, content: string): Promise<void>;
  export function exec(bin: string, args?: string[], opts?: ExecOptions): Promise<ExecResult>;
}
"#;

/// Renders `orbis.d.ts` dynamically keeping `OrbisCommandName` aligned with `COMMAND_CATALOG`.
pub fn render_orbis_api_dts() -> String {
    let mut lines = Vec::new();
    for chunk in COMMAND_CATALOG.chunks(4) {
        let row = chunk
            .iter()
            .map(|c| format!("\"{}\"", c.name))
            .collect::<Vec<_>>()
            .join(" | ");
        lines.push(format!("    | {row}"));
    }
    let union_block = format!("  export type OrbisCommandName =\n{};", lines.join("\n"));
    let start = ORBIS_API_DTS
        .find("  export type OrbisCommandName =")
        .expect("OrbisCommandName header present");
    let end = ORBIS_API_DTS[start..]
        .find(';')
        .map(|i| start + i + 1)
        .expect("OrbisCommandName terminator present");
    format!(
        "{}{}{}",
        &ORBIS_API_DTS[..start],
        union_block,
        &ORBIS_API_DTS[end..]
    )
}
