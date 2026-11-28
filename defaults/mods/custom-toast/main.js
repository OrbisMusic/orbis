import { View, v_flex, h_flex, text, button } from "orbis-ui";
import { closeOverlay } from "orbis";

const LEVEL_COLORS = { info: "accent", success: "success", warning: "warning", error: "danger" };

export default class CustomToast extends View {
  init(props, cx) {
    this.props = props || {};
    this.timer = cx.timer.after(Number(this.props.timeout) || 4000, () => closeOverlay(this.props.id));
  }

  render() {
    const { title = "Orbis", body = "", level = "info" } = this.props;
    return v_flex()
      .w(320).p(12).gap(4).rounded(4).border(2)
      .bg("modal").border_color(LEVEL_COLORS[level] || "accent").shadow("md")
      .child(
        h_flex().items_center().justify_between()
          .child(text(title).font_weight("bold").text_color("ink").truncate())
          .child(button("x").on_click(() => closeOverlay(this.props.id)))
      )
      .when(Boolean(body), (el) => el.child(text(body).text_size(12).text_color("subtle")));
  }
}
