import { View, v_flex, text, scroll_area, ScrollHandle } from "orbis-ui";
import { playback, currentTrack, checking, readTextFile } from "orbis";

// Parses "[mm:ss.xx] line" rows into sorted { at, line } entries.
const parseLrc = (src) =>
  String(src)
    .split("\n")
    .map((row) => row.match(/^\[(\d+):(\d+(?:\.\d+)?)\](.*)$/))
    .filter(Boolean)
    .map((m) => ({ at: Number(m[1]) * 60 + Number(m[2]), line: m[3].trim() }))
    .sort((a, b) => a.at - b.at);

export default class LyricsPanel extends View {
  init() {
    this.trackId = null;
    this.lines = [];
    this.status = "Nothing playing";
    this.scroll = new ScrollHandle();
  }

  load(track, cx) {
    this.trackId = track?.id ?? null;
    this.lines = [];
    const path = track?.path;
    if (!path || checking()) {
      this.status = track ? "No lyrics file" : "Nothing playing";
      return;
    }
    this.status = "Loading lyrics...";
    readTextFile(path.replace(/\.[^./]+$/, ".lrc"))
      .then((src) => { this.lines = parseLrc(src); this.status = this.lines.length ? "" : "No lyrics file"; })
      .catch(() => { this.status = "No lyrics file"; })
      .finally(() => cx.notify());
  }

  render(cx) {
    const track = currentTrack();
    if ((track?.id ?? null) !== this.trackId) this.load(track, cx);
    const now = Number(playback()?.elapsed) || 0;
    let active = -1;
    this.lines.forEach((l, i) => { if (l.at <= now) active = i; });
    const body = this.lines.length
      ? this.lines.map((l, i) =>
          text(l.line || "...").text_size(i === active ? 15 : 13).text_color(i === active ? "accent" : "muted"))
      : [text(this.status).text_color("muted")];
    return v_flex()
      .size_full().p(16).gap(10).bg("surface")
      .child(text("Lyrics").text_size(12).font_weight("semibold").text_color("subtle"))
      .child(scroll_area(this.scroll).flex_1().child(v_flex().gap(8).children(body)));
  }
}
