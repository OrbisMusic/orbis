use orbis_deck::{NativeSlot, SemanticColors};
use orbis_shell::{
    AnimClock, AnimProp, AnimSample, AnimSpec, EventSpec, GradientSpec, StyleSpec, UiNodeKind as K,
    UiNodeSpec, resolve_color, tree_has_live_motion,
};

fn s(v: &str) -> Option<String> {
    Some(v.to_string())
}

#[test]
fn round_trips_nested_ui_node_spec_and_all_17_kinds() {
    let all_kinds = [
        K::Div,
        K::HFlex,
        K::VFlex,
        K::Text {
            value: "Title".into(),
        },
        K::Svg {
            path: "play.svg".into(),
        },
        K::Image {
            path: "bg.png".into(),
            fit: s("cover"),
        },
        K::Input {
            state_id: "q".into(),
            placeholder: s("Filter"),
            value: None,
        },
        K::Button { label: s("Apply") },
        K::ScrollArea {
            handle_id: s("s1"),
            axis: None,
        },
        K::VirtualList {
            count: 500,
            item_height: 36.0,
            handle_id: None,
        },
        K::NativeSlot {
            slot: NativeSlot::Tracks,
        },
        K::VuMeter {
            label: s("Main"),
            style: None,
        },
        K::Spectrum { bins: Some(32) },
        K::Waveform {
            interactive: Some(true),
        },
        K::CoverArt {
            track_id: s("t1"),
            radius: Some(8.0),
        },
        K::PeqCanvas {
            interactive: Some(true),
        },
        K::ErrorCard {
            title: "Err".into(),
            detail: "line 4".into(),
        },
    ];
    let hover = StyleSpec {
        bg: s("hover"),
        opacity: Some(0.95),
        ..Default::default()
    };
    let gradient = GradientSpec {
        from: "#101014".into(),
        to: "#201b2e".into(),
        angle: Some(135.0),
    };
    let root = UiNodeSpec {
        id: s("root"),
        kind: K::VFlex,
        style: StyleSpec {
            w: Some(420.0),
            flex_1: Some(true),
            gap: Some(12.0),
            p: Some(16.0),
            bg: s("surface"),
            gradient: Some(gradient),
            border: Some(1.0),
            border_color: s("edge"),
            rounded: Some(12.0),
            text_size: Some(14.0),
            font_weight: s("600"),
            text_color: s("ink"),
            truncate: Some(true),
            overflow: s("hidden"),
            cursor: s("pointer"),
            hover: Some(Box::new(hover)),
            ..Default::default()
        },
        events: EventSpec {
            click: Some(1),
            mouse_down: Some(2),
            hover: Some(3),
            key_down: Some(4),
            scroll_wheel: Some(5),
            window_mouse_move: Some(6),
            window_mouse_up: Some(7),
            size_change: Some(8),
        },
        anims: vec![AnimSpec::Transition {
            prop: AnimProp::Opacity,
            duration_ms: 150,
        }],
        children: all_kinds.into_iter().map(UiNodeSpec::new).collect(),
    };
    let json = serde_json::to_string(&root).expect("serialize UiNodeSpec");
    let decoded: UiNodeSpec = serde_json::from_str(&json).expect("deserialize UiNodeSpec");
    assert_eq!(decoded, root);
    assert_eq!(decoded.children.len(), 17);
}

#[test]
fn deserializes_partial_json_and_rejects_missing_kind() {
    let raw =
        r#"{"kind":{"kind":"button"},"style":{"font_weight":700,"w":120},"events":{"click":42}}"#;
    let node: UiNodeSpec = serde_json::from_str(raw).expect("parse partial UiNodeSpec");
    assert_eq!(node.kind, K::Button { label: None });
    assert_eq!(node.style.font_weight.as_deref(), Some("700"));
    assert_eq!(node.style.w, Some(120.0));
    assert_eq!(node.events.click, Some(42));
    assert!(node.anims.is_empty() && node.children.is_empty());
    assert!(serde_json::from_str::<UiNodeSpec>("{}").is_err());
}

