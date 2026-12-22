use crate::COMMAND_CATALOG;

/// TypeScript declaration file (`orbis.d.ts`) written to `~/.config/orbis-music/orbis.d.ts`.
const ORBIS_API_DTS: &str = r#"// Auto-generated Orbis Music Host API Typings (`orbis` module)
declare module "orbis" {
  export type OrbisCommandName =
{{COMMANDS}};

  export interface PlaybackState {
    playing: boolean; elapsed: number; duration: number; volume: number; muted: boolean;
    sampleRate: number; format: string; integrityTier: "BitPerfect" | "StudioDsp64" | "SystemResampled" | "LossyDecoded";
  }
  export interface TrackInfo {
    id: string; title: string; artist: string; album: string;
    genre: string; duration: number; format: string; sampleRate: number; bitDepth: number;
    /** Of the album in `library({ album })`. */
    albumKey: string;
    /** Not known for the rows of `library()`. */
    liked?: boolean;
  }
  export interface TrackFilter { query?: string; genre?: string; likedOnly?: boolean; limit?: number; }
  /** A window of the queue: `items` is the current track (at `index` 0) then up to 50 next ones;
   *  `position` is the current track's row in the whole queue and `length` its size. */
  export interface QueueSnapshot { index: number; items: TrackInfo[]; position?: number; length?: number; repeat: string; shuffle: boolean; }
  export interface AlbumInfo { id: string; title: string; artist: string; year?: number; trackCount: number; }
  export interface AlbumFilter { query?: string; artist?: string; limit?: number; }
  /** `library({ playlist: id })` reads its tracks. */
  export interface PlaylistInfo { id: string; name: string; trackCount: number; }
  export interface LibraryQuery {
    /** Words to look for, in any field. */
    query?: string; genre?: string; liked?: boolean; desc?: boolean;
    /** The first row wanted, and how many: 100, and at most 256. */
    offset?: number; limit?: number;
  }
  export interface TrackQuery extends LibraryQuery {
    of?: "tracks";
    /** An album's `key`, an artist's name and a playlist's `id`. */
    album?: string; artist?: string; playlist?: string;
    sort?: "index" | "title" | "artist" | "album" | "genre" | "duration" | "format" | "rating" | "plays";
  }
  export interface AlbumQuery extends LibraryQuery { of: "albums"; artist?: string; sort?: "added" | "release" | "artist" | "title" | "tracks" | "format" | "rating"; }
  export interface ArtistQuery extends LibraryQuery { of: "artists"; sort?: "name" | "albums" | "tracks" | "format" | "rating"; }
  /** `leadId`: a track of it, for `cover_art`. */
  export interface AlbumRow { key: string; title: string; artist: string; tracks: number; leadId: string; }
  export interface ArtistRow { key: string; name: string; tracks: number; albums: number; leadId: string; }
  export interface Page<T> { total: number; rows: T[]; }
  export interface LedgerEntry { stage: string; detail: string; status: "ok" | "warn" | "bypass"; }
  export interface EqBand { freq: number; gain: number; q: number; enabled: boolean; }
  export interface DspSnapshot { profileId: string | null; crossfeed: boolean; headroomDb: number; preamp: number; bands: EqBand[]; }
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

  // What the app shows now. A mod renders again when something it read here during its last render changes, and only then
  // (or after `cx.notify()`): one that never calls `playback()` is not woken by the clock.
  export function playback(): PlaybackState;
  export function currentTrack(): TrackInfo | null;
  export function queue(): QueueSnapshot;
  /** The first 200 at most; `library()` reads them all. */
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
  /** Reads the whole library, a page at a time. */
  export function library(query?: TrackQuery): Promise<Page<TrackInfo>>;
  export function library(query: AlbumQuery): Promise<Page<AlbumRow>>;
  export function library(query: ArtistQuery): Promise<Page<ArtistRow>>;
  export function readTextFile(path: string): Promise<string>;
  export function writeTextFile(path: string, content: string): Promise<void>;
  export function exec(bin: string, args?: string[], opts?: ExecOptions): Promise<ExecResult>;
}
"#;

/// Renders the `.d.ts`, filling the `OrbisCommandName` union from `COMMAND_CATALOG`.
pub fn render_orbis_api_dts() -> String {
    let rows = COMMAND_CATALOG
        .chunks(4)
        .map(|row| {
            let row = row.iter().map(|x| format!("\"{}\"", x.name)).collect::<Vec<_>>();
            format!("    | {}", row.join(" | "))
        })
        .collect::<Vec<_>>();
    ORBIS_API_DTS.replace("{{COMMANDS}}", &rows.join("\n"))
}
