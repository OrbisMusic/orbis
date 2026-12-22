const hostNative = () => globalThis.__orbis_native;
if (!globalThis.__orbis_handlers) globalThis.__orbis_handlers = new Map();
if (!globalThis.__orbis_timers) globalThis.__orbis_timers = new Map();
if (!globalThis.__orbis_inputs) globalThis.__orbis_inputs = new Map();
if (!globalThis.__orbis_next_handler) globalThis.__orbis_next_handler = 1;

const cx = {
  notify() { hostNative().notifyDirty(); },
  spawn(task) {
    if (typeof task !== "function") return;
    let p;
    try { p = Promise.resolve(task(cx)); } catch (err) { p = Promise.reject(err); }
    p.catch((err) => hostNative().reportError(String(err?.stack || err)));
  },
  timer: {
    after(ms, fn) {
      if (typeof fn !== "function") throw new TypeError("timer callback must be a function");
      const id = hostNative().timerSchedule(Math.max(0, Number(ms) || 0), false);
      globalThis.__orbis_timers.set(id, fn);
      return id;
    },
    every(ms, fn) {
      if (typeof fn !== "function") throw new TypeError("timer callback must be a function");
      const id = hostNative().timerSchedule(Math.max(1, Number(ms) || 1), true);
      globalThis.__orbis_timers.set(id, fn);
      return id;
    },
    cancel(id) {
      const nid = Number(id) || 0;
      globalThis.__orbis_timers.delete(nid);
      hostNative().timerCancel(nid);
    },
  },
};

globalThis.__orbis_cx = cx;
let rendering = false;
let listSeq = 0;
/** Which rows each virtual list was last asked for, by its handle or its place in the render. */
const listRows = new Map();
globalThis.__orbis_begin_render = () => {
  globalThis.__orbis_handlers = new Map();
  globalThis.__orbis_next_handler = 1;
  listSeq = 0;
  rendering = true;
};
globalThis.__orbis_invoke_handler = (id, payloadJson) => {
  const fn = globalThis.__orbis_handlers.get(id);
  if (!fn) return false;
  fn(payloadJson ? JSON.parse(payloadJson) : {}, cx);
  return true;
};
globalThis.__orbis_invoke_timer = (id, oneshot) => {
  const fn = globalThis.__orbis_timers.get(id);
  if (oneshot) globalThis.__orbis_timers.delete(id);
  if (fn) fn(cx);
};
globalThis.__orbis_set_input = (id, val) => { const s = globalThis.__orbis_inputs.get(id); if (s) s.setValue(val); };
globalThis.__orbis_serialize_node = (el) => {
  rendering = false;
  const node = el && el._node ? el._node : el;
  if (!node || !node.kind || typeof node.kind.kind !== "string") {
    throw new Error("View.render(cx) must return a UiElement");
  }
  return JSON.stringify(node);
};

export class View {}

let nextInputId = 1;
export class InputState {
  constructor(initial = "", placeholder = "") {
    this._id = `input_${nextInputId++}`;
    this._value = initial == null ? "" : String(initial);
    this._placeholder = placeholder == null ? null : String(placeholder);
    if (globalThis.__orbis_inputs.size > 512) globalThis.__orbis_inputs.clear();
    globalThis.__orbis_inputs.set(this._id, this);
  }
  value() { return this._value; }
  setValue(v) { this._value = v == null ? "" : String(v); }
}

let nextScrollId = 1;
export class ScrollHandle {
  constructor() { this._id = `scroll_${nextScrollId++}`; this._goal = null; }
  /** Scrolls to `offset` points from the start; inside `render` only a new offset does anything. */
  scrollTo(offset) {
    const to = Math.max(0, num(offset));
    if (rendering && this._goal?.to === to) return;
    this._goal = { n: (this._goal?.n ?? 0) + 1, to };
    if (!rendering) cx.notify();
  }
}

const num = (v, or = 0) => { const n = Number(v); return Number.isFinite(n) ? n : or; };
const whole = (v, or = 0) => Math.max(0, Math.floor(num(v, or)));
const byte = (v) => Math.min(255, whole(v));
const PROPS = { w: "width", h: "height", rotate: "rotation" };
const normProp = (p) => PROPS[p] ?? String(p || "opacity");
const regHandler = (fn) => {
  if (typeof fn !== "function") return null;
  const id = globalThis.__orbis_next_handler++;
  globalThis.__orbis_handlers.set(id, fn);
  return id;
};

