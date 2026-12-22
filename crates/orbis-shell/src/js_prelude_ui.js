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
globalThis.__orbis_begin_render = () => { globalThis.__orbis_handlers = new Map(); globalThis.__orbis_next_handler = 1; };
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
  constructor() { this._id = `scroll_${nextScrollId++}`; this._offsetY = 0; }
  scrollTo(offsetY) { this._offsetY = Number(offsetY) || 0; }
}

const normProp = (p) => (p === "w" ? "width" : p === "h" ? "height" : String(p || "opacity"));
const regHandler = (fn) => {
  if (typeof fn !== "function") return null;
  const id = globalThis.__orbis_next_handler++;
  globalThis.__orbis_handlers.set(id, fn);
  return id;
};

class UiElement {
  constructor(kind) { this._node = { id: null, kind, style: {}, events: {}, anims: [], children: [] }; }
  id(name) { this._node.id = name == null ? null : String(name); return this; }
  size(px) { const n = Number(px); this._node.style.w = n; this._node.style.h = n; return this; }
  bg_gradient(from, to, angle) {
    this._node.style.gradient = { from: String(from), to: String(to), angle: angle == null ? null : Number(angle) };
    return this;
  }
  shadow(preset = "md") { this._node.style.shadow = String(preset); return this; }
  font_weight(w) { this._node.style.font_weight = w == null ? null : String(w); return this; }
  hover(fn) {
    if (typeof fn !== "function") return this;
    const sub = new UiElement({ kind: "div" });
    const ret = fn(sub);
    this._node.style.hover = (ret && ret._node ? ret._node : sub._node).style;
    return this;
  }
  when(cond, fn) {
    if (!cond || typeof fn !== "function") return this;
    const out = fn(this);
    return out && out._node ? out : this;
  }
  child(node) {
    if (node == null || node === false || node === true) return this;
    if (typeof node === "string" || typeof node === "number") this._node.children.push(text(String(node))._node);
    else if (node._node) this._node.children.push(node._node);
    else if (node.kind) this._node.children.push(node);
    return this;
  }
  children(nodes) {
    if (Array.isArray(nodes)) for (let i = 0; i < nodes.length; i++) this.child(nodes[i]);
    return this;
  }
  frames(list, periodMs) {
    this._node.anims.push({
      kind: "frames", frames: Array.isArray(list) ? list.map(String) : [],
      period_ms: Math.max(0, Math.floor(Number(periodMs) || 0)),
    });
    return this;
  }
  spin(periodMs) {
    this._node.anims.push({ kind: "spin", period_ms: Math.max(0, Math.floor(Number(periodMs) || 0)) });
    return this;
  }
  loop_anim(prop, opts = {}) {
    this._node.anims.push({
      kind: "loop", prop: normProp(prop), from: Number(opts.from ?? 0), to: Number(opts.to ?? 1),
      period_ms: Math.max(0, Math.floor(Number(opts.period ?? 1000))),
    });
    return this;
  }
  level(prop, opts = {}) {
    const whole = (v) => Math.max(0, Math.min(255, Math.floor(Number(v) || 0)));
    this._node.anims.push({
      kind: "level", prop: normProp(prop), source: String(opts.source ?? "left"),
      from: Number(opts.from ?? 0), to: Number(opts.to ?? 1),
      band: whole(opts.band), of: whole(opts.of), steps: whole(opts.steps),
    });
    return this;
  }
  window_drag() { this._node.events.window_drag = true; return this; }
  transition(opts = {}) {
    this._node.anims.push({
      kind: "transition", prop: normProp(opts.prop),
      duration_ms: Math.max(0, Math.floor(Number(opts.duration ?? 150))),
    });
    return this;
  }
}

const proto = UiElement.prototype;
for (const k of ["flex", "flex_1", "flex_wrap", "w_full", "h_full", "size_full", "rounded_full", "truncate"]) {
  proto[k] = function () { this._node.style[k] = true; return this; };
}
for (const [m, f, v] of [
  ["flex_row", "flex_dir", "row"], ["flex_col", "flex_dir", "col"],
  ["items_center", "items", "center"], ["items_start", "items", "start"], ["items_end", "items", "end"],
  ["justify_center", "justify", "center"], ["justify_between", "justify", "between"],
  ["justify_start", "justify", "start"], ["justify_end", "justify", "end"],
  ["font_mono", "font_family", "mono"], ["overflow_hidden", "overflow", "hidden"],
  ["overflow_scroll", "overflow", "scroll"], ["position_absolute", "position", "absolute"],
  ["cursor_pointer", "cursor", "pointer"], ["cursor_default", "cursor", "default"],
]) {
  proto[m] = function () { this._node.style[f] = v; return this; };
}
for (const k of [
  "gap", "w", "h", "min_w", "max_w", "min_h", "max_h", "flex_shrink",
  "p", "px", "py", "pt", "pb", "pl", "pr", "m", "mx", "my",
  "border", "rounded", "opacity", "text_size", "top", "right", "bottom", "left",
]) {
  proto[k] = function (val) { this._node.style[k] = Number(val); return this; };
}
for (const k of ["bg", "border_color", "text_color", "font_family"]) {
  proto[k] = function (val) { this._node.style[k] = val == null ? null : String(val); return this; };
}
for (const [m, ev] of [
  ["on_click", "click"], ["on_mouse_down", "mouse_down"], ["on_hover", "hover"],
  ["on_key_down", "key_down"], ["on_scroll_wheel", "scroll_wheel"],
  ["on_window_mouse_move", "window_mouse_move"], ["on_window_mouse_up", "window_mouse_up"],
  ["on_size_change", "size_change"],
]) {
  proto[m] = function (fn) { this._node.events[ev] = regHandler(fn); return this; };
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
export const text = (content) => make({ kind: "text", value: content == null ? "" : String(content) });
export const svg = (path) => make({ kind: "svg", path: String(path ?? "") });
export const image = (path, fit = null) => make({ kind: "image", path: String(path ?? ""), fit });
export const drawing = (w, h, body) => make({
  kind: "drawing",
  svg: `<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="${Number(w)}" height="${Number(h)}" viewBox="0 0 ${Number(w)} ${Number(h)}">${body ?? ""}</svg>`,
}).w(w).h(h);
export const input = (s) => make({
  kind: "input", state_id: s?._id ?? String(s ?? "input"),
  placeholder: s?._placeholder ?? null, value: s?._value ?? null,
});
export const button = (label = null) => make({ kind: "button", label: label == null ? null : String(label) });
export const scroll_area = (h = null, opts = null) => make({
  kind: "scroll_area", handle_id: h?._id ?? null, axis: opts?.axis == null ? null : String(opts.axis),
});
export const virtual_list = (count, itemH, renderFn, h = null) => {
  const n = Math.max(0, Math.floor(Number(count) || 0));
  const el = make({ kind: "virtual_list", count: n, item_height: Number(itemH) || 0, handle_id: h?._id ?? null });
  if (typeof renderFn === "function") for (let i = 0, cap = Math.min(n, 2000); i < cap; i++) el.child(renderFn(i));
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
