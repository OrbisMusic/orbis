import { View, h_flex, text } from "orbis-ui";
import { playback, currentTrack } from "orbis";

const clock = (s) => {
  const t = Math.max(0, Math.floor(Number(s) || 0));
  return `${Math.floor(t / 60)}:${String(t % 60).padStart(2, "0")}`;
};

export default class StatusBar extends View {
  render() {
    const pb = playback() || {};
    const track = currentTrack();
    const title = track ? `${track.title || "Untitled"} - ${track.artist || "Unknown artist"}` : "Nothing playing";
    const rate = pb.sampleRate ? `${(pb.sampleRate / 1000).toFixed(1)} kHz` : "";
    return h_flex()
      .w_full().h_full().px(10).gap(12).items_center()
      .bg("surface").border_color("edge")
      .text_size(11).text_color("muted")
      .children([
        text(pb.playing ? "Playing" : "Paused").text_color("accent"),
        text(title).flex_1().truncate().text_color("ink"),
        text([pb.format, rate].filter(Boolean).join(" / ")).font_mono(),
        text(`${clock(pb.elapsed)} / ${clock(pb.duration)}`).font_mono(),
      ]);
  }
}
