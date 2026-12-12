use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use volara::audio::{self, Output, Session};
use volara::menubar;
use volara::ui::{self, Choice, RowView};
use gpui_kit::base::slider::{SliderEvent, SliderState};
use gpui_kit::*;

struct Group {
    name: String,
    gain: f32,
    level: f32,
    playing: bool,
    icon: Option<Arc<Image>>,
    slider: Entity<SliderState>,
    _sub: Subscription,
    procs: Vec<(i32, bool)>,
    sessions: HashMap<i32, Session>,
    failed: HashSet<i32>,
    pending: HashSet<i32>,
    route: Option<String>,
    quiet_since: HashMap<i32, Instant>,
}

const IDLE_CLOSE: Duration = Duration::from_secs(5);

impl Group {
    fn visible(&self) -> bool {
        self.playing || !self.sessions.is_empty()
    }

    fn adjusted(&self) -> bool {
        self.gain < 1.0 || self.route.is_some()
    }

    fn close_idle(&mut self, now: Instant) {
        let adjusted = self.adjusted();
        for &(pid, playing) in &self.procs {
            if playing || adjusted || !self.sessions.contains_key(&pid) {
                self.quiet_since.remove(&pid);
                continue;
            }
            if self.pending.contains(&pid) {
                continue;
            }
            let since = *self.quiet_since.entry(pid).or_insert(now);
            if now.duration_since(since) >= IDLE_CLOSE {
                self.quiet_since.remove(&pid);
                self.sessions.remove(&pid);
            }
        }
    }
}

struct Mixer {
    groups: HashMap<i32, Group>,
    last_rows: String,
    outputs: Vec<Output>,
    expanded: Option<i32>,
    popup: Option<AnyWindowHandle>,
    deactivated_at: Option<Instant>,
    login: i32,
}

