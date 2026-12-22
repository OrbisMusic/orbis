use crate::NativeSlot;

/// TypeScript declaration file (`orbis-ui.d.ts`) written to `~/.config/orbis-music/orbis-ui.d.ts`.
const ORBIS_UI_DTS: &str = r#"// Auto-generated Orbis Music UI Builder Typings (`orbis-ui` module)
declare module "orbis-ui" {
  export type NativeSlot =
{{SLOTS}};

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
  /** `x`, `y`: the pointer in the window, in the points a mod lays out in. `clicks`: 2 for a double click. */
  export interface MouseEvent { x: number; y: number; clicks: number; shift: boolean; cmd: boolean; alt: boolean; ctrl: boolean; }
  /** `localX`, `localY`: the pointer in the element, which is `width` x `height`. */
  export interface PointerEvent extends MouseEvent { localX: number; localY: number; width: number; height: number; }
  /** `dx`, `dy`: how far the pointer is from where the drag started. */
  export interface DragEvent extends PointerEvent { phase: "start" | "move" | "end"; dx: number; dy: number; }
  export interface KeyEvent { key: string; shift: boolean; cmd: boolean; alt: boolean; ctrl: boolean; }
  export interface ScrollEvent { deltaX: number; deltaY: number; }
  export interface SizeEvent { width: number; height: number; }
  /** Points, or a part of the parent. */
  export type Length = number | `${number}%`;
  /** A theme colour ("accent", "ink", "surface", "muted", ...) or a hex colour (#rgb, #rrggbb or #rrggbbaa). */
  export type Color = string;
  export type Ease = "linear" | "in" | "out" | "in_out" | "back";
  export type Cursor = "default" | "pointer" | "text" | "crosshair" | "grab" | "grabbing" | "ew-resize" | "ns-resize" | "not-allowed" | "none";
  export interface ShadowLayer { x?: number; y?: number; blur?: number; spread?: number; color?: Color; }
  /** `ping_pong` (the default) goes there and back within `period` ms; `repeat` starts again at `from`. */
  export interface LoopAnimOpts { from: number; to: number; period: number; ease?: Ease; wave?: "ping_pong" | "repeat"; }
  /** What an element follows: a channel's level (`speaker_*` jumps with the bass, like a cone), or the loudest of band
   *  `band` when the spectrum is cut into `of` bands (`band` 0 of 8 = the bass), or how far the track has played. */
  export interface LevelOpts {
    source: "left" | "right" | "speaker_left" | "speaker_right" | "band" | "position";
    /** The value in silence and at full level; for `position`, at the start and the end of the track. */
    from: number; to: number;
    band?: number; of?: number;
    /** Moves in this many steps, like the lamps of an LED meter; smooth when left out. */
    steps?: number;
  }
  export type MoveProp = "opacity" | "w" | "h" | "left" | "top" | "rotate" | "scale";
  /** `from`: where an element that has just appeared starts (numbers only). */
  export interface TransitionOpts {
    prop: MoveProp | "bg" | "text_color" | "border_color" | Array<MoveProp | "bg" | "text_color" | "border_color">;
    duration?: number; delay?: number; ease?: Ease; from?: number;
  }

  /** A number that moves by itself: made with `live`, understood by every number of a canvas. */
  export interface Moving { readonly kind: string; }
  export type Num = number | Moving;
  export const live: {
    loop(opts: LoopAnimOpts): Moving;
    level(opts: LevelOpts): Moving;
    /** 0 to 360 degrees in `periodMs`, again and again. */
    turn(periodMs: number): Moving;
  };
  export type Ink = Color | { from: Color; to: Color; angle?: number };
  /** An `Ink` alone fills a shape and draws a line. `width` is that of the outline, `round` rounds its ends and corners. */
  export type Paint = Ink | { fill?: Ink; stroke?: Ink; width?: Num; dash?: number | number[]; round?: boolean };
  /** Angles are degrees, clockwise; 0 is 12 o'clock. Every call returns the pen. */
  export interface Pen {
    rect(x: Num, y: Num, w: Num, h: Num, paint?: Paint & { r?: Num }): this;
    circle(x: Num, y: Num, r: Num, paint?: Paint): this;
    line(x1: Num, y1: Num, x2: Num, y2: Num, paint?: Paint): this;
    /** Part of a circle: a line, or a slice when it has a `fill`. */
    arc(x: Num, y: Num, r: Num, from: Num, to: Num, paint?: Paint): this;
    /** An SVG path, such as "M0 0 L10 10 Z". */
    path(d: string, paint?: Paint): this;
    /** One line of text, centred on `y`. */
    text(value: string, x: Num, y: Num, opts?: { size?: Num; color?: Ink; align?: "left" | "center" | "right"; weight?: number; font?: string }): this;
    /** The live spectrum: up to 128 bars, a line through their tops, or a ring of bars around a circle of radius `inner`. */
    spectrum(x: Num, y: Num, w: Num, h: Num, opts?: {
      bars?: number; gap?: Num; r?: Num; look?: "bars" | "mirror" | "line" | "ring"; inner?: Num;
      fill?: Ink; stroke?: Ink; width?: Num; round?: boolean;
    }): this;
    /** What `draw` draws, moved to `x`, `y`, then turned and scaled about that point. */
    group(at: { x?: Num; y?: Num; rotate?: Num; scale?: Num; opacity?: Num }, draw: (g: Pen) => void): this;
  }
  export interface AudioVizOpts { height?: number; color?: string; label?: string; bins?: number; }
  export interface CoverArtOpts { size?: number; radius?: number; }
  export interface PeqCanvasOpts { height?: number; interactive?: boolean; }