/** Movements of a number: `live.*` inside a canvas, `spin`, `loop_anim` and `level` on an element. */
const spinSpec = (periodMs) => ({ kind: "spin", period_ms: whole(periodMs) });
const loopSpec = (o = {}) => ({
  kind: "loop", from: num(o.from), to: num(o.to, 1), period_ms: whole(o.period, 1000), ease: o.ease, wave: o.wave,
});
const levelSpec = (o = {}) => ({
  kind: "level", source: String(o.source ?? "left"), from: num(o.from), to: num(o.to, 1), band: byte(o.band), of: byte(o.of), steps: byte(o.steps),
});
export const live = { loop: loopSpec, level: levelSpec, turn: spinSpec };

const gradient = (from, to, angle) => ({ from: String(from), to: String(to), angle: angle == null ? undefined : num(angle) });
const shadowLayer = (s) => ({ x: num(s?.x), y: num(s?.y), blur: num(s?.blur), spread: num(s?.spread), color: s?.color == null ? undefined : String(s.color) });
const styleOf = (fn) => {
  const sub = new UiElement({ kind: "div" });
  const ret = fn(sub);
  return (ret && ret._node ? ret : sub)._style();
};

/** A node holds only what was set on it: every key costs time to write and to read. */
class UiElement {
  constructor(kind) { this._node = { kind }; }
  _style() { return this._node.style ??= {}; }
  _events() { return this._node.events ??= {}; }
  _anim(spec) { (this._node.anims ??= []).push(spec); return this; }
  id(name) { this._node.id = name == null ? undefined : String(name); return this; }
  size(v) { return this.w(v).h(v); }
  bg_gradient(from, to, angle) { this._style().gradient = gradient(from, to, angle); return this; }
  shadow(...layers) {
    const [first = "md"] = layers;
    if (typeof first === "string") this._style().shadow = first;
    else this._style().shadows = layers.flat().map(shadowLayer);
    return this;
  }
  hover(fn) { if (typeof fn === "function") this._style().hover = styleOf(fn); return this; }
  active(fn) { if (typeof fn === "function") this._style().active = styleOf(fn); return this; }
  when(cond, fn) {
    if (!cond || typeof fn !== "function") return this;
    const out = fn(this);
    return out && out._node ? out : this;
  }
  child(node) {
    if (node == null || node === false || node === true) return this;
    const kids = this._node.children ??= [];
    if (typeof node === "string" || typeof node === "number") kids.push(text(node)._node);
    else if (node._node) kids.push(node._node);
    else if (node.kind) kids.push(node);
    return this;
  }
  children(nodes) {
    if (Array.isArray(nodes)) for (let i = 0; i < nodes.length; i++) this.child(nodes[i]);
    return this;
  }
  frames(list, periodMs) { return this._anim({ kind: "frames", frames: Array.isArray(list) ? list.map(String) : [], period_ms: whole(periodMs) }); }
  spin(periodMs) { return this._anim(spinSpec(periodMs)); }
  loop_anim(prop, opts) { return this._anim({ ...loopSpec(opts), prop: normProp(prop) }); }
  level(prop, opts) { return this._anim({ ...levelSpec(opts), prop: normProp(prop) }); }
  transition(opts = {}) {
    for (const prop of [opts.prop].flat()) {
      this._anim({
        kind: "transition", prop: normProp(prop), duration_ms: whole(opts.duration, 150), ease: opts.ease ?? "out",
        delay_ms: whole(opts.delay), from: opts.from == null ? undefined : num(opts.from),
      });
    }
    return this;
  }
  window_drag() { this._events().window_drag = true; return this; }
  block_pointer() { this._events().block_pointer = true; return this; }
  tooltip(words) { this._events().tip = words == null ? undefined : String(words); return this; }
  flex_none() { return this.flex_grow(0).flex_shrink(0); }
}

