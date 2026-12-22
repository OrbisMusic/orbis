// A turntable over the whole library: everything that moves is moved by the app, and JavaScript runs only when
// something is pressed, another track plays or the list needs other rows.
import { checking, currentTrack, library, playback, run } from "orbis";
import { View, canvas, cover_art, div, h_flex, live, svg, text, v_flex, virtual_list } from "orbis-ui";

const W = 380;
const DISC = { x: 150, y: 145, r: 124 };
const PAGE = 100;
const PAGES_KEPT = 8;

const clock = (s) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`;

export default class Turntable extends View {
  init(_, cx) {
    this.cx = cx;
    this.pages = new Map();
    this.total = 0;
    this.seek = null; // where the seek bar is held, 0..1
    this.load(0);
  }

  /** Fetches a page of the library, unless it is here or on its way. */
  load(page) {
    if (checking() || this.pages.has(page)) return;
    if (this.pages.size >= PAGES_KEPT) this.pages.delete(this.pages.keys().next().value);
    this.pages.set(page, []);
    this.cx.spawn(async (cx) => {
      const { total, rows } = await library({ sort: "title", offset: page * PAGE, limit: PAGE });
      this.total = total;
      if (this.pages.has(page)) this.pages.set(page, rows);
      cx.notify();
    });
  }

  row(i, playing) {
    const page = Math.floor(i / PAGE);
    this.load(page);
    const track = this.pages.get(page)?.[i % PAGE];
    const line = (s, size, color) => div().text_size(size).text_color(color).truncate().child(text(s));
    return h_flex().h_full().px(10).gap(10).items_center().rounded(8).cursor_pointer()
      .hover((el) => el.bg("hover")).active((el) => el.opacity(0.7))
      .on_click(() => track && run("queue.play_track", { track_id: track.id }))
      .child(v_flex().flex_1().min_w(0).children([
        line(track?.title ?? "", 13, track && track.id === playing ? "accent" : "ink"),
        line(track?.artist ?? "", 11, "muted"),
      ]))
      .child(div().text_size(11).text_color("dim").font_mono().child(text(track ? clock(track.duration) : "")));
  }

  deck(track, playing) {
    const picture = canvas(W, 290, (g) => {
      g.spectrum(DISC.x - 142, DISC.y - 142, 284, 284, { look: "ring", inner: DISC.r + 3, bars: 96, gap: 3, fill: "accent" });
      g.circle(DISC.x, DISC.y, DISC.r, { fill: { from: "#33333a", to: "#0b0b0d", angle: 135 } });
      for (const r of [82, 92, 102, 112]) g.circle(DISC.x, DISC.y, r, { stroke: "#ffffff14", width: 1 });
    });
    // The arm follows the position in the track from the edge of the disc to the label.
    const arm = canvas(W, 290, (g) => g
      .circle(330, 40, 17, { fill: "raised", stroke: "edge", width: 1 })
      .group({ x: 330, y: 40, rotate: live.level({ source: "position", from: 25, to: 42 }) }, (g) => g
        .line(0, 0, 0, 150, { stroke: "#c8c8ce", width: 4, round: true })
        .rect(-6, 142, 12, 24, { fill: "#8a8a92", r: 3 })));
    const label = cover_art(track?.id ?? null, { size: 132, radius: 66 }).position_absolute().left(DISC.x - 66).top(DISC.y - 66);
    return div().w(W).h(290).children([
      picture.position_absolute().left(0).top(0),
      playing ? label.spin(1800) : label,
      arm.position_absolute().left(0).top(0),
    ]);
  }

  bar(track) {
    const fill = div().h_full().rounded_full().bg("accent");
    return div().w(W).h(16).flex().items_center().cursor_pointer().id("seek")
      .on_drag((ev, cx) => {
        const part = Math.min(1, Math.max(0, ev.localX / ev.width));
        this.seek = ev.phase === "end" ? null : part;
        if (ev.phase === "end" && track) run("playback.seek", { seconds: part * track.duration });
        cx.notify();
      })
      .child(div().w_full().h(4).rounded_full().overflow_hidden().bg("vol_track")
        .child(this.seek === null ? fill.level("w", { source: "position", from: 0, to: W }) : fill.w(this.seek * W)));
  }

  render() {
    const track = currentTrack();
    const { playing } = playback();
    const button = (icon, command, size) => div().size(size).flex().items_center().justify_center().rounded_full().cursor_pointer()
      .bg("raised").hover((el) => el.bg("hover")).active((el) => el.opacity(0.7)).transition({ prop: "bg", duration: 150 })
      .on_click(() => run(command)).child(svg(icon).size(size * 0.45).text_color("ink"));
    return v_flex().size_full().p(20).gap(12).bg("canvas").window_drag()
      .child(this.deck(track, playing))
      .child(v_flex().items_center().children([
        div().w_full().text_center().text_size(17).font_weight(600).text_color("ink").truncate().child(text(track?.title ?? "Orbis Music")),
        div().w_full().text_center().text_size(12).text_color("muted").truncate().child(text(track?.artist ?? "")),
      ]))
      .child(this.bar(track))
      .child(h_flex().justify_center().items_center().gap(14).children([
        button("icons/prev-fill.svg", "playback.prev", 36),
        button(playing ? "icons/pause-fill.svg" : "icons/play-fill.svg", "playback.toggle", 46),
        button("icons/next-fill.svg", "playback.next", 36),
        button("icons/mini-player.svg", "theme.next", 36).tooltip("Next layout"),
      ]))
      .child(virtual_list(this.total, 46, (i) => this.row(i, track?.id)).id("tracks").flex_1().min_h(0));
  }
}