  export interface UiElement {
    /** Names the element: its scroll position and transitions follow the name when it moves in the tree. */
    id(name: string): this;

    // Layout
    flex(): this; flex_1(): this; flex_none(): this; flex_row(): this; flex_col(): this; flex_row_reverse(): this; flex_col_reverse(): this;
    flex_wrap(): this; flex_grow(v?: number): this; flex_shrink(v: number): this; flex_basis(v: Length): this;
    items_center(): this; items_start(): this; items_end(): this; items_stretch(): this; items_baseline(): this;
    self_center(): this; self_start(): this; self_end(): this; self_stretch(): this;
    justify_center(): this; justify_between(): this; justify_start(): this; justify_end(): this; justify_around(): this; justify_evenly(): this;
    /** Equal columns or rows; children take the next free cell, or several with `col_span` and `row_span`. */
    grid_cols(n: number): this; grid_rows(n: number): this; col_span(n: number): this; row_span(n: number): this;
    gap(px: number): this; gap_x(px: number): this; gap_y(px: number): this;
    w(v: Length): this; h(v: Length): this; size(v: Length): this; w_full(): this; h_full(): this; size_full(): this;
    min_w(v: Length): this; max_w(v: Length): this; min_h(v: Length): this; max_h(v: Length): this;
    /** Width divided by height. */
    aspect(ratio: number): this;
    p(px: number): this; px(px: number): this; py(px: number): this; pt(px: number): this; pb(px: number): this; pl(px: number): this; pr(px: number): this;
    m(px: number): this; mx(px: number): this; my(px: number): this; mt(px: number): this; mb(px: number): this; ml(px: number): this; mr(px: number): this;
    /** Places the element inside its parent by `left`, `top`, `right` and `bottom`; later children are drawn on top. */
    position_absolute(): this; left(v: Length): this; top(v: Length): this; right(v: Length): this; bottom(v: Length): this;
    overflow_hidden(): this; overflow_scroll(): this;

    // Looks
    bg(color: Color): this; bg_gradient(from: Color, to: Color, angle?: number): this;
    border(px: number): this; border_t(px: number): this; border_b(px: number): this; border_l(px: number): this; border_r(px: number): this;
    border_color(color: Color): this; border_dashed(): this;
    rounded(px: number): this; rounded_tl(px: number): this; rounded_tr(px: number): this; rounded_bl(px: number): this; rounded_br(px: number): this;
    rounded_full(): this;
    shadow(preset?: "sm" | "md" | "lg" | "xl" | "none"): this;
    /** Up to 6 shadows of your own. */
    shadow(...layers: ShadowLayer[]): this;
    opacity(v: number): this;
    /** Degrees, clockwise, and size; of `svg`, `image`, `drawing` and `cover_art` only. To turn anything else, draw it in a `canvas` group. */
    rotate(degrees: number): this; scale(v: number): this;
    cursor(name: Cursor): this; cursor_pointer(): this; cursor_default(): this;

    // Text
    text_size(px: number): this; text_color(color: Color): this; font_weight(w: number | string): this; font_family(name: string): this; font_mono(): this;
    italic(): this; underline(): this; line_through(): this; text_left(): this; text_center(): this; text_right(): this;
    /** In multiples of the text size. */
    line_height(v: number): this;
    truncate(): this; nowrap(): this; line_clamp(lines: number): this;

    /** Looks while the pointer is over the element, and while it is pressed; neither runs JavaScript. */
    hover(fn: (el: UiElement) => UiElement): this; active(fn: (el: UiElement) => UiElement): this;
    when(cond: boolean, fn: (el: UiElement) => UiElement): this;
    child(node: UiElement | string | number | null | undefined | boolean): this;
    children(nodes: Array<UiElement | string | number | null | undefined | boolean>): this;