const proto = UiElement.prototype;
for (const k of [
  "flex", "flex_1", "flex_wrap", "w_full", "h_full", "size_full", "rounded_full", "truncate",
  "italic", "underline", "line_through", "nowrap", "border_dashed",
]) {
  proto[k] = function () { this._style()[k] = true; return this; };
}
for (const [m, f, v] of [
  ["flex_row", "flex_dir", "row"], ["flex_col", "flex_dir", "col"],
  ["flex_row_reverse", "flex_dir", "row_reverse"], ["flex_col_reverse", "flex_dir", "col_reverse"],
  ["items_center", "items", "center"], ["items_start", "items", "start"], ["items_end", "items", "end"],
  ["items_stretch", "items", "stretch"], ["items_baseline", "items", "baseline"],
  ["self_center", "align_self", "center"], ["self_start", "align_self", "start"], ["self_end", "align_self", "end"],
  ["self_stretch", "align_self", "stretch"],
  ["justify_center", "justify", "center"], ["justify_between", "justify", "between"],
  ["justify_start", "justify", "start"], ["justify_end", "justify", "end"],
  ["justify_around", "justify", "around"], ["justify_evenly", "justify", "evenly"],
  ["text_left", "text_align", "left"], ["text_center", "text_align", "center"], ["text_right", "text_align", "right"],
  ["font_mono", "font_family", "mono"], ["overflow_hidden", "overflow", "hidden"],
  ["overflow_scroll", "overflow", "scroll"], ["position_absolute", "position", "absolute"],
  ["cursor_pointer", "cursor", "pointer"], ["cursor_default", "cursor", "default"],
]) {
  proto[m] = function () { this._style()[f] = v; return this; };
}
for (const k of [
  "gap", "gap_x", "gap_y", "flex_shrink", "aspect",
  "p", "px", "py", "pt", "pb", "pl", "pr", "m", "mx", "my", "mt", "mb", "ml", "mr",
  "border", "border_t", "border_b", "border_l", "border_r",
  "rounded", "rounded_tl", "rounded_tr", "rounded_bl", "rounded_br",
  "opacity", "rotate", "scale", "text_size", "line_height",
]) {
  proto[k] = function (val) { this._style()[k] = Number(val); return this; };
}
for (const k of ["grid_cols", "grid_rows", "col_span", "row_span", "line_clamp"]) {
  proto[k] = function (val) { this._style()[k] = Math.max(1, Math.min(999, whole(val, 1))); return this; };
}
proto.flex_grow = function (val = 1) { this._style().flex_grow = num(val, 1); return this; };
// In points, or a part of the parent such as "50%".
for (const k of ["w", "h", "min_w", "max_w", "min_h", "max_h", "flex_basis", "top", "right", "bottom", "left"]) {
  proto[k] = function (val) {
    const style = this._style();
    if (typeof val === "string" && val.endsWith("%")) (style.percent ??= {})[k] = num(val.slice(0, -1));
    else {
      style[k] = Number(val);
      if (style.percent) delete style.percent[k];
    }
    return this;
  };
}
for (const k of ["bg", "border_color", "text_color", "font_family", "font_weight", "cursor"]) {
  proto[k] = function (val) { this._style()[k] = val == null ? undefined : String(val); return this; };
}
for (const [m, ev] of [
  ["on_click", "click"], ["on_mouse_down", "mouse_down"], ["on_hover", "hover"],
  ["on_right_click", "right_click"], ["on_mouse_up", "mouse_up"], ["on_mouse_move", "mouse_move"],
  ["on_drag", "drag"], ["on_resize", "resize"],
  ["on_key_down", "key_down"], ["on_scroll_wheel", "scroll_wheel"],
  ["on_window_mouse_move", "window_mouse_move"], ["on_window_mouse_up", "window_mouse_up"],
  ["on_size_change", "size_change"],
]) {
  proto[m] = function (fn) { this._events()[ev] = regHandler(fn); return this; };
}

const make = (kind) => new UiElement(kind);
const viz = (el, opts) => {
  if (opts?.height != null) el.h(opts.height);
  if (opts?.color != null) el.text_color(opts.color);
  return el;
};

export const div = () => make({ kind: "div" });
export const h_flex = () => make({ kind: "h_flex" });
export const v_flex = () => make({ kind: "v_flex" });
export const grid = (cols) => div().grid_cols(cols);
export const text = (content) => make({ kind: "text", value: content == null ? "" : String(content) });
export const svg = (path) => make({ kind: "svg", path: String(path ?? "") });
export const image = (path, fit = null) => make({ kind: "image", path: String(path ?? ""), fit });
export const drawing = (w, h, body) => make({
  kind: "drawing",
  svg: `<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="${Number(w)}" height="${Number(h)}" viewBox="0 0 ${Number(w)} ${Number(h)}">${body ?? ""}</svg>`,
}).w(w).h(h);
const ink = (v) => (v != null && typeof v === "object" ? gradient(v.from, v.to, v.angle) : String(v));
/** `"accent"` fills (or draws a line); `{ fill, stroke, width, dash, round }` says it all. */
const paintOf = (o, key = "fill") => {
  const p = o != null && typeof o === "object" && o.from === undefined ? o : { [key]: o ?? "ink" };
  const out = {};
  if (p.fill != null) out.fill = ink(p.fill);
  if (p.stroke != null) { out.stroke = ink(p.stroke); out.width = moving(p.width, 1); }
  if (p.dash != null) out.dash = [p.dash].flat().map((n) => num(n));
  if (p.round) out.round = true;
  return out;
};
const moving = (v, or = 0) => (v != null && typeof v === "object" ? v : num(v, or));

