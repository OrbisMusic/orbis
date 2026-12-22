//! What lets a mod draw anything and stay cheap: canvases, lists that make only the rows on screen, renders only for
//! what was read, and the whole library a page at a time.
#![allow(clippy::unwrap_used)]

use orbis_control::TokioRuntimeHost;
use orbis_deck::{ModManifest, OrbisHome};
use orbis_shell::{
    AsyncIoBackend, CanvasOp, CapabilityEnforcer, Ink, LibraryReader, ModVmInstance, ModVmServices, Num, OrbisHostSnapshot, ScrollTo, SpectrumLook, UiNodeKind,
    UiNodeSpec,
};
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn mount(tag: &str, js: &str, services: ModVmServices) -> (PathBuf, ModVmInstance) {
    let dir = std::env::temp_dir().join(format!("orbis-canvas-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("main.js"), js).unwrap();
    let manifest = ModManifest { name: tag.into(), ..Default::default() };
    let vm = ModVmInstance::mount_with_services(&dir, manifest, json!({}), false, &OrbisHostSnapshot::default(), services).unwrap();
    (dir, vm)
}

fn render(vm: &mut ModVmInstance, snap: &OrbisHostSnapshot) -> UiNodeSpec {
    let tree = vm.render_if_dirty(snap).clone();
    assert!(!vm.is_tripped(), "{:?}", vm.error_message());
    tree
}

fn words(node: &UiNodeSpec) -> &str {
    if let UiNodeKind::Text { value } = &node.kind { value } else { panic!("{:?}", node.kind) }
}

#[test]
fn a_canvas_says_what_to_draw() {
    let js = r##"import { View, canvas, live } from "orbis-ui";
        export default class C extends View { render() {
            return canvas(200, 100, (g) => g
                .rect(0, 0, 200, 100, { fill: { from: "#000", to: "accent", angle: 90 }, r: 8 })
                .circle(50, 50, live.level({ source: "band", band: 0, of: 8, from: 10, to: 40 }), "accent")
                .group({ x: 100, y: 50, rotate: live.turn(4000) }, (g) => g.line(0, 0, 0, -30, { stroke: "ink", width: 2, round: true }))
                .text("Side A", 100, 90, { size: 14, align: "center" })
                .spectrum(0, 0, 200, 40, { bars: 500, look: "mirror", fill: "accent" })
            ).w("50%").tooltip("A tape"); } }"##;
    let (dir, mut vm) = mount("draw", js, ModVmServices::default());
    let tree = render(&mut vm, &OrbisHostSnapshot::default());
    let UiNodeKind::Canvas { ops } = &tree.kind else { panic!("{:?}", tree.kind) };
    assert!(matches!(&ops[0], CanvasOp::Rect { r: Num::Fixed(r), paint, .. } if *r == 8.0 && matches!(paint.fill, Some(Ink::Gradient(_)))));
    assert!(matches!(&ops[1], CanvasOp::Circle { r: Num::Live(_), .. }));
    assert!(matches!(&ops[2], CanvasOp::Group { rotate: Num::Live(_), ops, .. } if ops.len() == 1));
    assert!(matches!(&ops[3], CanvasOp::Text { value, .. } if value == "Side A"));
    assert!(matches!(&ops[4], CanvasOp::Spectrum { bars: 128, look: SpectrumLook::Mirror, .. }));
    assert_eq!((tree.style.percent.as_ref().and_then(|p| p.w), tree.style.h), (Some(50.0), Some(100.0)));
    assert_eq!(tree.events.tip.as_deref(), Some("A tape"));
    vm.shutdown();
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn a_long_list_makes_only_the_rows_it_is_asked_for() {
    let js = r#"import { View, virtual_list, text, ScrollHandle } from "orbis-ui";
        export default class L extends View {
            init() { this.scroll = new ScrollHandle(); this.scroll.scrollTo(320); }
            render() { return virtual_list(1000000, 32, (i) => text(`row ${i}`).on_click(() => {}), this.scroll); } }"#;
    let (dir, mut vm) = mount("list", js, ModVmServices::default());
    let snap = OrbisHostSnapshot::default();
    let tree = render(&mut vm, &snap);
    assert!(matches!(tree.kind, UiNodeKind::VirtualList { count: 1_000_000, first: 0, scroll_to: Some(ScrollTo { n: 1, to }), .. } if to == 320.0));
    assert_eq!(tree.children.len(), 40);
    let _ = vm.dispatch_event(tree.events.range.unwrap(), json!({ "first": 500_000, "last": 500_060 }));
    let far = render(&mut vm, &snap);
    assert!(matches!(far.kind, UiNodeKind::VirtualList { first: 500_000, .. }));
    assert_eq!((far.children.len(), words(&far.children[0]), far.events.range), (60, "row 500000", tree.events.range));
    vm.shutdown();
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn a_mod_renders_again_only_for_what_it_read() {
    let js = r#"import { View, text } from "orbis-ui"; import { currentTrack } from "orbis";
        export default class T extends View { render() { this.n = (this.n || 0) + 1; return text(`${this.n} ${currentTrack()?.title}`); } }"#;
    let (dir, mut vm) = mount("parts", js, ModVmServices::default());
    let mut snap = OrbisHostSnapshot { revision: 1, current_track: Some(json!({ "title": "So What" })), ..Default::default() };
    assert_eq!(words(&render(&mut vm, &snap)), "1 So What");
    snap.revision = 2;
    snap.playback = json!({ "elapsed": 1.0 });
    assert_eq!(words(&render(&mut vm, &snap)), "1 So What", "the clock is not shown");
    snap.revision = 3;
    snap.current_track = Some(json!({ "title": "Blue in Green" }));
    assert_eq!(words(&render(&mut vm, &snap)), "2 Blue in Green");
    vm.shutdown();
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn a_mod_reads_the_whole_library() {
    let js = r#"import { View, text } from "orbis-ui"; import { library } from "orbis";
        export default class B extends View {
            init(_, cx) { cx.spawn(async () => { const { total, rows } = await library({ of: "albums", offset: 200 }); this.t = `${total} ${rows[0].title}`; cx.notify(); }); }
            render() { return text(this.t ?? "..."); } }"#;
    let root = std::env::temp_dir().join(format!("orbis-canvas-home-{}", std::process::id()));
    let home = OrbisHome::open(root.clone()).unwrap();
    let rt = TokioRuntimeHost::start().unwrap();
    let io = AsyncIoBackend::new(&rt, Arc::new(CapabilityEnforcer::new(home.clone())));
    let library = LibraryReader::new(|query: Value| async move { Ok(json!({ "total": 5000, "rows": [{ "title": format!("album {}", query["offset"]) }] })) });
    let services = ModVmServices { home: Some(home), io: Some(io), library: Some(library), ..Default::default() };
    let (dir, mut vm) = mount("library", js, services);
    let snap = OrbisHostSnapshot::default();
    let since = Instant::now();
    while words(&render(&mut vm, &snap)) == "..." && since.elapsed() < Duration::from_secs(5) {
        let _ = vm.poll_async();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(words(&render(&mut vm, &snap)), "5000 album 200");
    vm.shutdown();
    let _ = fs::remove_dir_all(dir);
    let _ = fs::remove_dir_all(root);
}
