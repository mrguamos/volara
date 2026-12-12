use gpui_kit::prelude::*;
use gpui_kit::test::TestWindowExt;
use gpui_kit::*;
use std::sync::Arc;

const BODY: f32 = 412.;
const TRACK_H: f32 = 236.;

fn glow(color: u32, blur: f32, spread: f32) -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: rgba(color).into(),
        offset: point(px(0.), px(0.)),
        blur_radius: px(blur),
        spread_radius: px(spread),
        inset: false,
    }]
}

fn fader(level: f32, top: u32) -> impl IntoElement {
    let fill = TRACK_H * level;
    div()
        .relative()
        .w(px(22.))
        .h(px(TRACK_H))
        .rounded_full()
        .bg(rgba(0xffffff10))
        .child(
            div()
                .absolute()
                .bottom_0()
                .left_0()
                .w_full()
                .h(px(fill))
                .rounded_full()
                .bg(linear_gradient(0., linear_color_stop(rgb(0x22d3ee), 0.), linear_color_stop(rgb(top), 1.)))
                .shadow(glow(0x8b5cf6aa, 24., 0.)),
        )
        .child(
            div()
                .absolute()
                .left(px(-15.))
                .bottom(px(fill - 26.))
                .size(px(52.))
                .rounded_full()
                .bg(linear_gradient(180., linear_color_stop(rgb(0xffffff), 0.), linear_color_stop(rgb(0xe9e5ff), 1.)))
                .border(px(3.))
                .border_color(rgb(0xc4b5fd))
                .shadow(glow(0xa78bfacc, 28., 2.)),
        )
}

struct Icon;

impl Render for Icon {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .relative()
            .size(px(BODY))
            .overflow_hidden()
            .bg(linear_gradient(160., linear_color_stop(rgb(0x1e2538), 0.), linear_color_stop(rgb(0x07080c), 1.)))
            .flex()
            .items_center()
            .justify_center()
            .child(div().absolute().size(px(180.)).rounded_full().shadow(glow(0x7c3aed55, 140., 30.)))
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(px(70.))
                    .child(fader(0.42, 0x818cf8))
                    .child(fader(0.80, 0xc084fc))
                    .child(fader(0.60, 0xa78bfa)),
            )
    }
}

fn main() {
    let mut cx = HeadlessAppContext::with_platform(
        gpui_kit::platform::current_platform(true).text_system(),
        Arc::new(gpui_kit::assets::Assets),
        gpui_kit::platform::current_headless_renderer,
    );
    cx.update(gpui_kit::init);
    let (handle, _) = cx
        .update(|cx| {
            gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds {
                        origin: Default::default(),
                        size: size(px(BODY), px(BODY)),
                    })),
                    focus: false,
                    show: false,
                    ..Default::default()
                },
                cx,
                |_, cx| cx.new(|_| Icon),
            )
        })
        .unwrap();
    cx.update_window(handle, |_, window, cx| window.render_frame(cx)).unwrap();
    let path = std::env::args().nth(1).expect("output path");
    cx.capture_screenshot(handle).expect("offscreen render").save(path).unwrap();
}
