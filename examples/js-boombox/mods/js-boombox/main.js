// Boombox Amp again, written only with what every mod can use: a picture for the case, controls placed over it,
// and speakers that move with the music. Places are in picture units; the window is 1.5 points per unit.
import { currentTrack, dsp, playback, run } from "orbis";
import { View, div, drawing, image, text } from "orbis-ui";

const S = 1.5;
const [OX, OY] = [3, 8]; // the picture's top-left corner
const INK = "#3a3a3a";
const TONE_DB = 12;

const KNOBS = {
  volume: { x: 154, y: 171, r: 20, reach: 12.5, dot: 1.6 },
  treble: { x: 193.5, y: 165, r: 14, reach: 8.4, dot: 1.2, covers: (hz) => hz >= 3500 },
  bass: { x: 223.8, y: 165, r: 14, reach: 8.4, dot: 1.2, covers: (hz) => hz <= 160 },
};
const SEEK = { x: 196, y: 189, w: 91, h: 9 };
const BUTTONS = [
  ["playback.toggle", 242.5, 149.5, 22, 17.5, 2],
  ["playback.stop", 242.5, 170, 22, 17.5, 2],
  ["app.add_folder", 269.5, 149.5, 18.5, 12.7, 2],
  ["playback.next", 269.5, 162.2, 18.5, 12.6, 0],
  ["playback.prev", 269.5, 174.8, 18.5, 12.7, 2],
  ["theme.next", 163, 113.5, 19, 14.5, 1],
  ["app.settings", 260, 113.5, 19, 14.5, 1],
  ["dsp.toggle_eq", 293.2, 170.2, 23.6, 23.6, 11.8],
];
/** One column of the spectrum: a single drawing, as a render that makes hundreds of elements runs out of time. */
const LAMPS = Array.from({ length: 8 }, (_, n) => `<rect y="${n * 4}" width="3" height="3" fill="${INK}"/>`).join("");