/** What `canvas` hands to its function. Every number may also be a `live.*` movement. */
class Pen {
  constructor() { this._ops = []; }
  _add(op, body) { this._ops.push({ [op]: body }); return this; }
  rect(x, y, w, h, o) {
    return this._add("rect", { x: moving(x), y: moving(y), w: moving(w), h: moving(h), r: moving(o?.r), paint: paintOf(o) });
  }
  circle(x, y, r, o) { return this._add("circle", { x: moving(x), y: moving(y), r: moving(r), paint: paintOf(o) }); }
  line(x1, y1, x2, y2, o) {
    return this._add("line", { x1: moving(x1), y1: moving(y1), x2: moving(x2), y2: moving(y2), paint: paintOf(o, "stroke") });
  }
  arc(x, y, r, from, to, o) {
    return this._add("arc", { x: moving(x), y: moving(y), r: moving(r), from: moving(from), to: moving(to), paint: paintOf(o, "stroke") });
  }
  path(d, o) { return this._add("path", { d: String(d ?? ""), paint: paintOf(o) }); }
  text(value, x, y, o) {
    return this._add("text", {
      value: value == null ? "" : String(value), x: moving(x), y: moving(y), size: moving(o?.size, 12), color: ink(o?.color ?? "ink"),
      align: o?.align, weight: o?.weight == null ? undefined : num(o.weight, 400), font: o?.font,
    });
  }
  spectrum(x, y, w, h, o) {
    return this._add("spectrum", {
      x: moving(x), y: moving(y), w: moving(w), h: moving(h), bars: Math.max(1, Math.min(128, whole(o?.bars, 32))),
      gap: moving(o?.gap, 2), r: moving(o?.r), inner: moving(o?.inner), look: o?.look, paint: paintOf(o, o?.look === "line" ? "stroke" : "fill"),
    });
  }
  group(at, fn) {
    const inner = new Pen();
    fn?.(inner);
    return this._add("group", {
      x: moving(at?.x), y: moving(at?.y), rotate: moving(at?.rotate), scale: moving(at?.scale, 1), opacity: moving(at?.opacity, 1), ops: inner._ops,
    });
  }
}
export const canvas = (w, h, draw) => {
  const pen = new Pen();
  if (typeof draw === "function") draw(pen);
  return make({ kind: "canvas", ops: pen._ops }).w(w).h(h);
};
export const input = (s) => make({
  kind: "input", state_id: s?._id ?? String(s ?? "input"),
  placeholder: s?._placeholder ?? null, value: s?._value ?? null,
});
export const button = (label = null) => make({ kind: "button", label: label == null ? null : String(label) });
export const scroll_area = (h = null, opts = null) => make({
  kind: "scroll_area", handle_id: h?._id, axis: opts?.axis == null ? undefined : String(opts.axis), scroll_to: h?._goal ?? undefined,
});
/** Only the rows on screen are made: the list asks for others as it is scrolled. */
export const virtual_list = (count, itemH, renderFn, h = null) => {
  const n = whole(count);
  const key = h?._id ?? `list_${listSeq++}`;
  const [from, to] = listRows.get(key) ?? [0, 40];
  const rows = Math.min(n, Math.max(1, Math.min(240, to - from)));
  const first = Math.max(0, Math.min(from, n - rows));
  // Before the rows' own handlers, so that its number does not depend on how many rows there are.
  const range = regHandler((ev) => {
    if (listRows.size > 256) listRows.clear();
    listRows.set(key, [whole(ev.first), whole(ev.last)]);
    cx.notify();
  });
  const el = make({ kind: "virtual_list", count: n, item_height: num(itemH), first, handle_id: h?._id, scroll_to: h?._goal ?? undefined });
  if (typeof renderFn === "function") for (let i = first; i < first + rows; i++) el.child(renderFn(i) || div());
  el._events().range = range;
  return el;
};
export const native = (slot) => make({ kind: "native_slot", slot: String(slot ?? "empty") });
export const vu_meter = (o) => viz(make({
  kind: "vu_meter", label: o?.label == null ? null : String(o.label), style: o?.style == null ? null : String(o.style),
}), o);
export const spectrum = (o) => viz(make({
  kind: "spectrum", bins: o?.bins == null ? null : Math.max(0, Math.min(255, Math.floor(Number(o.bins) || 0))),
}), o);
export const waveform = (o) => viz(make({
  kind: "waveform", interactive: o?.interactive == null ? null : Boolean(o.interactive),
}), o);
export const cover_art = (trackId, o) => {
  const el = make({
    kind: "cover_art", track_id: trackId == null ? null : String(trackId),
    radius: o?.radius == null ? null : Number(o.radius),
  });
  return o?.size != null ? el.size(o.size) : el;
};
export const peq_canvas = (o) => {
  const el = make({ kind: "peq_canvas", interactive: o?.interactive == null ? null : Boolean(o.interactive) });
  return o?.height != null ? el.h(o.height) : el;
};