    // Events
    on_click(fn: (ev: PointerEvent, cx: ViewContext) => void): this;
    on_right_click(fn: (ev: PointerEvent, cx: ViewContext) => void): this;
    on_mouse_down(fn: (ev: PointerEvent, cx: ViewContext) => void): this;
    on_mouse_up(fn: (ev: PointerEvent, cx: ViewContext) => void): this;
    on_mouse_move(fn: (ev: PointerEvent, cx: ViewContext) => void): this;
    /** A press on the element, then the pointer wherever it goes until it is let go: sliders, knobs, things to move about. */
    on_drag(fn: (ev: DragEvent, cx: ViewContext) => void): this;
    on_hover(fn: (hovered: boolean, cx: ViewContext) => void): this;
    on_key_down(fn: (ev: KeyEvent, cx: ViewContext) => void): this;
    on_scroll_wheel(fn: (ev: ScrollEvent, cx: ViewContext) => void): this;
    /** The element's own size, once it is known and whenever it changes. */
    on_resize(fn: (ev: SizeEvent, cx: ViewContext) => void): this;
    on_window_mouse_move(fn: (ev: MouseEvent, cx: ViewContext) => void): this;
    on_window_mouse_up(fn: (ev: MouseEvent, cx: ViewContext) => void): this;
    on_size_change(fn: (ev: SizeEvent, cx: ViewContext) => void): this;
    /** The pointer does not reach what lies under the element. */
    block_pointer(): this;
    /** Words shown when the pointer rests on the element. */
    tooltip(words: string): this;
    /** Pressing this element moves the window, except on children that take clicks themselves. */
    window_drag(): this;

    // Movement, all without running JavaScript
    /** When a render changes `prop`, the element moves there instead of jumping. */
    transition(opts: TransitionOpts): this;
    /** Give it once per property. */
    loop_anim(prop: MoveProp, opts: LoopAnimOpts): this;
    /** Moves `prop` with the music. Give it once per property. */
    level(prop: MoveProp, opts: LevelOpts): this;
    /** Turns an `svg`, `image`, `drawing` or `cover_art`. */
    spin(periodMs: number): this;
    /** The texts a `text` shows one after the other. */
    frames(list: string[], periodMs: number): this;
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
    /** Scrolls to `offset` points from the start. */
    scrollTo(offset: number): void;
  }
  export function div(): UiElement;
  export function h_flex(): UiElement;
  export function v_flex(): UiElement;
  export function grid(cols: number): UiElement;
  export function text(content: string): UiElement;
  /** One of the app's own icons ("icons/play-fill.svg"), tinted by `text_color`. */
  export function svg(path: string): UiElement;
  /** A picture in the mod's folder ("case.svg", "art/knob.png"; at most 1024 px a side, SVG at any size) or an absolute path.
   *  `fit`: fill the box and cut what is over (the default), show all of it, or stretch it. */
  export function image(path: string, fit?: "cover" | "contain" | "fill"): UiElement;
  /** Draws SVG elements in full colour in a `w` x `h` box: any shape, gradient or rotation.
   *  drawing(40, 40, `<circle cx="20" cy="20" r="18" fill="silver"/>`) */
  export function drawing(w: number, h: number, svgElements: string): UiElement;
  /** Shapes, text and spectra that the app draws itself, at its full frame rate, with numbers that may move by themselves:
   *  canvas(200, 200, (g) => g
   *    .circle(100, 100, live.level({ source: "band", band: 0, of: 8, from: 60, to: 90 }), "accent")
   *    .group({ x: 100, y: 100, rotate: live.turn(1800) }, (g) => g.line(0, 0, 0, -50, { stroke: "ink", width: 3, round: true }))) */
  export function canvas(w: number, h: number, draw: (g: Pen) => void): UiElement;
  export function input(state: InputState): UiElement;
  export function button(label?: string): UiElement;
  /** Scrolls down (`y`, the default), sideways or both ways. */
  export function scroll_area(handle?: ScrollHandle | null, opts?: { axis?: "x" | "y" | "both" }): UiElement;
  /** A list of any length with rows `itemH` high: `renderFn` runs only for the rows on and near the screen, whenever others are needed.
   *  Give the list a height (`h`, or `flex_1` in a column with one). Lists that come and go need a handle. */
  export function virtual_list(count: number, itemH: number, renderFn: (index: number) => UiElement, handle?: ScrollHandle): UiElement;
  export function native(slot: NativeSlot): UiElement;
  export function vu_meter(opts?: AudioVizOpts): UiElement;
  export function spectrum(opts?: AudioVizOpts): UiElement;
  export function waveform(opts?: AudioVizOpts): UiElement;
  export function cover_art(trackId: string, opts?: CoverArtOpts): UiElement;
  export function peq_canvas(opts?: PeqCanvasOpts): UiElement;
}
"#;

/// Renders the `.d.ts`, filling the `NativeSlot` union from `NativeSlot::ALL`.
pub fn render_orbis_ui_dts() -> String {
    let rows = NativeSlot::ALL
        .chunks(5)
        .map(|row| {
            let row = row.iter().map(|x| format!("\"{}\"", x.as_str())).collect::<Vec<_>>();
            format!("    | {}", row.join(" | "))
        })
        .collect::<Vec<_>>();
    ORBIS_UI_DTS.replace("{{SLOTS}}", &rows.join("\n"))
}
