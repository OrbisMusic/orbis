use crate::NativeSlot;

/// TypeScript declaration file (`orbis-ui.d.ts`) written to `~/.config/orbis-music/orbis-ui.d.ts`.
pub const ORBIS_UI_DTS: &str = r#"// Auto-generated Orbis Music UI Builder Typings (`orbis-ui` module)
declare module "orbis-ui" {
  export type NativeSlot =
    | "titlebar" | "sidebar" | "player_bar" | "stage" | "home"
    | "hero" | "shelf" | "up_next" | "tracks" | "albums"
    | "genres" | "queue" | "history" | "favorites" | "listen_later"
    | "playlist" | "settings" | "vu_rack" | "spectrum" | "waveform"
    | "peq" | "lens_drawer" | "fidelity_pill" | "mini_player" | "empty";

  export interface OrbisTimer {
    after(ms: number, fn: () => void): number;
    every(ms: number, fn: () => void): number;
    cancel(id: number): void;
  }
  export interface ViewContext {
    notify(): void;
    spawn(task: () => Promise<void> | void): void;
    readonly timer: OrbisTimer;
  }
  export interface MouseEvent { x: number; y: number; button: number; shift: boolean; cmd: boolean; }
  export interface KeyEvent { key: string; shift: boolean; cmd: boolean; alt: boolean; ctrl: boolean; }
  export interface ScrollEvent { deltaX: number; deltaY: number; }
  export interface SizeEvent { width: number; height: number; }
  export interface LoopAnimOpts { from: number; to: number; period: number; }
  export interface TransitionOpts { prop: string; duration: number; }
  export interface AudioVizOpts { height?: number; color?: string; label?: string; bins?: number; }
  export interface CoverArtOpts { size?: number; radius?: number; }
  export interface PeqCanvasOpts { height?: number; interactive?: boolean; }

  export interface UiElement {
    id(name: string): this;
    flex(): this; flex_1(): this; flex_row(): this; flex_col(): this; flex_wrap(): this;
    items_center(): this; items_start(): this; items_end(): this;
    justify_center(): this; justify_between(): this; justify_start(): this; justify_end(): this;
    gap(px: number): this;
    w(px: number): this; h(px: number): this; size(px: number): this; w_full(): this; h_full(): this;
    min_w(px: number): this; max_w(px: number): this; min_h(px: number): this; max_h(px: number): this;
    p(px: number): this; px(px: number): this; py(px: number): this;
    pt(px: number): this; pb(px: number): this; pl(px: number): this; pr(px: number): this;
    m(px: number): this; mx(px: number): this; my(px: number): this;
    bg(color: string): this; bg_gradient(from: string, to: string, angle?: number): this;
    border(px: number): this; border_color(color: string): this;
    rounded(px: number): this; rounded_full(): this; shadow(preset?: string): this; opacity(v: number): this;
    text_size(px: number): this; text_color(color: string): this; font_weight(w: number | string): this;
    font_mono(): this; truncate(): this; overflow_hidden(): this; overflow_scroll(): this;
    cursor_pointer(): this; cursor_default(): this;
    hover(fn: (el: UiElement) => UiElement): this;
    when(cond: boolean, fn: (el: UiElement) => UiElement): this;
    child(node: UiElement | string | null | undefined): this;
    children(nodes: Array<UiElement | string | null | undefined>): this;
    on_click(fn: (ev: MouseEvent, cx: ViewContext) => void): this;
    on_mouse_down(fn: (ev: MouseEvent, cx: ViewContext) => void): this;
    on_hover(fn: (hovered: boolean, cx: ViewContext) => void): this;
    on_key_down(fn: (ev: KeyEvent, cx: ViewContext) => void): this;
    on_scroll_wheel(fn: (ev: ScrollEvent, cx: ViewContext) => void): this;
    on_window_mouse_move(fn: (ev: MouseEvent, cx: ViewContext) => void): this;
    on_window_mouse_up(fn: (ev: MouseEvent, cx: ViewContext) => void): this;
    on_size_change(fn: (ev: SizeEvent, cx: ViewContext) => void): this;
    frames(list: string[], periodMs: number): this;
    spin(periodMs: number): this;
    loop_anim(prop: string, opts: LoopAnimOpts): this;
    transition(opts: TransitionOpts): this;
  }

  export class View<P = Record<string, unknown>> {
    init?(props: P, cx: ViewContext): void | Promise<void>;
    render(cx: ViewContext): UiElement;
    close?(cx: ViewContext): void | Promise<void>;
  }
  export class InputState {
    constructor(initial?: string, placeholder?: string);
    value(): string;
    setValue(text: string): void;
  }
  export class ScrollHandle {
    constructor();
    scrollTo(offsetY: number): void;
  }
  export function div(): UiElement;
  export function h_flex(): UiElement;
  export function v_flex(): UiElement;
  export function text(content: string): UiElement;
  export function svg(path: string): UiElement;
  export function image(path: string): UiElement;
  export function input(state: InputState): UiElement;
  export function button(label?: string): UiElement;
  export function scroll_area(handle?: ScrollHandle): UiElement;
  export function virtual_list(count: number, itemH: number, renderFn: (index: number) => UiElement): UiElement;
  export function native(slot: NativeSlot): UiElement;
  export function vu_meter(opts?: AudioVizOpts): UiElement;
  export function spectrum(opts?: AudioVizOpts): UiElement;
  export function waveform(opts?: AudioVizOpts): UiElement;
  export function cover_art(trackId: string, opts?: CoverArtOpts): UiElement;
  export function peq_canvas(opts?: PeqCanvasOpts): UiElement;
}
"#;

/// Renders `orbis-ui.d.ts` dynamically keeping `NativeSlot` aligned with `NativeSlot::ALL`.
pub fn render_orbis_ui_dts() -> String {
    let mut lines = Vec::new();
    for chunk in NativeSlot::ALL.chunks(5) {
        let row = chunk
            .iter()
            .map(|s| format!("\"{}\"", s.as_str()))
            .collect::<Vec<_>>()
            .join(" | ");
        lines.push(format!("    | {row}"));
    }
    let union_block = format!("  export type NativeSlot =\n{};", lines.join("\n"));
    let start = ORBIS_UI_DTS
        .find("  export type NativeSlot =")
        .expect("NativeSlot header present");
    let end = ORBIS_UI_DTS[start..]
        .find(';')
        .map(|i| start + i + 1)
        .expect("NativeSlot terminator present");
    format!(
        "{}{}{}",
        &ORBIS_UI_DTS[..start],
        union_block,
        &ORBIS_UI_DTS[end..]
    )
}
