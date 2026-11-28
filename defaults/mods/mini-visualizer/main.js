import { View, h_flex, spectrum, vu_meter } from "orbis-ui";
import { props } from "orbis";

export default class MiniVisualizer extends View {
  render() {
    const bins = Number(props().bins) || 48;
    return h_flex()
      .w_full().h_full().px(12).py(6).gap(12).items_center().bg("surface")
      .children([
        spectrum({ bins, height: 48, color: "accent" }).flex_1(),
        vu_meter({ label: "L/R", style: "bar", height: 48, color: "accent" }).w(120),
      ]);
  }
}
