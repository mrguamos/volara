use std::process::Command;
use std::rc::Rc;
use std::sync::Arc;

use volara::audio;
use volara::ui::{self, Choice, RowView};
use gpui_kit::base::slider::SliderState;
use gpui_kit::prelude::*;
use gpui_kit::test::TestWindowExt;
use gpui_kit::*;

struct Sample {
    name: &'static str,
    app: Option<&'static str>,
    gain: f32,
    level: f32,
    playing: bool,
}

const SAMPLES: [Sample; 3] = [
    Sample { name: "Google Chrome", app: Some("Google Chrome"), gain: 0.40, level: 0.36, playing: true },
    Sample { name: "afplay", app: None, gain: 0.72, level: 0.61, playing: true },
    Sample { name: "Safari", app: Some("Safari"), gain: 1.0, level: 0.0, playing: false },
];

struct Shot {
    icons: Vec<Option<Arc<Image>>>,
    sliders: Vec<Entity<SliderState>>,
}

fn icon_for(app: &str) -> Option<Arc<Image>> {
    let out = Command::new("pgrep").args(["-x", app]).output().ok()?;
    let pid: i32 = String::from_utf8_lossy(&out.stdout).lines().next()?.trim().parse().ok()?;
    audio::app_icon_png(pid).map(|bytes| Arc::new(Image::from_bytes(ImageFormat::Png, bytes)))
}

impl Render for Shot {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let rows = SAMPLES
            .iter()
            .enumerate()
            .map(|(i, s)| RowView {
                name: s.name.to_string(),
                icon: self.icons[i].clone(),
                gain: s.gain,
                level: s.level,
                playing: s.playing,
                slider: self.sliders[i].clone(),
                output_label: if i == 0 { "Microsoft Teams Audio" } else { "Default" }.to_string(),
                expanded: i == 0,
                choices: vec![
                    Choice { label: "System default (MacBook Air Speakers)".into(), uid: None, selected: false },
                    Choice { label: "MacBook Air Speakers".into(), uid: Some("speakers".into()), selected: false },
                    Choice { label: "Microsoft Teams Audio".into(), uid: Some("teams".into()), selected: true },
                ],
                on_toggle: Rc::new(|_, _, _| {}),
                on_pick: Rc::new(|_, _, _| {}),
            })
            .collect();
        ui::content(rows, Some("MacBook Air Speakers".to_string()), 1, |_, _, _| {}, |_, _, _| {})
    }
}

fn main() {
    let path = std::env::args().nth(1).expect("usage: screenshot <out.png>");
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
                        size: size(px(440.), px(560.)),
                    })),
                    focus: false,
                    show: false,
                    ..Default::default()
                },
                cx,
                |_, cx| {
                    cx.new(|cx| Shot {
                        icons: SAMPLES.iter().map(|s| s.app.and_then(icon_for)).collect(),
                        sliders: SAMPLES
                            .iter()
                            .map(|s| {
                                cx.new(|_| {
                                    SliderState::new().min(0.0).max(100.0).default_value(s.gain * 100.)
                                })
                            })
                            .collect(),
                    })
                },
            )
        })
        .unwrap();
    for _ in 0..3 {
        cx.update_window(handle, |_, window, cx| window.render_frame(cx)).unwrap();
        cx.run_until_parked();
    }
    cx.update_window(handle, |_, window, cx| window.render_frame(cx)).unwrap();
    let mut img = cx.capture_screenshot(handle).expect("offscreen render");
    round_corners(&mut img, 16.0);
    img.save(path).unwrap();
}

fn round_corners(img: &mut image::RgbaImage, radius_pt: f32) {
    let (w, h) = img.dimensions();
    let r = radius_pt * w as f32 / 440.0;
    for y in 0..h {
        for x in 0..w {
            let cx = (x as f32 + 0.5).clamp(r, w as f32 - r);
            let cy = (y as f32 + 0.5).clamp(r, h as f32 - r);
            let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
            let coverage = (r - d + 0.5).clamp(0.0, 1.0);
            if coverage < 1.0 {
                let p = img.get_pixel_mut(x, y);
                p[3] = (p[3] as f32 * coverage) as u8;
            }
        }
    }
}
