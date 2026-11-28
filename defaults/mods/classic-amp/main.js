import { View, div, h_flex, v_flex, text, svg, input, InputState, spectrum, virtual_list, scroll_area, ScrollHandle } from "orbis-ui";
import { playback, currentTrack, queue, tracks, dsp, props, run, shared, setShared } from "orbis";

// Winamp 2 base-skin palette: steel chrome, pledit green on black, #0000C6 selection, gold sliders.
const C = {
  chrome: "#38384e", chromeHi: "#7a7a9e", chromeLo: "#101018", lcd: "#000000",
  green: "#00ff00", dim: "#1f6f1f", white: "#ffffff", sel: "#0000c6",
  gold: "#d6c27a", knob: "#e0c850", ink: "#0c0c14", head: "#4a4a66", hover: "#0b2a5a",
};
const H = { main: 124, eq: 120, playlist: 360, pad: 12, gap: 4 };
const AMP_W = 312;

const fmt = (s) => {
  const t = Math.max(0, Math.floor(Number(s) || 0));
  const h = Math.floor(t / 3600), m = Math.floor((t % 3600) / 60), x = String(t % 60).padStart(2, "0");
  return h ? `${h}:${String(m).padStart(2, "0")}:${x}` : `${m}:${x}`;
};
const lcd = (el) => el.bg(C.lcd).border(1).border_color(C.chromeLo);
const sh = (k, d) => shared(`classic-amp.${k}`) ?? d;
const setSh = (k, v) => setShared(`classic-amp.${k}`, v);

// Panel visibility; with the library closed the window hugs the amp stack like the real thing.
const fitWindow = (hid) => {
  if (!hid["amp-library"]) return run("window.resize", { width: Number(sh("libw", 1280)), height: 820 });
  const h = H.pad + H.main + (hid["amp-eq"] ? 0 : H.gap + H.eq) + (hid["amp-playlist"] ? 0 : H.gap + H.playlist);
  run("window.resize", { width: AMP_W, height: h });
};
const setPanel = (id, hide) => {
  const next = { ...sh("hidden", {}), [id]: hide };
  setSh("hidden", next);
  run(hide ? "layout.hide" : "layout.show", { node_id: id });
  fitWindow(next);
};

// Title bar: gold grip, ribbed stripes, caption, stripes, close box.
const ribs = () => v_flex().flex_1().gap(1).justify_center()
  .children([0, 1, 2].map(() => div().h(1).bg_gradient(C.gold, "#8a7a40", 90)));
const titleStrip = (label, onClose) =>
  h_flex().h(14).px(3).gap(4).items_center().bg_gradient("#262638", "#4a4a68", 180)
    .child(div().w(6).h(6).bg(C.gold).border(1).border_color(C.ink))
    .child(ribs())
    .child(text(label).text_size(8).font_weight("bold").text_color(C.white))
    .child(ribs())
    .when(!!onClose, (el) => el.child(
      div().w(10).h(9).flex().items_center().justify_center().bg_gradient("#d8d8e8", "#8888a4", 180)
        .border(1).border_color(C.ink).cursor_pointer().hover((b) => b.bg("#e04040"))
        .on_click(onClose).child(svg("icons/x.svg").w(7).h(7).text_color(C.ink))));
const frame = (label, body, onClose) =>
  v_flex().size_full().bg_gradient("#44445e", "#2e2e42", 180).border(1).border_color(C.chromeHi)
    .child(titleStrip(label, onClose)).child(body);

// Raised steel key; inverts while hovered for the pressed look.
const key = (icon, onClick, w = 23, label = null, h = 18) =>
  div().w(w).h(h).flex().items_center().justify_center().cursor_pointer()
    .bg_gradient("#f2f2fa", "#7c7c98", 180).border(1).border_color(C.ink)
    .hover((el) => el.bg_gradient("#7c7c98", "#dcdcea", 180))
    .on_click(onClick)
    .child(label ? text(label).text_size(7).font_weight("bold").text_color(C.ink)
                 : svg(`icons/${icon}.svg`).w(h > 14 ? 9 : 7).h(h > 14 ? 9 : 7).text_color(C.ink));

const led = (label, lit, onClick) =>
  h_flex().h(10).px(2).gap(2).items_center().cursor_pointer()
    .bg(C.chromeLo).border(1).border_color(C.chromeHi).on_click(onClick)
    .child(div().w(4).h(4).bg(lit ? C.green : C.dim))
    .child(text(label).text_size(6).font_weight("bold").text_color(lit ? C.white : C.chromeHi));

