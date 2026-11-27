use crate::assets::icon_svg;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Bounds, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, canvas, div, fill, point, px, rgb, size,
};
use orbis_remote::build_qr_matrix;

/// Native GPUI QR + 6-Digit PIN Remote Pairing Modal (Touch PWA & Mac-to-Mac `orbis --connect`).
pub fn render_remote_pair_body(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> (String, AnyElement) {
    let pin = app.remote_auth.current_pin();
    let host = &app.remote_bridge.listen_host;
    let live_port = app.remote_bridge.listen_port;
    let port = live_port.unwrap_or(app.remote_port);
    let pair_url = format!("https://{host}:{port}/#pin={pin}");
    let qr = live_port.and_then(|_| build_qr_matrix(&pair_url));
    let devices = app.remote_auth.list_devices();
    let status_line = if let Some(err) = app.remote_bridge.server_error.as_deref() {
        err.to_string()
    } else if let Some(p_num) = live_port {
        format!("Listening · https://{host}:{p_num} · mDNS _orbis-remote._tcp.local.")
    } else {
        "Starting HTTPS/WSS Remote Server...".into()
    };

    let qr_box = div()
        .size(px(156.0)).p(px(10.0)).rounded(px(12.0)).bg(rgb(0xffffff)).flex_shrink_0()
        .child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    let Some((grid_w, ref cells)) = qr else { return };
                    let side = f32::from(bounds.size.width).min(f32::from(bounds.size.height));
                    let cell_px = (side / grid_w as f32).max(1.0);
                    let ox = f32::from(bounds.origin.x);
                    let oy = f32::from(bounds.origin.y);
                    for y in 0..grid_w {
                        for x in 0..grid_w {
                            if cells[y * grid_w + x] {
                                window.paint_quad(fill(
                                    Bounds {
                                        origin: point(px(ox + x as f32 * cell_px), px(oy + y as f32 * cell_px)),
                                        size: size(px(cell_px.ceil()), px(cell_px.ceil())),
                                    },
                                    rgb(0x0e0e12),
                                ));
                            }
                        }
                    }
                },
            )
            .size_full(),
        );

    let rotate_btn = div()
        .id("btn-rotate-pin")
        .h(px(32.0)).px(px(14.0)).rounded(px(999.0)).border_1().border_color(p.edge)
        .flex().items_center().gap(px(6.0)).cursor_pointer().hover(|s| s.border_color(p.accent))
        .child(icon_svg("repeat", 13.5, p.accent))
        .child(div().text_size(px(12.0)).text_color(p.ink).child("Rotate PIN"))
        .on_click(cx.listener(|this, _, _, cx| {
            let _ = this.remote_auth.rotate_pin();
            this.notify_toast("Generated fresh 6-digit pairing PIN");
            cx.notify();
        }));

    let dev_rows: Vec<AnyElement> = devices
        .into_iter()
        .map(|d| {
            let id_copy = d.id.clone();
            let status = if d.revoked { "Revoked" } else { "Active" };
            div()
                .py(px(8.0)).px(px(10.0)).rounded(px(8.0)).bg(p.canvas).border_1().border_color(p.edge)
                .flex().items_center().justify_between()
                .child(
                    div().flex().flex_col()
                        .child(div().text_size(px(13.0)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(d.name))
                        .child(div().text_size(px(11.0)).text_color(p.muted).child(format!("{} · {status}", d.id))),
                )
                .child(
                    div()
                        .id(SharedString::from(format!("rev-{}", d.id)))
                        .px(px(10.0)).py(px(4.0)).rounded(px(999.0)).border_1().border_color(p.edge)
                        .text_size(px(11.5)).text_color(p.subtle).cursor_pointer()
                        .child(if d.revoked { "Revoked" } else { "Revoke" })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.remote_auth.revoke_device(&id_copy) {
                                this.notify_toast("Device token revoked");
                                cx.notify();
                            }
                        })),
                )
                .into_any_element()
        })
        .collect();

    let body = div()
        .flex().flex_col().gap(px(16.0))
        .child(
            div().flex().items_center().gap(px(18.0))
                .child(qr_box)
                .child(
                    div().flex_1().flex().flex_col().gap(px(8.0))
                        .child(div().text_size(px(11.2)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child("6-DIGIT PAIRING PIN (30s TTL)"))
                        .child(div().text_size(px(30.0)).font_weight(FontWeight::BOLD).text_color(p.accent).child(pin))
                        .child(div().text_size(px(11.8)).text_color(p.subtle).child(status_line))
                        .child(div().text_size(px(11.5)).text_color(p.muted).child(format!("CLI: orbis --connect {host}:{port} --token <TOKEN>")))
                        .child(rotate_btn),
                ),
        )
        .child(
            div().flex().flex_col().gap(px(6.0))
                .child(div().text_size(px(11.2)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child("PAIRED REMOTE DEVICES"))
                .children(dev_rows),
        )
        .into_any_element();
    ("Multi-Device Remote Control".into(), body)
}