#[test]
fn resolves_semantic_color_tokens_and_literal_hex() {
    let dark = SemanticColors::default_dark();
    assert_eq!(resolve_color("surface", &dark), dark.surface);
    assert_eq!(resolve_color("$accent", &dark), dark.accent);
    assert_eq!(resolve_color("danger", &dark), dark.danger);
    assert_eq!(resolve_color("#ff3366", &dark), "#ff3366");
}

#[test]
fn anim_clock_samples_frames_spin_loop_and_transition_deterministically() {
    let sc = |prop, value| AnimSample::Scalar { prop, value };
    let frames = AnimSpec::Frames {
        frames: vec!["|".into(), "/".into(), "-".into(), "\\".into()],
        period_ms: 400,
    };
    for (ms, want) in [(0, "|"), (100, "/"), (250, "-"), (399, "\\"), (400, "|")] {
        assert_eq!(
            AnimClock::sample(&frames, ms),
            AnimSample::Frame(want.into())
        );
    }
    let spin = AnimSpec::Spin { period_ms: 1000 };
    for (ms, deg) in [(0, 0.0), (250, 90.0), (500, 180.0), (1000, 0.0)] {
        assert_eq!(AnimClock::sample(&spin, ms), AnimSample::RotationDeg(deg));
    }
    let pulse = AnimSpec::Loop {
        prop: AnimProp::Opacity,
        from: 0.2,
        to: 1.0,
        period_ms: 1000,
    };
    for (ms, val) in [(0, 0.2), (500, 1.0), (1000, 0.2)] {
        assert_eq!(AnimClock::sample(&pulse, ms), sc(AnimProp::Opacity, val));
    }
    let fade = AnimSpec::Transition {
        prop: AnimProp::Opacity,
        duration_ms: 200,
    };
    for (ms, val) in [(0, 0.0), (100, 0.5), (500, 1.0)] {
        assert_eq!(AnimClock::sample(&fade, ms), sc(AnimProp::Opacity, val));
    }
}

#[test]
fn anim_clock_handles_zero_periods_and_empty_frames() {
    let sc = |prop, value| AnimSample::Scalar { prop, value };
    let empty = AnimSpec::Frames {
        frames: vec![],
        period_ms: 100,
    };
    assert_eq!(
        AnimClock::sample(&empty, 50),
        AnimSample::Frame(String::new())
    );
    assert_eq!(
        AnimClock::sample(&AnimSpec::Spin { period_ms: 0 }, 50),
        AnimSample::RotationDeg(0.0)
    );
    let zero_loop = AnimSpec::Loop {
        prop: AnimProp::Left,
        from: 10.0,
        to: 20.0,
        period_ms: 0,
    };
    assert_eq!(AnimClock::sample(&zero_loop, 50), sc(AnimProp::Left, 10.0));
    let zero_fade = AnimSpec::Transition {
        prop: AnimProp::Width,
        duration_ms: 0,
    };
    assert_eq!(AnimClock::sample(&zero_fade, 5), sc(AnimProp::Width, 1.0));
}

#[test]
fn tree_has_live_motion_distinguishes_static_vs_animated_or_meter_trees() {
    let wrap = |children| UiNodeSpec {
        kind: K::VFlex,
        children,
        ..Default::default()
    };
    let static_tree = wrap(vec![
        UiNodeSpec::new(K::Div),
        UiNodeSpec::new(K::Text {
            value: "Static".into(),
        }),
        UiNodeSpec::new(K::CoverArt {
            track_id: s("t1"),
            radius: Some(6.0),
        }),
    ]);
    assert!(!tree_has_live_motion(&static_tree));

    let spin_node = UiNodeSpec {
        anims: vec![AnimSpec::Spin { period_ms: 1000 }],
        ..UiNodeSpec::new(K::Svg {
            path: "spinner.svg".into(),
        })
    };
    assert!(tree_has_live_motion(&wrap(vec![spin_node])));

    for viz in [
        K::VuMeter {
            label: None,
            style: None,
        },
        K::Spectrum { bins: Some(16) },
        K::Waveform { interactive: None },
    ] {
        assert!(tree_has_live_motion(&wrap(vec![UiNodeSpec::new(viz)])));
    }
}