// Horizontal slider with a gold thumb; scroll to adjust.
const hslider = (frac, width, onWheel, fill) => {
  const x = Math.round(Math.max(0, Math.min(1, frac)) * (width - 14));
  return h_flex().w(width).h(9).items_center().bg(C.chromeLo).border(1).border_color(C.chromeHi)
    .on_scroll_wheel((ev) => onWheel(ev.deltaY < 0 ? 1 : -1))
    .child(div().w(x).h(5).bg_gradient(C.dim, fill, 90))
    .child(div().w(12).h(7).bg_gradient("#f8eeb0", C.knob, 180).border(1).border_color(C.ink));
};

// EQ slider: -15..+15 dB with a lit level bar under the knob; scroll changes 1 dB.
const vslider = (gain, onWheel, label) => {
  const top = Math.round((1 - (Math.max(-15, Math.min(15, gain)) + 15) / 30) * 52);
  return v_flex().flex_1().items_center().gap(2)
    .child(v_flex().w(9).h(62).bg(C.chromeLo).border(1).border_color(C.chromeHi).items_center()
      .on_scroll_wheel((ev) => onWheel(ev.deltaY < 0 ? 1 : -1))
      .child(div().h(top))
      .child(div().w(13).h(8).flex_shrink(0).bg_gradient("#f8eeb0", C.knob, 180).border(1).border_color(C.ink))
      .child(div().w(3).flex_1().bg_gradient("#e0c020", C.dim, 180)))
    .child(text(label).text_size(6).text_color(C.white));
};
const freqLabel = (f) => (f >= 1000 ? `${Math.round(f / 100) / 10}K`.replace(".0K", "K") : String(Math.round(f)));

export default class ClassicAmp extends View {
  init() {
    this.pl = new ScrollHandle();
    this.lib = new ScrollHandle();
    this.search = new InputState("", "Search library");
  }

  render(cx) {
    switch (props().role) {
      case "eq": return this.eq();
      case "playlist": return this.playlist();
      case "tree": return this.tree();
      case "library": return this.library(cx);
      case "title": return titleStrip(String(props().label || "ORBIS"), () => setPanel(String(props().close), true)).w_full();
      default: return this.main();
    }
  }

