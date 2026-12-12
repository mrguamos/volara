use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::base::slider::{
    Slider as BaseSlider, SliderIndicator, SliderState, SliderThumb, SliderTrack,
};
use gpui_kit::prelude::*;
use gpui_kit::*;

const SEGMENTS: usize = 36;

const TILES: [(u32, u32); 6] = [
    (0x06b6d4, 0x2563eb),
    (0x8b5cf6, 0x4f46e5),
    (0xf472b6, 0xdb2777),
    (0xf59e0b, 0xea580c),
    (0x34d399, 0x059669),
    (0x60a5fa, 0x7c3aed),
];

pub type ToggleFn = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
pub type PickFn = Rc<dyn Fn(&Option<String>, &mut Window, &mut App)>;

pub struct Choice {
    pub label: String,
    pub uid: Option<String>,
    pub selected: bool,
}

pub struct RowView {
    pub name: String,
    pub icon: Option<Arc<Image>>,
    pub gain: f32,
    pub level: f32,
    pub playing: bool,
    pub slider: Entity<SliderState>,
    pub output_label: String,
    pub expanded: bool,
    pub choices: Vec<Choice>,
    pub on_toggle: ToggleFn,
    pub on_pick: PickFn,
}

fn lerp(a: Hsla, b: Hsla, t: f32) -> Hsla {
    Hsla {
        h: a.h + (b.h - a.h) * t,
        s: a.s + (b.s - a.s) * t,
        l: a.l + (b.l - a.l) * t,
        a: 1.0,
    }
}

fn tile_colors(name: &str) -> (u32, u32) {
    let hash = name
        .bytes()
        .fold(0usize, |acc, b| acc.wrapping_mul(31).wrapping_add(b as usize));
    TILES[hash % TILES.len()]
}

fn glow(color: impl Into<Hsla>, blur: f32, spread: f32) -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: color.into(),
        offset: point(px(0.), px(0.)),
        blur_radius: px(blur),
        spread_radius: px(spread),
        inset: false,
    }]
}

fn slider(state: &Entity<SliderState>, gain: f32) -> impl IntoElement {
    BaseSlider::new(state)
        .w_full()
        .h(px(18.))
        .flex()
        .items_center()
        .child(
            SliderTrack::new(state)
                .w_full()
                .h(px(18.))
                .flex()
                .items_center()
                .child(
                    SliderIndicator::new(state)
                        .relative()
                        .w_full()
                        .h(px(6.))
                        .rounded_full()
                        .bg(rgba(0xffffff14))
                        .child(
                            div()
                                .absolute()
                                .left_0()
                                .top_0()
                                .h_full()
                                .w(relative(gain))
                                .rounded_full()
                                .bg(linear_gradient(
                                    90.,
                                    linear_color_stop(rgb(0x22d3ee), 0.),
                                    linear_color_stop(rgb(0xa78bfa), 1.),
                                ))
                                .shadow(glow(rgba(0x8b5cf680), 10., 0.)),
                        )
                        .child(
                            SliderThumb::new(state)
                                .absolute()
                                .top(px(-6.))
                                .left(relative(gain))
                                .ml(px(-9.))
                                .size(px(18.))
                                .rounded_full()
                                .bg(rgb(0xffffff))
                                .border_2()
                                .border_color(rgb(0xc4b5fd))
                                .shadow(glow(rgba(0xa78bfaaa), 14., 1.)),
                        ),
                ),
        )
}

fn meter(level: f32) -> impl IntoElement {
    let lit = (level * SEGMENTS as f32).round() as usize;
    let a: Hsla = rgb(0x22d3ee).into();
    let b: Hsla = rgb(0xa78bfa).into();
    let c: Hsla = rgb(0xf472b6).into();
    div()
        .flex()
        .gap(px(3.))
        .w_full()
        .children((0..SEGMENTS).map(move |i| {
            let t = i as f32 / (SEGMENTS - 1) as f32;
            let color = if t < 0.6 {
                lerp(a, b, t / 0.6)
            } else {
                lerp(b, c, (t - 0.6) / 0.4)
            };
            div().flex_1().h(px(4.)).rounded(px(2.)).bg(if i < lit {
                color
            } else {
                rgba(0xffffff0d).into()
            })
        }))
}

