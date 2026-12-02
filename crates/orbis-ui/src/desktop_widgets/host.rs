//! Root view of one widget window: renders a widget from the shared `OrbisApp`.
//! Right-click flips the card to its settings side (size, skin, options, remove).

use super::kinds::{self, WidgetCtx, widget_wants_frame};
use super::model::{WidgetKind, WidgetSize, WidgetSkin, resolve_skin};
use super::skin::{card, ink};
use super::window_ctl;
use crate::i18n::t;
use crate::state::OrbisApp;
use gpui::prelude::FluentBuilder;
use gpui::{
    Animation, AnimationExt, AnyElement, App, Context, Entity, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement, Render, Rgba,
    StatefulInteractiveElement, Styled, Window, div, px, rgb, rgba,
};
use std::time::Duration;

const MIN_REPAINT: Duration = Duration::from_millis(100);

pub struct WidgetHost {
    pub app: Entity<OrbisApp>,
    pub id: String,
    pub hovered: bool,
    pub flipped: bool,
    vu_db: [f32; 2],
    last_frame: Option<std::time::Instant>,
    repaint_queued: bool,
}

impl WidgetHost {
    pub fn new(app: Entity<OrbisApp>, id: String, cx: &mut Context<Self>) -> Self {
        // OrbisApp notifies every frame while the main window animates; repaint state-driven widgets at
        // most every MIN_REPAINT (meter widgets drive their own frames via request_animation_frame).
        cx.observe(&app, |this, _, cx| {
            if this.repaint_queued {
                return;
            }
            let since = this.last_frame.map_or(MIN_REPAINT, |t| t.elapsed());
            if since >= MIN_REPAINT {
                cx.notify();
                return;
            }
            this.repaint_queued = true;
            let wait = MIN_REPAINT - since;
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(wait).await;
                let _ = this.update(cx, |this, cx| {
                    this.repaint_queued = false;
                    cx.notify();
                });
            })
            .detach();
        })
        .detach();
        Self { app, id, hovered: false, flipped: false, vu_db: [-60.0; 2], last_frame: None, repaint_queued: false }
    }
}