  main() {
    const pb = playback() || {}, t = currentTrack(), q = queue() || {}, hid = sh("hidden", {});
    const dur = Number(pb.duration) || 0, el = Number(pb.elapsed) || 0, vol = Number(pb.volume) || 0;
    const remain = sh("remain", false);
    const title = t ? `${(q.index ?? 0) + 1}. ${t.artist || "Unknown"} - ${t.title || "Untitled"} (${fmt(t.duration)})  ***  ` : "Orbis Media Player  ***  ";
    const clutter = v_flex().w(9).h(46).justify_between().bg(C.chromeLo).border(1).border_color(C.chromeHi)
      .children([
        ["O", () => run("app.settings", {})],
        ["A", () => setSh("remain", !remain)],
        ["I", () => run("app.palette", {})],
        ["D", () => { const big = !sh("double", false); setSh("double", big); run(big ? "app.zoom_in" : "app.zoom_reset", big ? { step: 0.5 } : {}); }],
        ["V", () => setSh("vis", !sh("vis", true))],
      ].map(([l, f]) => text(l).w_full().text_size(6).font_weight("bold").text_color(C.gold).cursor_pointer()
        .hover((e) => e.text_color(C.white)).on_click(f)));
    const time = remain && dur > 0 ? `-${fmt(dur - el)}` : fmt(el);
    // The spectrum canvas is 64px with bars at the bottom; justify_end keeps only its lower 20px.
    const vis = sh("vis", true)
      ? v_flex().w_full().h(20).justify_end().overflow_hidden()
          .child(div().w_full().h(64).flex_shrink(0).child(spectrum({ bins: 19, color: C.green })))
      : div().h(20);
    const display = lcd(v_flex()).w(92).flex_shrink(0).h(46).px(3)
      .child(h_flex().h(24).gap(3).items_center().cursor_pointer().on_click(() => setSh("remain", !remain))
        .child(svg(pb.playing ? "icons/play-fill.svg" : "icons/pause-fill.svg").w(6).h(6).text_color(C.green))
        .child(text(time).font_mono().text_size(19).font_weight("bold").text_color(C.green)))
      .child(vis);
    const info = v_flex().flex_1().min_w(0).gap(3)
      .child(lcd(div()).h(13).px(3).flex().items_center().overflow_hidden()
        .child(text(title).text_size(8).text_color(C.green).truncate()))
      .child(h_flex().gap(2).items_center()
        .child(lcd(div()).px(2).child(text(String(t?.format || "---").toUpperCase()).text_size(7).text_color(C.green)))
        .child(text("fmt").text_size(6).text_color(C.white))
        .child(lcd(div()).px(2).child(text(t?.sampleRate ? String(Math.round(t.sampleRate / 1000)) : "--").text_size(7).text_color(C.green)))
        .child(text("kHz").text_size(6).text_color(C.white))
        .child(div().flex_1())
        .child(text("mono").text_size(6).text_color(C.dim))
        .child(text("stereo").text_size(6).font_weight("bold").text_color(pb.playing ? C.green : C.dim)))
      .child(h_flex().gap(3).items_center()
        .child(hslider(vol / 100, 72, (d) => run("playback.volume", { volume: Math.max(0, Math.min(100, vol + d * 4)) }), "#40e040"))
        .child(hslider(0.5, 36, () => {}, "#40e040"))
        .child(div().flex_1())
        .child(led("EQ", !hid["amp-eq"], () => setPanel("amp-eq", !hid["amp-eq"])))
        .child(led("PL", !hid["amp-playlist"], () => setPanel("amp-playlist", !hid["amp-playlist"]))));
    const seekW = 288, thumb = Math.round((dur > 0 ? Math.min(1, el / dur) : 0) * (seekW - 30));
    const seek = h_flex().h(10).w(seekW).bg(C.chromeLo).border(1).border_color(C.chromeHi).items_center()
      .on_scroll_wheel((ev) => run("playback.seek", { delta: ev.deltaY < 0 ? 5 : -5 }))
      .child(div().w(thumb)).child(div().w(28).h(8).bg_gradient("#f8eeb0", C.knob, 180).border(1).border_color(C.ink));
    const rep = q.repeat && q.repeat !== "off";
    const transport = h_flex().items_center()
      .child(key("prev-fill", () => run("playback.prev", {})))
      .child(key("play-fill", () => run("playback.play", {})))
      .child(key("pause-fill", () => run("playback.pause", {})))
      .child(key("stop-fill", () => { run("playback.pause", {}); run("playback.seek", { seconds: 0 }); }))
      .child(key("next-fill", () => run("playback.next", {})))
      .child(div().w(5))
      .child(key("chevron-up", () => run("app.palette", {}), 22))
      .child(div().w(6))
      .child(key(null, () => run("queue.shuffle", {}), 44, q.shuffle ? "SHUFFLE ●" : "SHUFFLE"))
      .child(key(q.repeat === "one" ? "repeat-1" : "repeat", () => run("queue.repeat", {}), 26))
      .child(div().w(2)).child(div().w(4).h(4).bg(rep ? C.green : C.dim))
      .child(div().flex_1())
      .child(led("ML", !hid["amp-library"], () => setPanel("amp-library", !hid["amp-library"])))
      .child(div().w(3))
      .child(svg("icons/audio-lines.svg").w(14).h(14).text_color(C.gold));
    return frame("O R B I S", v_flex().flex_1().p(3).gap(4)
      .child(h_flex().gap(3).child(clutter).child(display).child(info))
      .child(seek)
      .child(transport), () => run("theme.reset", {}));
  }

  eq() {
    const d = dsp() || {};
    const bands = Array.isArray(d.bands) ? d.bands : [];
    const pre = Number(d.preamp) || 0;
    const top = h_flex().gap(3).items_center()
      .child(led("ON", bands.some((b) => b.enabled && b.gain !== 0), () => run("app.settings", {})))
      .child(led("XFEED", !!d.crossfeed, () => run("dsp.toggle_crossfeed", {})))
      .child(div().flex_1())
      .child(text(d.profileId ? String(d.profileId) : "FLAT").text_size(6).text_color(C.green).truncate())
      .child(key(null, () => run("app.settings", {}), 42, "PRESETS", 12));
    const scale = v_flex().h(62).justify_between().px(1)
      .children(["+15db", "+0db", "-15db"].map((s) => text(s).text_size(5).text_color(C.white)));
    const sliders = bands.length
      ? bands.slice(0, 10).map((b, i) => vslider(Number(b.gain) || 0,
          (dx) => run("dsp.set_band", { index: i, gain_db: (Number(b.gain) || 0) + dx }), freqLabel(Number(b.freq) || 0)))
      : [text("Add PEQ bands in Audio settings").text_size(7).text_color(C.dim)];
    return frame("ORBIS EQUALIZER", v_flex().flex_1().p(3).gap(3)
      .child(top)
      .child(h_flex().gap(1).items_end()
        .child(v_flex().w(22).child(vslider(pre, (dx) => run("dsp.set_preamp", { gain_db: pre + dx }), "PREAMP")))
        .child(scale)
        .child(h_flex().flex_1().items_end().children(sliders))), () => setPanel("amp-eq", true));
  }

