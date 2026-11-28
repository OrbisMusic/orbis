use orbis_deck::{ModManifest, NativeSlot};
use orbis_shell::{
    AnimProp, AnimSpec, ModActionRequest, ModVmInstance, OrbisHostSnapshot, UiNodeKind,
};
use serde_json::json;
use std::fs;
use std::sync::atomic::{AtomicU64, Ordering};

static SEQ: AtomicU64 = AtomicU64::new(0);

#[test]
fn orbis_ui_dsl_emits_all_primitives_styles_anims_and_events() {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let mod_dir = std::env::temp_dir().join(format!("orbis-dsl-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&mod_dir);
    fs::create_dir_all(&mod_dir).unwrap();
    fs::write(
        mod_dir.join("main.js"),
        r##"
import { View, div, h_flex, v_flex, text, svg, image, input, button, scroll_area, virtual_list, native, vu_meter, spectrum, waveform, cover_art, peq_canvas, InputState, ScrollHandle } from "orbis-ui";
export default class DslMod extends View {
  init() {
    this.inputState = new InputState("init", "Search");
    this.scroll = new ScrollHandle();
    this.hovered = false;
  }
  render() {
    this.scroll.scrollTo(40);
    return v_flex().id("root").flex().flex_1().p(12).gap(8).bg("surface")
      .bg_gradient("#111", "#222", 90).border(1).border_color("edge").rounded(8).shadow("sm")
      .hover(e => e.bg("hover").opacity(0.9))
      .when(this.hovered, e => e.border(2))
      .on_hover((h, cx) => { this.hovered = h; cx.notify(); })
      .on_key_down(() => {})
      .on_mouse_down(() => {})
      .on_scroll_wheel(() => {})
      .on_window_mouse_move(() => {})
      .on_window_mouse_up(() => {})
      .on_size_change(() => {})
      .children([
        h_flex().items_center().justify_between().child(div().frames(["a", "b"], 200).spin(1000).loop_anim("w", { from: 10, to: 20, period: 500 }).transition({ prop: "h", duration: 120 })),
        text("hello").text_size(14).font_weight(600).font_mono().truncate(),
        svg("play.svg"),
        image("bg.png", "cover"),
        input(this.inputState),
        button("Go").cursor_pointer().on_click(() => {}),
        scroll_area(this.scroll).child(virtual_list(2, 32, i => text(`row:${i}`))),
        native("tracks"),
        vu_meter({ color: "#ff8800", label: "Main", height: 42 }),
        spectrum({ bins: 32, color: "#00ffcc", height: 48 }),
        waveform({ interactive: true, color: "#aabbcc" }),
        cover_art("t1", { size: 48, radius: 6 }),
        peq_canvas({ interactive: true, height: 120 }),
      ]);
  }
}
"##,
    ).unwrap();

    let snap = OrbisHostSnapshot::default();
    let manifest = ModManifest {
        name: "dsl-full".into(),
        ..Default::default()
    };
    let mut vm = ModVmInstance::mount(&mod_dir, manifest, json!({}), false, &snap);
    assert!(!vm.is_tripped(), "{:?}", vm.error_message());

    let tree = vm.render_if_dirty(&snap).clone();
    assert!(!vm.is_tripped(), "{:?}", vm.error_message());
    assert_eq!(tree.id.as_deref(), Some("root"));
    assert_eq!(tree.kind, UiNodeKind::VFlex);
    assert!(tree.events.hover.is_some() && tree.events.key_down.is_some());
    assert!(tree.events.mouse_down.is_some() && tree.events.scroll_wheel.is_some());
    assert!(tree.events.window_mouse_move.is_some() && tree.events.window_mouse_up.is_some());
    assert!(tree.events.size_change.is_some());

    let anims = &tree.children[0].children[0].anims;
    assert_eq!(
        anims[2],
        AnimSpec::Loop {
            prop: AnimProp::Width,
            from: 10.0,
            to: 20.0,
            period_ms: 500
        }
    );
    assert_eq!(
        anims[3],
        AnimSpec::Transition {
            prop: AnimProp::Height,
            duration_ms: 120
        }
    );
    assert_eq!(tree.children[6].children[0].children.len(), 2);
    assert_eq!(
        tree.children[7].kind,
        UiNodeKind::NativeSlot {
            slot: NativeSlot::Tracks
        }
    );
    assert_eq!(
        tree.children[8].style.text_color.as_deref(),
        Some("#ff8800")
    );
    assert_eq!(tree.children[8].style.h, Some(42.0));
    assert_eq!(
        tree.children[9].style.text_color.as_deref(),
        Some("#00ffcc")
    );
    assert_eq!(
        tree.children[10].style.text_color.as_deref(),
        Some("#aabbcc")
    );
    assert_eq!(tree.children[11].style.w, Some(48.0));

    let hover_id = tree.events.hover.unwrap();
    let _ = vm.dispatch_event(hover_id, json!(true));
    let updated = vm.render_if_dirty(&snap);
    assert_eq!(updated.style.border, Some(2.0));

    vm.shutdown();
    let _ = fs::remove_dir_all(&mod_dir);
}

#[test]
fn missing_render_or_syntax_error_produces_error_card() {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let mod_dir = std::env::temp_dir().join(format!("orbis-bad-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&mod_dir);
    fs::create_dir_all(&mod_dir).unwrap();
    fs::write(
        mod_dir.join("main.js"),
        "import { View } from 'orbis-ui'; export default class Bad extends View {}",
    )
    .unwrap();
    let snap = OrbisHostSnapshot::default();
    let manifest = ModManifest {
        name: "bad".into(),
        ..Default::default()
    };
    let mut vm = ModVmInstance::mount(&mod_dir, manifest, json!({}), false, &snap);
    assert!(vm.is_tripped());
    assert!(matches!(
        vm.render_if_dirty(&snap).kind,
        UiNodeKind::ErrorCard { .. }
    ));
    vm.shutdown();
    let _ = fs::remove_dir_all(&mod_dir);
}

#[test]
fn event_handler_infinite_loop_trips_into_error_card() {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let mod_dir = std::env::temp_dir().join(format!("orbis-evspin-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&mod_dir);
    fs::create_dir_all(&mod_dir).unwrap();
    fs::write(
        mod_dir.join("main.js"),
        "import { View, button } from 'orbis-ui'; export default class E extends View { render() { return button('x').on_click(() => { while (true) {} }); } }",
    )
    .unwrap();
    let snap = OrbisHostSnapshot::default();
    let manifest = ModManifest {
        name: "ev-spin".into(),
        ..Default::default()
    };
    let mut vm = ModVmInstance::mount(&mod_dir, manifest, json!({}), false, &snap);
    let click_id = vm.render_if_dirty(&snap).events.click.unwrap();
    assert!(
        vm.dispatch_event(click_id, json!({}))
            .contains(&ModActionRequest::NotifyRedraw)
    );
    assert!(
        vm.is_tripped() && matches!(vm.render_if_dirty(&snap).kind, UiNodeKind::ErrorCard { .. })
    );
    vm.shutdown();
    let _ = fs::remove_dir_all(&mod_dir);
}