fn icon_tile(row: &RowView) -> AnyElement {
    match &row.icon {
        Some(icon) => img(icon.clone()).size(px(40.)).into_any_element(),
        None => {
            let (from, to) = tile_colors(&row.name);
            let initial: String = row.name.chars().next().into_iter().flat_map(char::to_uppercase).collect();
            div()
                .size(px(40.))
                .rounded(px(11.))
                .flex()
                .items_center()
                .justify_center()
                .bg(linear_gradient(
                    135.,
                    linear_color_stop(rgb(from), 0.),
                    linear_color_stop(rgb(to), 1.),
                ))
                .text_size(px(18.))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(0xffffff))
                .child(initial)
                .into_any_element()
        }
    }
}

fn picker(index: usize, row: &RowView) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .p(px(4.))
        .rounded(px(10.))
        .bg(rgba(0x00000040))
        .children(row.choices.iter().enumerate().map(|(i, choice)| {
            let on_pick = row.on_pick.clone();
            let uid = choice.uid.clone();
            div()
                .id(("choice", index * 64 + i))
                .flex()
                .items_center()
                .gap(px(10.))
                .h(px(30.))
                .px(px(10.))
                .rounded(px(8.))
                .cursor_pointer()
                .hover(|d| d.bg(rgba(0xffffff0d)))
                .on_click(move |_, window, cx| on_pick(&uid, window, cx))
                .child(div().size(px(6.)).rounded_full().map(|d| {
                    if choice.selected {
                        d.bg(linear_gradient(
                            90.,
                            linear_color_stop(rgb(0x22d3ee), 0.),
                            linear_color_stop(rgb(0xa78bfa), 1.),
                        ))
                    } else {
                        d.bg(rgba(0xffffff1f))
                    }
                }))
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(rgb(0xeef1f8))
                        .child(choice.label.clone()),
                )
        }))
}

fn card(index: usize, row: RowView) -> impl IntoElement {
    let playing = row.playing;
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(px(12.))
        .p(px(16.))
        .rounded(px(18.))
        .bg(linear_gradient(
            180.,
            linear_color_stop(rgba(0xffffff0f), 0.),
            linear_color_stop(rgba(0xffffff06), 1.),
        ))
        .border_1()
        .border_color(rgba(0xffffff17))
        .opacity(if playing { 1.0 } else { 0.55 })
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(icon_tile(&row))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .gap(px(2.))
                        .child(
                            div()
                                .text_size(px(15.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(0xeef1f8))
                                .child(row.name.clone()),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .child(
                                    div()
                                        .size(px(7.))
                                        .rounded_full()
                                        .bg(if playing { rgb(0x34d399) } else { rgb(0x5b6275) })
                                        .when(playing, |d| d.shadow(glow(rgba(0x34d39999), 8., 1.))),
                                )
                                .child({
                                    let on_toggle = row.on_toggle.clone();
                                    div()
                                        .id(("output", index))
                                        .px(px(6.))
                                        .py(px(2.))
                                        .rounded(px(6.))
                                        .cursor_pointer()
                                        .text_size(px(12.))
                                        .text_color(rgb(0x8b93a7))
                                        .hover(|d| d.bg(rgba(0xffffff0f)))
                                        .on_click(move |ev, window, cx| on_toggle(ev, window, cx))
                                        .child(format!(
                                            "{} · {} ▾",
                                            if playing { "Playing" } else { "Idle" },
                                            row.output_label
                                        ))
                                }),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .child(
                            div()
                                .text_size(px(26.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(0xffffff))
                                .child(format!("{:.0}", row.gain * 100.)),
                        )
                        .child(
                            div()
                                .text_size(px(13.))
                                .text_color(rgb(0x8b93a7))
                                .ml(px(2.))
                                .child("%"),
                        ),
                ),
        )
        .when(row.expanded, |d| d.child(picker(index, &row)))
        .child(slider(&row.slider, row.gain))
        .child(meter(row.level))
}

fn subtitle(playing: usize, device: Option<&str>) -> String {
    let count = match playing {
        0 => "Nothing playing".to_string(),
        1 => "1 app playing".to_string(),
        n => format!("{n} apps playing"),
    };
    match device {
        Some(name) => format!("{count}  ·  {name}"),
        None => count,
    }
}

fn header(playing: usize, device: Option<&str>) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .mb(px(4.))
        .child(
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(px(22.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(0xffffff))
                        .child("Volara"),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(0x7c8499))
                        .child(subtitle(playing, device)),
                ),
        )
        .when(playing > 0, |d| {
            d.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .px(px(10.))
                    .py(px(4.))
                    .rounded_full()
                    .bg(rgba(0x34d3991f))
                    .border_1()
                    .border_color(rgba(0x34d39940))
                    .child(div().size(px(6.)).rounded_full().bg(rgb(0x34d399)))
                    .child(
                        div()
                            .text_size(px(11.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(0x6ee7b7))
                            .child("LIVE"),
                    ),
            )
        })
}