  playlist() {
    const q = queue() || { items: [], index: -1 };
    const items = q.items || [], pb = playback() || {};
    const total = items.reduce((s, t) => s + (Number(t.duration) || 0), 0);
    const row = (i) => {
      const t = items[i], on = i === q.index;
      return h_flex().h(13).px(3).gap(4).items_center().cursor_pointer()
        .hover((el) => el.bg(C.hover))
        .on_click(() => run("queue.play_track", { track_id: t.id }))
        .child(text(`${i + 1}. ${t.artist || "Unknown"} - ${t.title || "Untitled"}`).flex_1().text_size(9).text_color(on ? C.white : C.green).truncate())
        .child(text(fmt(t.duration)).text_size(9).text_color(on ? C.white : C.green));
    };
    const list = items.length
      ? virtual_list(items.length, 13, row)
      : text("Playlist is empty - pick tracks in the library.").p(3).text_size(9).text_color(C.dim);
    const mini = h_flex()
      .children([["prev-fill", "playback.prev"], ["play-fill", "playback.play"], ["pause-fill", "playback.pause"], ["next-fill", "playback.next"]]
        .map(([i, c]) => key(i, () => run(c, {}), 11, null, 10)));
    const footer = h_flex().h(22).gap(2).items_center()
      .child(key(null, () => run("app.palette", {}), 24, "ADD", 16))
      .child(key(null, () => setSh("lib", "queue"), 24, "SEL", 16))
      .child(div().flex_1())
      .child(v_flex().gap(1).items_center()
        .child(lcd(div()).px(3).child(text(`${fmt(pb.elapsed)}/${fmt(total)}`).font_mono().text_size(7).text_color(C.green)))
        .child(mini))
      .child(div().flex_1())
      .child(key(null, () => setSh("lib", "queue"), 34, "LIST", 16));
    return frame("ORBIS PLAYLIST", v_flex().flex_1().p(3).gap(3)
      .child(lcd(v_flex()).flex_1().min_h(0).overflow_hidden().child(scroll_area(this.pl).size_full().child(list)))
      .child(footer), () => setPanel("amp-playlist", true));
  }

  tree() {
    const sel = sh("lib", "audio");
    const groups = [
      ["Local Library", [["Audio", "audio", "music-2"], ["Favorites", "favorites", "heart"], ["Genres", "genres", "guitar"], ["Now Playing", "queue", "list-music"]]],
      ["Orbis", [["Preferences", "prefs", "settings"], ["Command Palette", "palette", "search"]]],
    ];
    const item = ([label, id, icon]) => h_flex().h(16).pl(14).pr(3).gap(4).items_center().cursor_pointer()
      .when(id === sel, (e) => e.bg(C.sel)).hover((e) => e.bg(C.hover))
      .on_click(() => (id === "prefs" ? run("app.settings", {}) : id === "palette" ? run("app.palette", {}) : setSh("lib", id)))
      .child(svg(`icons/${icon}.svg`).w(10).h(10).text_color(C.green))
      .child(text(label).text_size(9).text_color(id === sel ? C.white : C.green).truncate());
    return lcd(v_flex()).size_full().py(3).gap(2).children(groups.map(([g, items]) => v_flex()
      .child(h_flex().h(16).px(3).gap(3).items_center()
        .child(svg("icons/chevron-down.svg").w(8).h(8).text_color(C.green))
        .child(text(g).text_size(9).font_weight("bold").text_color(C.green)))
      .children(items.map(item))));
  }