impl Render for WidgetHost {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let on_hover = cx.listener(|this, h: &bool, _, cx| {
            this.hovered = *h;
            cx.notify();
        });
        let on_flip = cx.listener(|this, _, _, cx| {
            this.flipped = !this.flipped;
            cx.notify();
        });
        let unflip = cx.listener(|this, _, _, cx| {
            this.flipped = false;
            cx.notify();
        });
        let handle = self.app.clone();
        let app = self.app.read(cx);
        let Some(spec) = app.desktop_widgets.spec(&self.id).cloned() else { return div().into_any_element() };
        let light = app.session.color_mode.is_light();
        let p = app.shell_palette();
        let theme_skin = app.shell.workspace.theme.widgets_skin.as_deref().and_then(WidgetSkin::from_slug);
        let skin = resolve_skin(spec.skin, app.desktop_widgets.file.skin, theme_skin);
        let editing = app.desktop_widgets.edit.is_some();
        let playing = app.is_playing();
        let glow = app.current_track().map(|tr| rgb(crate::cover::cover_palette(&tr.id).0));
        let meter = app.audio.meter_snapshot();
        let now = std::time::Instant::now();
        let dt = self.last_frame.map_or(0.0, |t| now.duration_since(t).as_secs_f32()).min(0.1);
        self.last_frame = Some(now);
        // VU ballistics: ~300ms integration toward the current level.
        let k = 1.0 - (-dt / 0.3).exp();
        for c in 0..2 {
            self.vu_db[c] += (meter.rms_db[c].max(-60.0) - self.vu_db[c]) * if dt == 0.0 { 1.0 } else { k };
        }
        let vp = window.viewport_size();
        let ctx = WidgetCtx {
            app,
            handle: handle.clone(),
            spec: &spec,
            skin,
            p,
            ink: ink(skin, &p, light),
            light,
            meter,
            vu_db: self.vu_db,
            hovered: self.hovered && !editing,
            w: f32::from(vp.width),
            h: f32::from(vp.height),
        };
        let body = if self.flipped { render_back(&ctx, unflip) } else { kinds::render(&ctx) };
        if widget_wants_frame(spec.kind, playing, window_ctl::is_occluded(window), false) {
            window.request_animation_frame();
        }
        let surface = card(skin, light, glow.filter(|_| skin == WidgetSkin::Glass), self.hovered, body);
        let root = div().id("widget-root").size_full().relative().on_hover(on_hover).on_mouse_down(MouseButton::Right, on_flip).child(surface);
        if editing {
            // Drag this widget: positions are converted to display-local points via its grid cell.
            let display = app.desktop_widgets.placed().iter().find(|(_, s)| s.id == spec.id).map(|(d, _)| d.clone()).unwrap_or_default();
            let (ox, oy, _, _) = super::grid::cell_rect(spec.col, spec.row, spec.size);
            let origin = (ox, oy + super::grid::TOP_INSET);
            let dragging_me = app
                .desktop_widgets
                .edit
                .as_ref()
                .and_then(|e| e.drag.as_ref())
                .is_some_and(|d| d.source == super::edit_mode::DragSource::Existing(spec.id.clone()));
            let (h_down, h_move, h_up, h_rm) = (handle.clone(), handle.clone(), handle.clone(), handle.clone());
            let (id_down, id_rm, size) = (spec.id.clone(), spec.id.clone(), spec.size);
            let root = root
                .when(dragging_me, |el| el.opacity(0.3))
                .on_mouse_down(MouseButton::Left, move |ev: &gpui::MouseDownEvent, _, cx| {
                    let (lx, ly) = (f32::from(ev.position.x), f32::from(ev.position.y));
                    let src = super::edit_mode::DragSource::Existing(id_down.clone());
                    let disp = display.clone();
                    h_down.update(cx, |a, cx| {
                        a.begin_widget_drag(src, disp, size, (lx, ly), (origin.0 + lx, origin.1 + ly));
                        cx.notify();
                    });
                })
                // Quick press-release lands before the drag listeners below exist; finishing twice is a no-op.
                .on_mouse_up(MouseButton::Left, {
                    let h_up = h_up.clone();
                    move |_, _, cx| {
                        h_up.update(cx, |a, cx| {
                            a.finish_widget_drag();
                            a.flush_widget_sync(cx);
                            cx.notify();
                        })
                    }
                })
                // AppKit keeps sending drag events to this window after the pointer leaves it, but div
                // listeners are hover-gated, so track the drag with window-level listeners instead.
                .when(dragging_me, |el| {
                    el.child(
                        gpui::canvas(
                            |_, _, _| {},
                            move |_, _, window, _| {
                                let h_move = h_move.clone();
                                window.on_mouse_event(move |ev: &gpui::MouseMoveEvent, phase, _, cx| {
                                    if phase == gpui::DispatchPhase::Bubble && ev.pressed_button == Some(MouseButton::Left) {
                                        let p = (origin.0 + f32::from(ev.position.x), origin.1 + f32::from(ev.position.y));
                                        h_move.update(cx, |a, cx| {
                                            a.move_widget_drag(p);
                                            cx.notify();
                                        });
                                    }
                                });
                                let h_up = h_up.clone();
                                window.on_mouse_event(move |ev: &gpui::MouseUpEvent, phase, _, cx| {
                                    if phase == gpui::DispatchPhase::Bubble && ev.button == MouseButton::Left {
                                        h_up.update(cx, |a, cx| {
                                            a.finish_widget_drag();
                                            a.flush_widget_sync(cx);
                                            cx.notify();
                                        });
                                    }
                                });
                            },
                        )
                        .absolute()
                        .size_full(),
                    )
                })
                .child(
                    div()
                        .id("widget-remove")
                        .absolute()
                        .top(px(6.0))
                        .left(px(6.0))
                        .size(px(22.0))
                        .rounded(px(11.0))
                        .bg(rgb(0x3a3a3c))
                        .border_1()
                        .border_color(rgba(0xffffff40))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .text_color(rgb(0xffffff))
                        .text_size(px(15.0))
                        .font_weight(FontWeight::BOLD)
                        .child("−")
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(move |_, _, cx| {
                            h_rm.update(cx, |a, cx| {
                                a.desktop_widgets.remove(&id_rm);
                                a.sync_desktop_widgets(cx);
                                cx.notify();
                            });
                        }),
                );
            // Edit mode: gentle wiggle so the layout reads as rearrangeable.
            root.with_animation("wiggle", Animation::new(Duration::from_millis(260)).repeat(), |el, t| {
                let a = (t * std::f32::consts::TAU).sin();
                el.ml(px(a * 0.8)).mt(px(-a * 0.5))
            })
            .into_any_element()
        } else {
            root.into_any_element()
        }
    }
}

