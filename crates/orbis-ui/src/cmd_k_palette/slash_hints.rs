use crate::region_views::Dirty;
use crate::render_counters::LayerKind;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, SharedString, StatefulInteractiveElement, Styled, div};

struct SlashHint {
    cmd: &'static str,
    needs_arg: bool,
    desc: &'static str,
}

const SLASH_HINTS: &[SlashHint] = &[
    SlashHint { cmd: "/lang", needs_arg: false, desc: "Cycle interface language" },
    SlashHint { cmd: "/mode", needs_arg: false, desc: "Toggle dark / light mode" },
    SlashHint { cmd: "/theme", needs_arg: false, desc: "Open Themes & Mods settings" },
    SlashHint { cmd: "/theme ", needs_arg: true, desc: "Switch theme by ID (/theme <id>)" },
    SlashHint { cmd: "/settings", needs_arg: false, desc: "Open Settings" },
    SlashHint { cmd: "/ai", needs_arg: false, desc: "Open AI Engine settings" },
    SlashHint { cmd: "/mini", needs_arg: false, desc: "Toggle Mini Player" },
    SlashHint { cmd: "/widgets", needs_arg: false, desc: "Toggle desktop widget edit mode" },
    SlashHint { cmd: "/lens", needs_arg: false, desc: "Open Facet Lens" },
    SlashHint { cmd: "/orbit", needs_arg: false, desc: "Start Orbit Radio from current track" },
    SlashHint { cmd: "/play", needs_arg: false, desc: "Resume playback" },
    SlashHint { cmd: "/pause", needs_arg: false, desc: "Pause playback" },
    SlashHint { cmd: "/next", needs_arg: false, desc: "Skip to next track" },
    SlashHint { cmd: "/prev", needs_arg: false, desc: "Go to previous track" },
    SlashHint { cmd: "/vol ", needs_arg: true, desc: "Set volume (/vol <0-100>)" },
    SlashHint { cmd: "/mute", needs_arg: false, desc: "Mute audio" },
    SlashHint { cmd: "/unmute", needs_arg: false, desc: "Unmute audio" },
    SlashHint { cmd: "/seek ", needs_arg: true, desc: "Seek to position (/seek <seconds>)" },
    SlashHint { cmd: "/peq ", needs_arg: true, desc: "Apply PEQ preset (warm, ref, off)" },
    SlashHint { cmd: "/albums", needs_arg: false, desc: "Browse Albums" },
    SlashHint { cmd: "/artists", needs_arg: false, desc: "Browse Artists" },
    SlashHint { cmd: "/tracks", needs_arg: false, desc: "Browse Tracks" },
    SlashHint { cmd: "/genres", needs_arg: false, desc: "Browse Genres" },
    SlashHint { cmd: "/favorites", needs_arg: false, desc: "Open Favorites" },
    SlashHint { cmd: "/history", needs_arg: false, desc: "Open Play History" },
    SlashHint { cmd: "/queue", needs_arg: false, desc: "Open Queue" },
    SlashHint { cmd: "/search", needs_arg: false, desc: "Open Full Search" },
    SlashHint { cmd: "/import", needs_arg: false, desc: "Import music folders" },
    SlashHint { cmd: "/remote", needs_arg: false, desc: "Open Remote Pairing" },
    SlashHint { cmd: "/deck ", needs_arg: true, desc: "Switch deck or reset (/deck <id>)" },
];

pub(super) fn render_slash_suggestions(q: &str, p: Palette, cx: &mut Context<'_, OrbisApp>) -> Vec<AnyElement> {
    let head = q.split_whitespace().next().unwrap_or(q);
    let needle = head.strip_prefix('/').unwrap_or(head);

    let mut matches: Vec<&SlashHint> = if needle.is_empty() {
        SLASH_HINTS.iter().collect()
    } else {
        let mut prefix: Vec<&SlashHint> = SLASH_HINTS.iter().filter(|h| h.cmd.starts_with(head)).collect();
        let rest: Vec<&SlashHint> =
            SLASH_HINTS.iter().filter(|h| !h.cmd.starts_with(head) && (h.cmd.contains(needle) || h.desc.to_lowercase().contains(needle))).collect();
        prefix.extend(rest);
        prefix
    };
    matches.truncate(8);

    matches
        .into_iter()
        .enumerate()
        .map(|(i, hint)| {
            let cmd = hint.cmd;
            let needs_arg = hint.needs_arg;
            div()
                .id(SharedString::from(format!("cmdk-slash-{i}")))
                .w_full()
                .px(p.px(10.0))
                .py(p.px(8.0))
                .border_b(p.bw())
                .border_color(p.row_border)
                .flex()
                .items_center()
                .justify_between()
                .gap(p.px(12.0))
                .cursor_pointer()
                .hover(|s| s.bg(Rgba { a: 0.08, ..p.accent }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(p.px(10.0))
                        .min_w(p.px(0.0))
                        .child(
                            div()
                                .px(p.px(7.0))
                                .py(p.px(2.0))
                                .rounded(p.r(6.0))
                                .bg(p.badge_bg)
                                .border(p.bw())
                                .border_color(p.badge_border)
                                .text_size(p.text(12.2))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.accent)
                                .child(cmd.trim_end()),
                        )
                        .child(div().text_size(p.text(12.4)).text_color(p.muted).truncate().child(hint.desc)),
                )
                .child(div().text_size(p.text(10.8)).text_color(p.subtle).child(if needs_arg { "Click" } else { "Enter" }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if needs_arg {
                        this.input_text = cmd.to_string();
                        this.invalidate(Dirty::Layer(LayerKind::Modal), cx);
                    } else {
                        this.run_slash_or_action(cmd, cx);
                        this.invalidate_each(Dirty::modal(), cx);
                    }
                }))
                .into_any_element()
        })
        .collect()
}