const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));
/** An element at a place on the picture. */
const at = (el, x, y, w, h) => el.position_absolute().left((x - OX) * S).top((y - OY) * S).w(w * S).h(h * S);
const around = (el, x, y, r) => at(el, x - r, y - r, r * 2, r * 2);
/** Degrees from 12 o'clock, clockwise. */
const angle = (k, ev) => (Math.atan2(ev.x / S + OX - k.x, k.y - (ev.y / S + OY)) * 180) / Math.PI;
const clock = (s) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`;

export default class Boombox extends View {
  init() {
    this.held = null; // a knob's name and turn, or "seek"
    this.countUp = false;
    this.wheel = 0; // scrolling not yet worth a step of volume
  }

  bands(k) {
    return dsp().bands?.map((b, index) => ({ ...b, index })).filter((b) => k.covers(b.freq)) ?? [];
  }

  /** Where a knob stands, 0..100. */
  percent(name) {
    if (this.held?.name === name) return this.held.turn;
    if (name === "volume") return playback().muted ? 0 : playback().volume;
    const bands = this.bands(KNOBS[name]);
    const mean = bands.reduce((sum, b) => sum + b.gain, 0) / Math.max(1, bands.length);
    return (mean / TONE_DB + 1) * 50;
  }

  turn(name, to) {
    if (name === "volume") return run("playback.volume", { volume: Math.round(to) });
    const gain = Math.round((to / 50 - 1) * TONE_DB * 2) / 2;
    if (gain === this.held.gain) return;
    this.held.gain = gain;
    for (const b of this.bands(KNOBS[name])) run("dsp.set_band", { index: b.index, gain_db: gain });
  }

  seek(ev) {
    const part = clamp((ev.x / S + OX - SEEK.x - 5) / (SEEK.w - 10), 0, 1);
    run("playback.seek", { seconds: part * playback().duration });
  }

  /** 1% for every 3 points, as a trackpad sends many small moves. */
  scroll(ev) {
    this.wheel += ev.deltaY / 3;
    const steps = Math.trunc(this.wheel);
    this.wheel -= steps;
    if (steps) run("playback.volume", { volume: clamp(playback().volume + steps, 0, 100) });
  }

  move(ev, cx) {
    if (!this.held) return;
    if (this.held === "seek") return this.seek(ev);
    const now = angle(KNOBS[this.held.name], ev);
    // The shortest way round; 270 degrees are the whole range.
    const by = ((now - this.held.angle + 540) % 360) - 180;
    this.held.angle = now;
    this.held.turn = clamp(this.held.turn + (by * 100) / 270, 0, 100);
    this.turn(this.held.name, this.held.turn);
    cx.notify();
  }

  speaker(x, source) {
    // A picture in a box that swells about its middle: left and top go back as width and height grow.
    const swell = (file, r, grow) => {
      const big = r * (1 + grow);
      const side = (el, prop, from, to) => el.level(prop, { source, from: from * S, to: to * S });
      let el = around(div(), x, 128.5, r).child(image(file).size_full());
      el = side(side(el, "w", r * 2, big * 2), "h", r * 2, big * 2);
      return side(side(el, "left", x - r - OX, x - big - OX), "top", 128.5 - r - OY, 128.5 - big - OY);
    };
    const ring = around(div(), x, 128.5, 46).rounded_full().border(2).border_color("#ffffff");
    return [ring.level("opacity", { source, from: 0, to: 0.35 }), swell("cone.svg", 43, 0.06), swell("cap.svg", 14, 0.28)];
  }

  knob(name) {
    const k = KNOBS[name];
    const turn = (-135 + 2.7 * this.percent(name)) * (Math.PI / 180);
    const dot = around(div(), k.x + k.reach * Math.sin(turn), k.y - k.reach * Math.cos(turn), k.dot).rounded_full().bg("#4e4e4e");
    const grip = around(div(), k.x, k.y, k.r).id(name).cursor_pointer().on_mouse_down((ev) => {
      this.held = { name, turn: this.percent(name), angle: angle(k, ev) };
    });
    return [dot, grip];
  }

  render() {
    const { playing, elapsed, duration, volume, muted } = playback();
    const track = currentTrack();
    const eq = dsp().bands?.some((b) => b.enabled);
    const played = duration > 0 ? clamp(elapsed / duration, 0, 1) : 0;
    const label = (s, x, y, w, size = 8) => at(div(), x, y, w, 10).font_mono().text_size(size).text_color(INK).truncate().child(text(s));
    const bars = Array.from({ length: 21 }, (_, i) =>
      at(div(), 180 + i * 4, 70, 3, 31).overflow_hidden().child(
        // The lamps stand still in a window that opens upwards, one lamp at a time.
        div().position_absolute().left(0).bottom(0).w(3 * S).overflow_hidden()
          .level("h", { source: "band", band: i, of: 21, steps: 8, from: 0, to: 32 * S })
          .child(drawing(3, 31, LAMPS).position_absolute().left(0).bottom(0).w(3 * S).h(31 * S)),
      ),
    );
    const wedge = Array.from({ length: 10 }, (_, i) => {
      const w = 1 + Math.floor((i * 13) / 9);
      return at(div(), 174 - w, 100 - i * 3, w, 2).bg(!muted && volume * 10 > i * 100 ? INK : "#b2b2b2");
    });
    const grip = at(div(), SEEK.x + (SEEK.w - 10) * played, SEEK.y + 1.3, 10, 6.4).rounded(4).border(1).border_color("#7a7a7a").bg_gradient("#ffffff", "#adadad");
    const state = playing ? `<path d="M0 0l8 5-8 5z" fill="${INK}"/>` : `<path d="M0 0h3v10H0zM5 0h3v10H5z" fill="${INK}"/>`;

    return div().size_full().overflow_hidden().window_drag()
      .on_window_mouse_move((ev, cx) => this.move(ev, cx))
      .on_window_mouse_up((_, cx) => { this.held = null; cx.notify(); })
      .on_scroll_wheel((ev) => this.scroll(ev))
      .child(image("case.svg").position_absolute().left(0).top(0).size_full())
      .children([...this.speaker(75, "speaker_left"), ...this.speaker(368, "speaker_right")])
      .children([...bars, ...wedge])
      .child(at(drawing(8, 10, state), 273, 76, 7, 9))
      .child(label(track ? `${track.artist} - ${track.title}` : "Orbis Music", 163, 103, 118, 10))
      .child(
        label(this.countUp ? clock(elapsed) : `-${clock(duration - elapsed)}`, 189, 112, 61, 17).h(16 * S).flex().justify_center().cursor_pointer()
          .on_click((_, cx) => { this.countUp = !this.countUp; cx.notify(); }),
      )
      .children([label("TH", 168, 116, 14), label("SET", 262, 116, 16), label("EQ", 299, 177, 14)])
      .children(Object.keys(KNOBS).flatMap((name) => this.knob(name)))
      .child(grip)
      .child(at(div(), SEEK.x, SEEK.y, SEEK.w, SEEK.h).id("seek").cursor_pointer().on_mouse_down((ev) => { this.held = "seek"; this.seek(ev); }))
      .child(around(div(), 297.5, 161, 3.5).rounded_full().bg(eq ? "#00000000" : "#303030b0"))
      .children(BUTTONS.map(([command, x, y, w, h, r]) =>
        at(div(), x, y, w, h).id(command).rounded(r * S).cursor_pointer().hover((el) => el.bg("#ffffff24")).on_click(() => run(command))));
  }
}
