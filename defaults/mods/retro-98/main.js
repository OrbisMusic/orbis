import { View, div, h_flex, v_flex, text, button, native } from "orbis-ui";
import { playback, currentTrack, props, run } from "orbis";

// Classic raised and sunken bevels, drawn with a 2px border.
const raised = (el) => el.bg("#c0c0c0").border(2).border_color("#ffffff");
const sunken = (el) => el.bg("#ffffff").border(2).border_color("#808080");

const titleBar = (label) =>
  h_flex()
    .h(22).px(4).gap(4).items_center().justify_between()
    .bg_gradient("#000080", "#1084d0", 90)
    .child(text(label).text_size(12).font_weight("bold").text_color("#ffffff").truncate())
    .child(
      h_flex().gap(2).children([
        raised(button("_")).w(18).h(16).text_size(10).text_color("#000000"),
        raised(button("x")).w(18).h(16).text_size(10).text_color("#000000")
          .on_click(() => run("theme.reset", {})),
      ])
    );

const nowPlaying = () => {
  const track = currentTrack();
  return track ? `${track.title || "Untitled"} - ${track.artist || "Unknown"}` : "Nothing playing";
};

const transport = () =>
  h_flex().gap(4).children([
    raised(button("|<")).w(32).h(22).on_click(() => run("playback.prev", {})),
    raised(button(playback()?.playing ? "||" : ">")).w(32).h(22).on_click(() => run("playback.toggle", {})),
    raised(button(">|")).w(32).h(22).on_click(() => run("playback.next", {})),
  ]);

export default class Retro98 extends View {
  render() {
    return props().role === "mini" ? this.mini() : this.desktop();
  }

  desktop() {
    const menu = h_flex().h(20).px(6).gap(14).items_center().text_size(12).text_color("#000000")
      .children(["File", "Edit", "View", "Play", "Help"].map((m) => text(m)));
    const window = raised(v_flex()).flex_1().m(16).p(2).gap(2).text_color("#000000")
      .children([
        titleBar("Orbis Media Player"),
        menu,
        sunken(div()).flex_1().overflow_hidden().child(native("stage")),
        h_flex().h(30).px(4).gap(8).items_center()
          .child(transport())
          .child(sunken(div()).flex_1().px(6).py(2).child(text(nowPlaying()).text_size(12).truncate())),
      ]);
    const taskbar = raised(h_flex()).h(30).px(4).gap(6).items_center()
      .child(raised(button("Start")).h(22).px(8).font_weight("bold").on_click(() => run("app.palette", {})))
      .child(raised(button("Settings")).h(22).px(8).on_click(() => run("app.settings", {})))
      .child(sunken(div()).flex_1().px(6).py(2).child(text(nowPlaying()).text_size(11).truncate()));
    return v_flex().size_full().bg("#008080").children([window, taskbar]);
  }

  mini() {
    return raised(v_flex()).size_full().p(2).gap(4).text_color("#000000")
      .children([
        titleBar("Orbis Mini"),
        sunken(div()).px(6).py(4).child(text(nowPlaying()).text_size(12).truncate()),
        h_flex().px(4).justify_center().child(transport()),
      ]);
  }
}