  // Media-library browser: search, two filter panes, then the track table.
  library(cx) {
    const view = sh("lib", "audio");
    const needle = this.search.value().trim().toLowerCase();
    let all = view === "queue" ? (queue()?.items || []) : (tracks() || []);
    if (view === "favorites") all = all.filter((t) => t.liked);
    if (needle) all = all.filter((t) => [t.title, t.artist, t.album, t.genre].some((v) => String(v || "").toLowerCase().includes(needle)));
    const firstKey = view === "genres" ? (t) => t.genre || "Unknown" : (t) => t.artist || "Unknown";
    const firstName = view === "genres" ? "Genre" : "Artist";
    const a = sh("pick1", null), b = sh("pick2", null);
    const tally = (list, k) => [...list.reduce((m, t) => m.set(k(t), (m.get(k(t)) || 0) + 1), new Map())].sort((x, y) => x[0].localeCompare(y[0]));
    const firsts = tally(all, firstKey);
    const byFirst = a ? all.filter((t) => firstKey(t) === a) : all;
    const albums = tally(byFirst, (t) => t.album || "(no album)");
    const shown = b ? byFirst.filter((t) => (t.album || "(no album)") === b) : byFirst;
    const cell = (v, w, color) => text(String(v ?? "")).px(3).text_size(9).text_color(color).truncate()
      .when(w > 0, (e) => e.w(w).flex_shrink(0)).when(w === 0, (e) => e.flex_1().min_w(0));
    const head = (cols) => h_flex().h(15).flex_shrink(0).bg_gradient("#5a5a7a", "#3a3a52", 180).items_center()
      .children(cols.map(([l, w]) => cell(l, w, C.white)));
    const pane = (title, rows, cur, k) => lcd(v_flex()).flex_1().min_w(0).overflow_hidden()
      .child(head([[title, 0], ["Tracks", 46]]))
      .child(scroll_area().flex_1().child(v_flex().children(
        [[null, all.length], ...rows].map(([v, n]) => h_flex().h(14).items_center().cursor_pointer()
          .when(v === cur, (e) => e.bg(C.sel)).hover((e) => e.bg(C.hover))
          .on_click(() => { setSh(k, v); if (k === "pick1") setSh("pick2", null); })
          .child(cell(v ?? `All (${rows.length} ${title.toLowerCase()}s)`, 0, v === cur ? C.white : C.green))
          .child(cell(n, 46, v === cur ? C.white : C.green))))));
    const playing = currentTrack()?.id;
    const cols = [["Artist", 150], ["Album", 170], ["Title", 0], ["Length", 50], ["Genre", 90], ["Format", 80]];
    const row = (i) => {
      const t = shown[i], c = t.id === playing ? C.white : C.green;
      const vals = [t.artist, t.album, t.title, fmt(t.duration), t.genre,
        `${String(t.format || "").toUpperCase()} ${t.sampleRate ? `${Math.round(t.sampleRate / 1000)}k` : ""}`];
      return h_flex().h(14).items_center().cursor_pointer().when(t.id === playing, (e) => e.bg(C.sel)).hover((e) => e.bg(C.hover))
        .on_click(() => run("queue.play_track", { track_id: t.id }))
        .children(vals.map((v, k) => cell(v, cols[k][1], c)));
    };
    const total = shown.reduce((s, t) => s + (Number(t.duration) || 0), 0);
    const searchBar = h_flex().h(18).gap(4).items_center().flex_shrink(0)
      .child(text("Search:").text_size(9).text_color(C.white))
      .child(lcd(div()).flex_1().h(16).px(3).flex().items_center()
        .child(input(this.search).w_full().text_size(9).text_color(C.green).on_key_down((_ev, c) => (c || cx).notify())))
      .child(key(null, (_ev, c) => { this.search.setValue(""); (c || cx).notify(); }, 74, "Clear Search", 16));
    return v_flex().size_full().gap(3)
      .child(searchBar)
      .child(h_flex().h(150).flex_shrink(0).gap(3)
        .child(pane(firstName, firsts, a, "pick1"))
        .child(pane("Album", albums, b, "pick2")))
      .child(lcd(v_flex()).flex_1().min_h(0).overflow_hidden()
        .child(head(cols))
        .child(scroll_area(this.lib).flex_1().min_h(0).child(virtual_list(shown.length, 14, row))))
      .child(h_flex().h(18).flex_shrink(0).gap(6).items_center()
        .child(key(null, () => shown[0] && run("queue.play_track", { track_id: shown[0].id }), 40, "Play", 16))
        .child(text(`${shown.length} items [${fmt(total)}]`).text_size(9).text_color(C.white)));
  }
}