impl Mixer {
    fn new(cx: &mut Context<Self>) -> Self {
        cx.on_app_quit(|this, _| {
            this.groups.clear();
            async {}
        })
        .detach();
        cx.spawn(async move |this, cx| loop {
            if this.update(cx, |mixer, cx| mixer.refresh(cx)).is_err() {
                break;
            }
            cx.background_executor().timer(Duration::from_secs(1)).await;
        })
        .detach();
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_millis(50)).await;
            let updated = this.update(cx, |mixer, cx| {
                if audio::take_outputs_changed() {
                    mixer.outputs_changed(cx);
                }
                mixer.update_levels(cx);
            });
            if updated.is_err() {
                break;
            }
        })
        .detach();
        audio::watch_outputs();
        Self {
            groups: HashMap::new(),
            last_rows: String::new(),
            outputs: audio::list_outputs(),
            expanded: None,
            popup: None,
            deactivated_at: None,
            login: menubar::login_item_status(),
        }
    }

    fn toggle_login(&mut self, cx: &mut Context<Self>) {
        let on = self.login == menubar::LOGIN_ENABLED
            || self.login == menubar::LOGIN_REQUIRES_APPROVAL;
        if let Err(code) = menubar::set_login_item(!on) {
            eprintln!("login item change failed: code {code}");
        }
        self.login = menubar::login_item_status();
        cx.notify();
    }

    fn default_uid(&self) -> String {
        self.outputs
            .iter()
            .find(|o| o.is_default)
            .map(|o| o.uid.clone())
            .unwrap_or_default()
    }

    fn default_name(&self) -> Option<String> {
        self.outputs.iter().find(|o| o.is_default).map(|o| o.name.clone())
    }

    fn spawn_start(
        group_pid: i32,
        pid: i32,
        gain: f32,
        route: Option<String>,
        default_uid: String,
        restart: bool,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            let attempt = route.clone();
            let result = cx
                .background_executor()
                .spawn(async move { audio::start(pid, gain, attempt.as_deref(), &default_uid) })
                .await;
            this.update(cx, |mixer, cx| {
                mixer.finish_start(group_pid, pid, route, restart, result, cx)
            })
            .ok();
        })
        .detach();
    }

    fn start_missing(&mut self, group_pid: i32, cx: &mut Context<Self>) {
        let default_uid = self.default_uid();
        let Some(group) = self.groups.get_mut(&group_pid) else {
            return;
        };
        let gain = group.gain;
        let todo: Vec<i32> = group
            .procs
            .iter()
            .filter(|&&(pid, playing)| {
                playing
                    && !group.sessions.contains_key(&pid)
                    && !group.failed.contains(&pid)
                    && !group.pending.contains(&pid)
            })
            .map(|&(pid, _)| pid)
            .collect();
        for pid in todo {
            group.pending.insert(pid);
            Self::spawn_start(
                group_pid,
                pid,
                gain,
                group.route.clone(),
                default_uid.clone(),
                false,
                cx,
            );
        }
    }

    fn restart_mismatched(&mut self, group_pid: i32, cx: &mut Context<Self>) {
        let default_uid = self.default_uid();
        let Some(group) = self.groups.get_mut(&group_pid) else {
            return;
        };
        let gain = group.gain;
        let target = group.route.clone().unwrap_or_else(|| default_uid.clone());
        let stale: Vec<i32> = group
            .sessions
            .iter()
            .filter(|(pid, session)| session.uid != target && !group.pending.contains(pid))
            .map(|(&pid, _)| pid)
            .collect();
        for pid in stale {
            group.pending.insert(pid);
            Self::spawn_start(
                group_pid,
                pid,
                gain,
                group.route.clone(),
                default_uid.clone(),
                true,
                cx,
            );
        }
    }

    fn finish_start(
        &mut self,
        group_pid: i32,
        pid: i32,
        route: Option<String>,
        restart: bool,
        result: Result<Session, i32>,
        cx: &mut Context<Self>,
    ) {
        let Some(group) = self.groups.get_mut(&group_pid) else {
            return;
        };
        group.pending.remove(&pid);
        if !group.procs.iter().any(|&(p, _)| p == pid) {
            return;
        }
        let mut resync = false;
        match result {
            Ok(session) => {
                session.set_gain(group.gain);
                group.sessions.insert(pid, session);
                resync = true;
            }
            Err(status) => {
                if let Some(uid) = route {
                    eprintln!("route failed: {} {uid} OSStatus {status}", group.name);
                    if group.route.as_deref() == Some(uid.as_str()) {
                        group.route = None;
                    }
                    resync = true;
                } else {
                    eprintln!("tap failed: {} pid {pid} OSStatus {status}", group.name);
                    if !restart {
                        group.failed.insert(pid);
                    }
                }
            }
        }
        if resync {
            self.restart_mismatched(group_pid, cx);
            self.start_missing(group_pid, cx);
        }
        cx.notify();
    }

    fn outputs_changed(&mut self, cx: &mut Context<Self>) {
        self.outputs = audio::list_outputs();
        for group in self.groups.values_mut() {
            if group
                .route
                .as_ref()
                .is_some_and(|uid| !self.outputs.iter().any(|o| &o.uid == uid))
            {
                group.route = None;
            }
        }
        let pids: Vec<i32> = self.groups.keys().copied().collect();
        for pid in pids {
            self.restart_mismatched(pid, cx);
        }
        cx.notify();
    }

    fn toggle_picker(&mut self, group_pid: i32, cx: &mut Context<Self>) {
        self.expanded = if self.expanded == Some(group_pid) {
            None
        } else {
            Some(group_pid)
        };
        cx.notify();
    }

    fn pick_output(&mut self, group_pid: i32, route: Option<String>, cx: &mut Context<Self>) {
        self.expanded = None;
        if let Some(group) = self.groups.get_mut(&group_pid) {
            group.route = route;
        }
        self.restart_mismatched(group_pid, cx);
        self.start_missing(group_pid, cx);
        cx.notify();
    }

    fn new_group(&self, group_pid: i32, name: String, cx: &mut Context<Self>) -> Group {
        let slider = cx.new(|_| {
            SliderState::new()
                .min(0.0)
                .max(100.0)
                .step(1.0)
                .default_value(100.0)
        });
        let sub = cx.subscribe(&slider, move |this, _, ev: &SliderEvent, cx| {
            let SliderEvent::Change(value) = ev else {
                return;
            };
            let Some(group) = this.groups.get_mut(&group_pid) else {
                return;
            };
            group.gain = value.start() / 100.0;
            for session in group.sessions.values() {
                session.set_gain(group.gain);
            }
            this.start_missing(group_pid, cx);
            cx.notify();
        });
        Group {
            name,
            gain: 1.0,
            level: 0.0,
            playing: false,
            icon: audio::app_icon_png(group_pid)
                .map(|bytes| Arc::new(Image::from_bytes(ImageFormat::Png, bytes))),
            slider,
            _sub: sub,
            procs: Vec::new(),
            sessions: HashMap::new(),
            failed: HashSet::new(),
            pending: HashSet::new(),
            route: None,
            quiet_since: HashMap::new(),
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let mut listed: HashMap<i32, (String, Vec<(i32, bool)>)> = HashMap::new();
        for p in audio::list_processes() {
            listed
                .entry(p.group_pid)
                .or_insert_with(|| (p.group_name.clone(), Vec::new()))
                .1
                .push((p.pid, p.playing));
        }

        self.groups.retain(|pid, _| listed.contains_key(pid));
        if self.expanded.is_some_and(|pid| !self.groups.contains_key(&pid)) {
            self.expanded = None;
        }
        for (group_pid, (name, procs)) in listed {
            if !self.groups.contains_key(&group_pid) {
                let group = self.new_group(group_pid, name, cx);
                self.groups.insert(group_pid, group);
            }
            let group = self.groups.get_mut(&group_pid).expect("group inserted above");
            group.sessions.retain(|pid, _| procs.iter().any(|(p, _)| p == pid));
            group.failed.retain(|pid| procs.iter().any(|(p, _)| p == pid));
            group.pending.retain(|pid| procs.iter().any(|(p, _)| p == pid));
            group.playing = procs.iter().any(|&(_, playing)| playing);
            group.quiet_since.retain(|pid, _| procs.iter().any(|(p, _)| p == pid));
            group.procs = procs;
            group.close_idle(Instant::now());
            self.start_missing(group_pid, cx);
        }

        let rows = self.rows_line();
        if rows != self.last_rows {
            eprintln!("rows: {rows}");
            self.last_rows = rows;
            cx.notify();
        }
    }

    fn update_levels(&mut self, cx: &mut Context<Self>) {
        let mut changed = false;
        for group in self.groups.values_mut() {
            let peak = group
                .sessions
                .values()
                .map(|s| s.take_peaks().1)
                .fold(0.0_f32, f32::max);
            let target = if peak > 0.0 {
                ((20.0 * peak.log10() + 60.0) / 60.0).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let level = target.max(group.level - 0.06);
            if (level - group.level).abs() > 0.005 {
                changed = true;
            }
            group.level = level;
        }
        if changed {
            cx.notify();
        }
    }

    fn sorted_visible(&self) -> Vec<(&i32, &Group)> {
        let mut rows: Vec<_> = self.groups.iter().filter(|(_, g)| g.visible()).collect();
        rows.sort_by(|a, b| a.1.name.cmp(&b.1.name).then(a.0.cmp(b.0)));
        rows
    }

    fn rows_line(&self) -> String {
        self.sorted_visible()
            .iter()
            .map(|(_, g)| format!("{} ({})", g.name, if g.playing { "playing" } else { "idle" }))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

impl Render for Mixer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let default_name = self.default_name();
        let default_label = match &default_name {
            Some(name) => format!("System default ({name})"),
            None => "System default".to_string(),
        };
        let rows = self
            .sorted_visible()
            .into_iter()
            .map(|(&pid, g)| {
                let choices = std::iter::once(Choice {
                    label: default_label.clone(),
                    uid: None,
                    selected: g.route.is_none(),
                })
                .chain(self.outputs.iter().map(|o| Choice {
                    label: o.name.clone(),
                    uid: Some(o.uid.clone()),
                    selected: g.route.as_ref() == Some(&o.uid),
                }))
                .collect();
                let output_label = g
                    .route
                    .as_ref()
                    .and_then(|uid| self.outputs.iter().find(|o| &o.uid == uid))
                    .map_or_else(|| "Default".to_string(), |o| o.name.clone());
                RowView {
                    name: g.name.clone(),
                    icon: g.icon.clone(),
                    gain: g.gain,
                    level: g.level,
                    playing: g.playing,
                    slider: g.slider.clone(),
                    output_label,
                    expanded: self.expanded == Some(pid),
                    choices,
                    on_toggle: Rc::new(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.toggle_picker(pid, cx)
                    })),
                    on_pick: Rc::new(cx.listener(
                        move |this, route: &Option<String>, _, cx| {
                            this.pick_output(pid, route.clone(), cx)
                        },
                    )),
                }
            })
            .collect();
        ui::content(
            rows,
            default_name,
            self.login,
            cx.listener(|this, _, _, cx| this.toggle_login(cx)),
            |_, _, _| menubar::open_login_settings(),
        )
    }
}