fn chip(id: impl Into<gpui::ElementId>, label: &str, on: bool, ctx: &WidgetCtx, act: impl Fn(&mut OrbisApp) + 'static) -> AnyElement {
    let k = ctx.ink;
    div()
        .id(id.into())
        .px(px(8.0))
        .py(px(3.0))
        .rounded(px(999.0))
        .text_size(px(10.5))
        .font_weight(FontWeight::MEDIUM)
        .bg(if on { k.ink } else { k.track })
        .text_color(if on { Rgba { a: 1.0, ..invert(k.ink) } } else { k.ink })
        .cursor_pointer()
        .on_click(ctx.act(act))
        .child(label.to_string())
        .into_any_element()
}

fn invert(c: Rgba) -> Rgba {
    if c.r + c.g + c.b > 1.5 { rgb(0x111114) } else { rgb(0xffffff) }
}

fn row(label: &str, ctx: &WidgetCtx, chips: Vec<AnyElement>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(div().text_size(px(9.5)).text_color(ctx.ink.subtle).child(label.to_string()))
        .child(div().flex().flex_wrap().gap(px(4.0)).children(chips))
        .into_any_element()
}

/// Settings side of the card.
fn render_back(ctx: &WidgetCtx, unflip: impl Fn(&gpui::MouseDownEvent, &mut Window, &mut App) + 'static) -> AnyElement {
    let loc = ctx.app.session.locale;
    let id = ctx.spec.id.clone();
    let set = move |f: fn(&mut super::model::WidgetSpec, &str), v: &'static str| {
        let id = id.clone();
        move |app: &mut OrbisApp| {
            app.desktop_widgets.update(&id, |s| f(s, v));
            app.request_widget_sync();
        }
    };
    let size_chips = [(WidgetSize::S, "S"), (WidgetSize::M, "M"), (WidgetSize::L, "L")]
        .into_iter()
        .map(|(sz, l)| {
            let id = ctx.spec.id.clone();
            chip(gpui::SharedString::from(format!("sz-{l}")), l, ctx.spec.size == sz, ctx, move |app| {
                app.resize_widget(&id, sz);
            })
        })
        .collect();
    let skin_chips = [("auto", "widgets.skin_auto"), ("glass", "widgets.skin_glass"), ("analog", "widgets.skin_analog"), ("neon", "widgets.skin_neon")]
        .into_iter()
        .map(|(slug, key)| {
            let on = ctx.spec.skin.map_or(slug == "auto", |s| WidgetSkin::from_slug(slug) == Some(s));
            chip(gpui::SharedString::from(format!("sk-{slug}")), t(loc, key), on, ctx, set(|s, v| s.skin = WidgetSkin::from_slug(v), slug))
        })
        .collect();
    let opt_row = match ctx.spec.kind {
        WidgetKind::Spectrum => Some(("mode", [("spectrum", "widgets.mode_spectrum"), ("waveform", "widgets.mode_waveform")], "spectrum")),
        WidgetKind::AlbumWall => Some(("source", [("recent", "widgets.source_recent"), ("favorites", "widgets.source_favorites")], "recent")),
        _ => None,
    };
    let opt_el = opt_row.map(|(key, vals, dflt)| {
        let cur = ctx.opt(key).unwrap_or(dflt).to_string();
        let chips = vals
            .into_iter()
            .map(|(v, k)| {
                let id = ctx.spec.id.clone();
                chip(gpui::SharedString::from(format!("op-{v}")), t(loc, k), cur == v, ctx, move |app| {
                    app.desktop_widgets.update(&id, |s| {
                        s.opts.insert(key.to_string(), v.to_string());
                    });
                })
            })
            .collect();
        row(t(loc, "widgets.option"), ctx, chips)
    });
    let rid = ctx.spec.id.clone();
    div()
        .id("widget-back")
        .size_full()
        .p(px(12.0))
        .flex()
        .flex_col()
        .gap(px(8.0))
        .text_color(ctx.ink.ink)
        .on_mouse_down(MouseButton::Right, unflip)
        .child(div().text_size(px(12.0)).font_weight(FontWeight::SEMIBOLD).child(t(loc, super::gallery::kind_label_key(ctx.spec.kind))))
        .child(row(t(loc, "widgets.size"), ctx, size_chips))
        .child(row(t(loc, "widgets.skin"), ctx, skin_chips))
        .children(opt_el)
        .child(div().flex().gap(px(6.0)).mt_auto().child(chip("edit", t(loc, "widgets.edit"), false, ctx, |app| app.enter_widget_edit())).child(chip(
            "remove",
            t(loc, "widgets.remove"),
            false,
            ctx,
            move |app| {
                app.desktop_widgets.remove(&rid);
                app.request_widget_sync();
            },
        )))
        .into_any_element()
}
