use super::*;
use gpui::{Keystroke, Modifiers};

fn ev(key: &str, mods: Modifiers) -> KeyDownEvent {
    let plain = !mods.platform && !mods.control && !mods.alt;
    KeyDownEvent {
        keystroke: Keystroke { modifiers: mods, key: key.into(), key_char: (plain && key.chars().count() == 1).then(|| key.into()) },
        is_held: false,
    }
}
fn cmd() -> Modifiers {
    Modifiers { platform: true, ..Default::default() }
}
fn shift() -> Modifiers {
    Modifiers { shift: true, ..Default::default() }
}
fn none() -> Modifiers {
    Modifiers::default()
}

#[test]
fn caret_selection_clipboard_and_ime_on_one_field() {
    sync_field(None); // no IME handler: typed keys insert directly
    let mut clip: Option<String> = None;
    let mut k = |b: &mut String, key: &str, m: Modifiers| {
        let pasted = clip.clone();
        let (_, out) = edit(b, &ev(key, m), || pasted);
        if out.is_some() {
            clip = out;
        }
    };
    let mut b = String::from("hello");

    k(&mut b, "left", none());
    k(&mut b, "left", none());
    k(&mut b, "X", none());
    assert_eq!(b, "helXlo");
    k(&mut b, "backspace", none());

    // Shift+← selects; typing replaces the selection.
    k(&mut b, "left", shift());
    k(&mut b, "left", shift());
    k(&mut b, "Z", none());
    assert_eq!(b, "hZlo");

    // Cmd+A, copy, type replaces, paste inserts at the caret.
    k(&mut b, "a", cmd());
    k(&mut b, "c", cmd());
    k(&mut b, "q", none());
    k(&mut b, "v", cmd());
    assert_eq!(b, "qhZlo");

    // Cmd+Backspace deletes to the line start.
    k(&mut b, "backspace", cmd());
    assert_eq!(b, "");

    // IME: Vietnamese Telex composition then commit at the caret.
    let mut v = String::from("xin ");
    k(&mut v, "end", none());
    ime_replace(&mut v, None, "chà", true);
    ime_replace(&mut v, None, "chào", true);
    assert_eq!(v, "xin chào");
    assert!(ime_marked(&v).is_some());
    ime_replace(&mut v, None, "chào", false);
    assert_eq!(v, "xin chào");
    assert!(ime_marked(&v).is_none());
    k(&mut v, "left", none());
    k(&mut v, "backspace", none());
    assert_eq!(v, "xin cho");
}