fn toggle_popup(mixer: &Entity<Mixer>, cx: &mut App) {
    if let Some(handle) = mixer.read(cx).popup {
        let closed = handle
            .update(cx, |_, window, _| window.remove_window())
            .is_ok();
        mixer.update(cx, |m, _| m.popup = None);
        if closed {
            return;
        }
    }
    let recently_deactivated = mixer
        .read(cx)
        .deactivated_at
        .is_some_and(|t| t.elapsed() < Duration::from_millis(300));
    if recently_deactivated {
        return;
    }
    mixer.update(cx, |m, cx| {
        m.login = menubar::login_item_status();
        cx.notify();
    });
    let options = WindowOptions {
        kind: WindowKind::PopUp,
        titlebar: None,
        window_background: WindowBackgroundAppearance::Transparent,
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(440.0), px(560.0)),
            cx,
        ))),
        focus: true,
        show: true,
        ..Default::default()
    };
    let view = mixer.clone();
    let opened = gpui_kit::open_window(options, cx, |window, cx| {
        view.update(cx, |_, cx| {
            cx.observe_window_activation(window, |m, window, _| {
                if !window.is_window_active() {
                    m.popup = None;
                    m.deactivated_at = Some(Instant::now());
                    window.remove_window();
                }
            })
            .detach();
        });
        view
    });
    match opened {
        Ok((handle, _)) => {
            mixer.update(cx, |m, _| m.popup = Some(handle));
            handle
                .update(cx, |_, window, _| menubar::present_popup(window))
                .ok();
        }
        Err(err) => eprintln!("popup failed: {err}"),
    }
}

fn main() {
    gpui_kit::application().run(|cx| {
        cx.set_activation_policy(ActivationPolicy::Accessory);
        gpui_kit::init(cx);
        let mixer = cx.new(Mixer::new);
        menubar::install_status_item();
        cx.spawn(async move |cx| loop {
            cx.background_executor().timer(Duration::from_millis(30)).await;
            if menubar::take_click() {
                cx.update(|cx| toggle_popup(&mixer, cx));
            }
        })
        .detach();
    });
}