fn switch(on: bool) -> impl IntoElement {
    div()
        .w(px(30.))
        .h(px(18.))
        .p(px(2.))
        .flex()
        .items_center()
        .when(on, |d| d.justify_end())
        .rounded_full()
        .when(on, |d| {
            d.bg(linear_gradient(
                90.,
                linear_color_stop(rgb(0x22d3ee), 0.),
                linear_color_stop(rgb(0xa78bfa), 1.),
            ))
        })
        .when(!on, |d| d.bg(rgba(0xffffff14)))
        .child(div().size(px(14.)).rounded_full().bg(rgb(0xffffff)))
}

fn login_toggle(
    status: i32,
    on_toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_approve: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let on = status == 1 || status == 2;
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .child(
            div()
                .id("login")
                .flex()
                .items_center()
                .gap(px(8.))
                .px(px(8.))
                .py(px(4.))
                .rounded(px(6.))
                .cursor_pointer()
                .text_size(px(12.))
                .text_color(rgb(0x7c8499))
                .hover(|d| d.text_color(rgb(0xeef1f8)))
                .on_click(on_toggle)
                .child(switch(on))
                .child("Open at login"),
        )
        .when(status == 2, |d| {
            d.child(
                div()
                    .id("approve")
                    .cursor_pointer()
                    .text_size(px(11.))
                    .text_color(rgb(0x5b6275))
                    .hover(|d| d.text_color(rgb(0xa78bfa)))
                    .on_click(on_approve)
                    .child("Approve in Settings"),
            )
        })
}

fn footer(
    login: i32,
    on_toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_approve: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div().flex().items_center().justify_between().child(login_toggle(login, on_toggle, on_approve)).child(
        div()
            .id("quit")
            .px(px(8.))
            .py(px(4.))
            .rounded(px(6.))
            .cursor_pointer()
            .text_size(px(12.))
            .text_color(rgb(0x7c8499))
            .hover(|d| d.text_color(rgb(0xeef1f8)))
            .on_click(|_, _, cx| cx.quit())
            .child("Quit Volara"),
    )
}

pub fn content(
    rows: Vec<RowView>,
    device: Option<String>,
    login: i32,
    on_toggle_login: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_approve_login: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let playing = rows.iter().filter(|r| r.playing).count();
    let empty = rows.is_empty();
    div()
        .size_full()
        .flex()
        .flex_col()
        .gap(px(12.))
        .px(px(20.))
        .py(px(20.))
        .rounded(px(16.))
        .border_1()
        .border_color(rgba(0xffffff17))
        .bg(linear_gradient(
            160.,
            linear_color_stop(rgb(0x141826), 0.),
            linear_color_stop(rgb(0x07080c), 1.),
        ))
        .child(header(playing, device.as_deref()))
        .child(if empty {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(13.))
                .text_color(rgb(0x7c8499))
                .child("Play something and it shows up here")
                .into_any_element()
        } else {
            div()
                .id("rows")
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .gap(px(12.))
                .overflow_y_scroll()
                .children(rows.into_iter().enumerate().map(|(i, row)| card(i, row)))
                .into_any_element()
        })
        .child(footer(login, on_toggle_login, on_approve_login))
}
