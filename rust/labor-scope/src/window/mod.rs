//! The window. It looks like the Labor: a matte panel between birch cheeks, with the Scope's
//! black screen, knobs, jacks and a white key. Printed lines show the way of the signals.

mod feed;
mod parts;
mod screen;

use std::{
    cell::RefCell,
    io,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Mutex, PoisonError,
        mpsc::{Receiver, Sender, channel},
    },
    time::{Duration, Instant},
};

use gpui::{
    AccessibleAction, App, Context, ElementId, FocusHandle, Hsla, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Role, ScrollDelta, ScrollEvent,
    SharedString, TouchPhase, Window, WindowBounds, WindowControlArea, WindowOptions, div,
    linear_color_stop, linear_gradient, prelude::*, px, rgb, size,
};

use crate::{
    cli::{Connection, volts},
    record::{Recorded, clipped, save},
    trace::{CHANNELS, COLUMNS, Measured, RANGES, Setup, Trace, WIDTHS},
};
use feed::{Feed, State};

/// The Time settings of the Scope, in milliseconds.
const TIMES: [u16; 11] = [1, 2, 5, 10, 20, 50, 100, 200, 500, 1000, 2000];
const OFFSET_STEPS: i32 = 200;

const PANEL: u32 = 0x1b2127;
const SHADE: u32 = 0x0f1317;
const GROOVE: u32 = 0x343e47;
const PRINT: u32 = 0xe9ecec;
const FAINT: u32 = 0x9aa5ad;
const RED: u32 = 0xe8402f;
const ORANGE: u32 = 0xff9d2e;
/// The names on the Scope's inputs.
const INPUTS: [&str; CHANNELS] = ["CH 1", "CH 2", "CH 3"];
const FONT: &str = "Bahnschrift";
/// The font with the signs on window buttons, on Windows 10 and later.
const SIGNS: &str = "Segoe MDL2 Assets";
/// Between the screen and the controls: room for the tips of the signal lines.
const GUTTER: f32 = 34.;
/// Room for the names of the knobs.
const NAMES: f32 = 46.;
const COLUMN: f32 = 86.;

/// Trace and jack colours: print, LED and patch cable.
fn channel_color(channel: usize) -> Hsla {
    rgb([0xffffff, ORANGE, 0xff5a48][channel]).into()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Knob {
    Range(usize),
    Offset(usize),
    Time,
}

struct Drag {
    knob: Knob,
    from: Pixels,
    turned: i32,
}

pub struct Panel {
    feed: Feed,
    setup: Setup,
    /// The width that the Scope's picture showed last.
    used_width: usize,
    /// Where pictures and recordings go.
    folder: PathBuf,
    shown: [bool; CHANNELS],
    /// All channels over each other, instead of one below the other.
    overlay: bool,
    /// The picture that stays while Hold is on.
    held: Option<Trace>,
    drag: Option<Drag>,
    /// When the controls themselves last scrolled.
    controls_scrolled: Option<Instant>,
    /// Jobs that write a file have a copy of the sender, so receiving ends when all are done.
    saving: (Option<Sender<()>>, Receiver<()>),
    /// Part of a step that was scrolled on this knob.
    scrolled: Option<(Knob, f32)>,
    note: SharedString,
    focus: FocusHandle,
}

impl Panel {
    fn new(connection: Connection, setup: Setup, folder: PathBuf, cx: &mut Context<Self>) -> Self {
        let feed = Feed::start(connection);
        let (busy, saved) = channel();
        cx.spawn(async move |this, cx| {
            let mut seen = 0;
            loop {
                cx.background_executor().timer(Duration::from_millis(16)).await;
                let alive = this.update(cx, |panel, cx| {
                    let version = panel.feed.version();
                    if version != seen {
                        seen = version;
                        if let Some(trouble) = panel.feed.trouble() {
                            panel.note = trouble.into();
                        }
                        panel.follow_width();
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
        Self {
            feed,
            setup,
            used_width: COLUMNS,
            folder,
            shown: [true; CHANNELS],
            overlay: false,
            held: None,
            drag: None,
            scrolled: None,
            controls_scrolled: None,
            saving: (Some(busy), saved),
            note: "".into(),
            focus: cx.focus_handle(),
        }
    }

    /// Sets Width when the picture shows that it was changed on the Scope.
    fn follow_width(&mut self) {
        let state = self.feed.state();
        let Some(trace) = state.trace.filter(|_| state.recording.is_none()) else { return };
        let used = trace.used_width();
        if used != self.used_width {
            self.used_width = used;
            self.setup.width = used;
        }
    }

    /// Where the knob stands, and its number of positions.
    fn position(&self, knob: Knob) -> (i32, i32) {
        match knob {
            Knob::Range(ch) => {
                let range = self.setup.inputs[ch].range;
                let at = RANGES.iter().position(|r| *r == range).unwrap_or(0);
                (at as i32, RANGES.len() as i32)
            }
            Knob::Offset(ch) => {
                let tenths = (self.setup.inputs[ch].offset * 10.0).round() as i32;
                (tenths + OFFSET_STEPS, 2 * OFFSET_STEPS + 1)
            }
            Knob::Time => (next_time(self.setup.time_ms) as i32, TIMES.len() as i32),
        }
    }

    fn turn(&mut self, knob: Knob, steps: i32, cx: &mut Context<Self>) {
        if self.feed.recording() {
            self.note = "The knobs are locked while recording.".into();
        } else {
            let (at, count) = self.position(knob);
            // A time between two positions is shown at the next one, so that is one step up.
            let between = knob == Knob::Time && !TIMES.contains(&self.setup.time_ms);
            let steps = if between && steps > 0 { steps - 1 } else { steps };
            let at = (at + steps).clamp(0, count - 1);
            match knob {
                Knob::Range(ch) => self.setup.inputs[ch].range = RANGES[at as usize],
                Knob::Offset(ch) => {
                    self.setup.inputs[ch].offset = (at - OFFSET_STEPS) as f32 / 10.0;
                }
                Knob::Time => self.setup.time_ms = TIMES[at as usize],
            }
        }
        cx.notify();
    }

    fn scroll(&mut self, knob: Knob, event: &ScrollEvent, cx: &mut Context<Self>) {
        let y = match event.delta {
            // One notch of a wheel is one step, whatever Windows makes of it in lines. A wheel that
            // sends parts of a notch gives parts of 3 lines, unless the user changed that number.
            ScrollDelta::Lines(lines) if lines.y.abs() < 1.0 => lines.y / 3.0,
            ScrollDelta::Lines(lines) => lines.y.clamp(-1.0, 1.0),
            ScrollDelta::Pixels(pixels) => pixels.y / px(20.),
        };
        let before = match self.scrolled {
            Some((last, part)) if last == knob && event.touch_phase != TouchPhase::Started => part,
            _ => 0.0,
        };
        let sum = before + y;
        self.scrolled = Some((knob, sum.fract()));
        if sum.trunc() != 0.0 {
            self.turn(knob, sum.trunc() as i32, cx);
        }
    }

    fn state(&self) -> State {
        let mut state = self.feed.state();
        if let Some(held) = &self.held {
            state.trace = Some(held.clone());
        }
        state
    }

    fn toggle_hold(&mut self, cx: &mut Context<Self>) {
        self.held = if self.held.is_some() { None } else { self.feed.state().trace };
        cx.notify();
    }

    /// Does work that can wait for the disk, away from the window. The note stays as it is if that
    /// gives None.
    fn save_with(
        &mut self,
        cx: &mut Context<Self>,
        work: impl FnOnce() -> io::Result<Option<String>> + Send + 'static,
    ) {
        let busy = self.saving.0.clone();
        let done = cx.background_executor().spawn(async move {
            let result = work();
            drop(busy);
            result
        });
        cx.spawn(async move |this, cx| {
            let note = done.await.unwrap_or_else(|e| Some(e.to_string()));
            let Some(note) = note else { return Ok(()) };
            this.update(cx, |panel, cx| {
                panel.note = note.into();
                cx.notify();
            })
        })
        .detach();
    }

    fn save_picture(&mut self, cx: &mut Context<Self>) {
        let Some(trace) = self.state().trace else {
            self.note = "There is no picture to save yet.".into();
            return cx.notify();
        };
        let (folder, setup) = (self.folder.clone(), self.setup);
        self.save_with(cx, move || {
            // One at a time, so that two do not choose the same name.
            static NAMES: Mutex<()> = Mutex::new(());
            let _names = NAMES.lock().unwrap_or_else(PoisonError::into_inner);
            let path = new_file(&folder, "picture")?;
            save(&path, &trace, &setup, false)?;
            let (torn, clipped) = (trace.torn as usize, clipped(&trace, &setup) as usize);
            Ok(Some(saved_note(&path, Recorded { pictures: 1, torn, clipped })))
        });
    }

    fn toggle_recording(&mut self, cx: &mut Context<Self>) {
        let (feed, folder, setup) = (self.feed.clone(), self.folder.clone(), self.setup);
        if self.feed.recording() {
            self.save_with(cx, move || {
                let Some(done) = feed.stop_recording() else { return Ok(None) };
                done.map(|(path, done)| Some(saved_note(&path, done)))
            });
        } else {
            self.save_with(cx, move || {
                feed.start_recording(|| new_file(&folder, "recording"), setup)?;
                Ok(Some(String::new()))
            });
        }
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "tab" if event.keystroke.modifiers.shift => window.focus_prev(cx),
            "tab" => window.focus_next(cx),
            _ if event.is_held => {}
            "r" => self.toggle_recording(cx),
            "h" => self.toggle_hold(cx),
            "s" => self.save_picture(cx),
            "o" => {
                self.overlay = !self.overlay;
                cx.notify();
            }
            "1" | "2" | "3" => {
                let channel = event.keystroke.key.as_bytes()[0] - b'1';
                self.toggle_channel(channel as usize, cx);
            }
            _ => {}
        }
    }

    fn toggle_channel(&mut self, channel: usize, cx: &mut Context<Self>) {
        self.shown[channel] = !self.shown[channel];
        cx.notify();
    }

    fn knob(
        &self,
        knob: Knob,
        name: String,
        value: String,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let (at, count) = self.position(knob);
        let turned = at as f32 / (count - 1) as f32;
        let panel = cx.entity().downgrade();
        let step = |by| {
            let panel = panel.clone();
            move |_: Option<&_>, _: &mut Window, cx: &mut App| {
                panel.update(cx, |panel, cx| panel.turn(knob, by, cx)).ok();
            }
        };
        div()
            .id(SharedString::from(name.clone()))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(1.))
            .p(px(3.))
            .rounded(px(8.))
            .border_1()
            .border_color(gpui::transparent_black())
            .focusable()
            .tab_stop(true)
            .focus_visible(|s| s.border_color(rgb(ORANGE)))
            .role(Role::SpinButton)
            .aria_label(name)
            .aria_value(value.clone())
            .on_a11y_action(AccessibleAction::Increment, step(1))
            .on_a11y_action(AccessibleAction::Decrement, step(-1))
            .cursor_ns_resize()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |panel, event: &MouseDownEvent, _, _| {
                    panel.drag = Some(Drag { knob, from: event.position.y, turned: 0 });
                }),
            )
            .on_scroll(cx.listener(move |panel, event: &ScrollEvent, _, cx| {
                // Not when it slides under the mouse while the controls scroll.
                let scrolling = |at: Instant| at.elapsed() < Duration::from_millis(400);
                if !panel.controls_scrolled.is_some_and(scrolling) {
                    panel.scroll(knob, event, cx);
                    cx.stop_propagation();
                }
            }))
            .on_key_down(cx.listener(move |panel, event: &KeyDownEvent, _, cx| {
                let steps = match event.keystroke.key.as_str() {
                    "up" | "right" => 1,
                    "down" | "left" => -1,
                    "pageup" => 10,
                    "pagedown" => -10,
                    _ => return,
                };
                panel.turn(knob, steps, cx);
                cx.stop_propagation();
            }))
            .child(match knob {
                Knob::Range(ch) => parts::knob(turned, 0., 36., 0, self.ink(ch)),
                Knob::Offset(ch) => parts::knob(turned, 0.5, 36., 0, self.ink(ch)),
                Knob::Time => parts::knob(turned, 0., 72., TIMES.len(), rgb(PRINT).into()),
            })
            .child(
                print(value, if knob == Knob::Time { 17. } else { 13. }).mt(px(-5.)).bg(rgb(PANEL)),
            )
    }

    /// The colour of a channel, or of a line that is off.
    fn ink(&self, channel: usize) -> Hsla {
        if self.shown[channel] { channel_color(channel) } else { rgb(FAINT).into() }
    }

    /// The jacks with their knobs, on the printed lines that lead to the screen.
    fn inputs(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let columns = std::array::from_fn(|ch| {
            let x = GUTTER + NAMES + COLUMN * (ch as f32 + 0.5);
            let ink = self.ink(ch);
            (px(x), if self.shown[ch] { ink } else { ink.opacity(0.35) })
        });
        let name = |name, top| print(name, 13.).absolute().left(px(GUTTER)).top(px(top));
        div()
            .relative()
            .pl(px(GUTTER + NAMES))
            .pb(px(32.))
            .child(parts::signal_lines(columns, px(38.)))
            .child(name("Range", 91.))
            .child(name("Offset", 183.))
            .child(div().flex().children((0..CHANNELS).map(|ch| self.input(ch, cx))))
    }

    /// Jack, range and offset of one channel.
    fn input(&self, channel: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let input = self.setup.inputs[channel];
        let range = if input.range < 1.0 {
            format!("{:.0} mV", input.range * 1000.0)
        } else {
            format!("{:.0} V", input.range)
        };
        let number = channel + 1;
        let on = self.shown[channel];
        div()
            .flex()
            .flex_col()
            .items_center()
            .w(px(COLUMN))
            .gap(px(12.))
            .child(
                button(format!("jack {number}"), format!("Show channel {number}"), on)
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(3.))
                    .rounded(px(8.))
                    .child(print(INPUTS[channel], 13.))
                    .child(parts::jack(on.then(|| channel_color(channel))))
                    .on_click(cx.listener(move |panel, _, _, cx| {
                        panel.toggle_channel(channel, cx);
                    })),
            )
            .child(self.knob(Knob::Range(channel), format!("Range of channel {number}"), range, cx))
            .child(self.knob(
                Knob::Offset(channel),
                format!("Offset of channel {number}"),
                format!("{:.1} V", input.offset + 0.0),
                cx,
            ))
    }

    /// A row of printed choices with a mark at the active one, like a switch.
    fn switch<const N: usize, F: Fn(&mut Self, usize) + Clone + 'static>(
        &self,
        name: &'static str,
        choices: [(&'static str, bool); N],
        choose: F,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<N, F> {
        let row = choices.into_iter().enumerate().map(|(i, (label, on))| {
            let choose = choose.clone();
            button(format!("{name} {label}"), format!("{name}: {label}"), on)
                .px(px(10.))
                .py(px(4.))
                .rounded(px(6.))
                .text_size(px(13.))
                .when(on, |s| s.bg(rgb(PRINT)).text_color(rgb(PANEL)))
                .child(label)
                .on_click(cx.listener(move |panel, _, _, cx| {
                    choose(panel, i);
                    cx.notify();
                }))
        });
        div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(5.))
            .child(print(name, 13.))
            .child(div().flex().gap(px(2.)).p(px(2.)).rounded(px(8.)).bg(rgb(SHADE)).children(row))
    }

    fn measurements(&self, state: &State) -> impl IntoElement + use<> {
        const HEAD: [&str; 6] = ["Vmin", "Vmax", "Vavg", "Vpp", "Vrms", "Freq"];
        let head = HEAD.map(|name| div().flex_1().text_right().text_color(rgb(FAINT)).child(name));
        let rows = (0..CHANNELS).filter(|ch| self.shown[*ch]).map(|ch| {
            let measured = state.trace.as_ref().map(|t| Measured::new(t, ch, &self.setup));
            let cells = measured.map_or(["-"; 6].map(str::to_owned), |m| {
                let volts = |v: Option<f32>| volts(v, m.clipped, 2);
                [
                    volts(Some(m.min)),
                    volts(Some(m.max)),
                    volts(m.mean),
                    volts(Some(m.peak_to_peak)),
                    volts(m.rms),
                    m.frequency.map_or("-".into(), |f| format!("{f:.1} Hz")),
                ]
            });
            let spoken = HEAD.iter().zip(&cells).map(|(name, value)| format!(", {name} {value}"));
            let spoken = format!("{}{}", INPUTS[ch], spoken.collect::<String>());
            let cell = |text| div().flex_1().text_right().child(SharedString::from(text));
            said(("channel", ch), spoken)
                .flex()
                .items_center()
                .py(px(5.))
                .border_t_1()
                .border_color(rgb(GROOVE))
                .child(
                    div()
                        .w(px(72.))
                        .flex()
                        .items_center()
                        .gap(px(9.))
                        .child(div().w(px(14.)).h(px(3.)).rounded_full().bg(channel_color(ch)))
                        .child(INPUTS[ch]),
                )
                .children(cells.map(cell))
        });
        div()
            .flex()
            .flex_col()
            .text_size(px(15.))
            .child(
                div().flex().pb(px(5.)).text_size(px(13.)).child(div().w(px(72.))).children(head),
            )
            .children(rows)
    }

    fn controls(&self, state: &State, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let recording = state.recording;
        let status = match recording {
            Some((seconds, pictures)) => {
                format!("{:02}:{:02}  {pictures} pictures", seconds / 60, seconds % 60)
            }
            None => "Ready to record".into(),
        };
        let time = format!("{} ms", self.setup.time_ms);
        div()
            .id("controls")
            .overflow_y_scroll()
            .on_scroll(cx.listener(|panel, _: &ScrollEvent, _, _| {
                panel.controls_scrolled = Some(Instant::now());
            }))
            .w(px(GUTTER + NAMES + COLUMN * CHANNELS as f32))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(22.))
            .child(self.inputs(cx))
            .child(
                section()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .child(print("Time", 13.))
                            .child(self.knob(Knob::Time, "Time".into(), time, cx)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(14.))
                            .child(
                                self.switch(
                                    "Width",
                                    [("x1", 0), ("x2", 1), ("x4", 2)]
                                        .map(|(l, i)| (l, self.setup.width == WIDTHS[i])),
                                    |panel, i| {
                                        if !panel.feed.recording() {
                                            panel.setup.width = WIDTHS[i];
                                        }
                                    },
                                    cx,
                                ),
                            )
                            .child(self.switch(
                                "View",
                                [("Split", !self.overlay), ("Overlay", self.overlay)],
                                |panel, i| panel.overlay = i == 1,
                                cx,
                            )),
                    ),
            )
            .child(
                section()
                    .items_center()
                    .gap(px(18.))
                    .child(
                        button("record", "Record", recording.is_some())
                            .rounded(px(13.))
                            .child(parts::key(recording.is_some()))
                            .on_click(cx.listener(|panel, _, _, cx| panel.toggle_recording(cx))),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(9.))
                            .child(
                                div().text_size(px(15.)).child(gpui::text!(id = "status", status)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap(px(8.))
                                    .child(
                                        small_key(
                                            "Hold",
                                            "Hold the picture",
                                            Some(self.held.is_some()),
                                        )
                                        .on_click(cx.listener(|p, _, _, cx| p.toggle_hold(cx))),
                                    )
                                    .child(
                                        small_key("Save picture", "Save the picture", None)
                                            .on_click(
                                                cx.listener(|p, _, _, cx| p.save_picture(cx)),
                                            ),
                                    ),
                            ),
                    ),
            )
            .child(section().child(
                div().flex_1().min_w_0().text_size(px(13.)).text_color(rgb(FAINT)).child(
                    "The Scope does not send its settings. Turn these knobs to the same Range, \
                     Offset and Time.",
                ),
            ))
    }
}

impl Drop for Panel {
    /// The window can close during a recording, or while a file is being written.
    fn drop(&mut self) {
        self.feed.stop_recording();
        self.saving.0 = None;
        for () in &self.saving.1 {}
    }
}

impl Render for Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state();
        // Over the screen only when there is nothing to see on it.
        let message = state.message(&self.setup).filter(|_| self.held.is_none());
        let (message, hint) = if state.trace.is_none() { (message, None) } else { (None, message) };
        let hint = hint.unwrap_or_default();
        let space = if hint.is_empty() || self.note.is_empty() { "" } else { " " };
        let note = format!("{hint}{space}{}", self.note);
        let screen = screen::Screen {
            trace: state.trace.clone(),
            setup: self.setup,
            shown: self.shown,
            overlay: self.overlay,
        };
        div()
            .id("labor-scope")
            .role(Role::Application)
            .aria_label("Labor Scope")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_mouse_move(cx.listener(|panel, event: &MouseMoveEvent, _, cx| {
                if event.pressed_button != Some(MouseButton::Left) {
                    panel.drag = None;
                }
                let Some(drag) = &mut panel.drag else { return };
                let pixels = if matches!(drag.knob, Knob::Offset(_)) { 3.0 } else { 14.0 };
                let turned = ((drag.from - event.position.y) / px(pixels)) as i32;
                let (knob, steps) = (drag.knob, turned - drag.turned);
                if steps != 0 {
                    drag.turned = turned;
                    panel.turn(knob, steps, cx);
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|panel, _: &MouseUpEvent, _, _| panel.drag = None),
            )
            .size_full()
            .font_family(FONT)
            .text_color(rgb(PRINT))
            .bg(rgb(PANEL))
            .flex()
            .child(cheek())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(title_bar(&state, window.is_maximized()))
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .flex()
                            .px(px(24.))
                            .pt(px(8.))
                            .pb(px(20.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(14.))
                                    .child(
                                        div()
                                            .relative()
                                            .flex_1()
                                            .min_h_0()
                                            .rounded(px(12.))
                                            .bg(gpui::black())
                                            .p(px(14.))
                                            .child(screen::paint(screen))
                                            .children(message.map(over_screen)),
                                    )
                                    .child(self.measurements(&state))
                                    .child(
                                        div()
                                            .min_h(px(18.))
                                            .text_size(px(13.))
                                            .text_color(rgb(ORANGE))
                                            .child(gpui::text!(id = "note", note)),
                                    ),
                            )
                            .child(self.controls(&state, cx)),
                    ),
            )
            .child(cheek())
    }
}

/// The side of the wooden case.
fn cheek() -> impl IntoElement {
    div().w(px(12.)).flex_none().h_full().bg(linear_gradient(
        180.,
        linear_color_stop(rgb(0xead7b8), 0.),
        linear_color_stop(rgb(0xd3b98f), 1.),
    ))
}

/// Name and connection, in the place of the title bar of Windows.
fn title_bar(state: &State, maximized: bool) -> impl IntoElement {
    let sign = |id: &'static str, sign: &'static str, area, hover: u32| {
        div()
            .id(id)
            .window_control_area(area)
            .w(px(46.))
            .h(px(32.))
            .flex()
            .items_center()
            .justify_center()
            .font_family(SIGNS)
            .text_size(px(10.))
            .hover(move |s| s.bg(rgb(hover)))
            .child(sign)
    };
    let size = if maximized { "\u{e923}" } else { "\u{e922}" };
    div()
        .flex()
        .flex_none()
        .child(
            div()
                .window_control_area(WindowControlArea::Drag)
                .flex_1()
                .flex()
                .items_center()
                .gap(px(8.))
                .pl(px(24.))
                .h(px(48.))
                .child(print("Scope Link", 19.).pr(px(14.)))
                .child(parts::led(state.connected().then_some(ORANGE)))
                .child(div().text_size(px(13.)).child(gpui::text!(id = "link", state.link_name()))),
        )
        .when(cfg!(windows), |s| {
            s.child(sign("minimize", "\u{e921}", WindowControlArea::Min, GROOVE))
                .child(sign("maximize", size, WindowControlArea::Max, GROOVE))
                .child(sign("close", "\u{e8bb}", WindowControlArea::Close, 0xc42b1c))
        })
}

fn over_screen(message: SharedString) -> impl IntoElement {
    div().absolute().inset_0().flex().items_center().justify_center().child(
        div()
            .max_w(px(420.))
            .px(px(20.))
            .py(px(14.))
            .rounded(px(8.))
            .bg(rgb(PANEL))
            .text_size(px(16.))
            .text_center()
            .child(gpui::text!(id = "message", message)),
    )
}

/// White text on the panel.
fn print(text: impl Into<SharedString>, points: f32) -> gpui::Div {
    div().text_size(px(points)).whitespace_nowrap().child(text.into())
}

/// A part of the controls, below a printed line.
fn section() -> gpui::Div {
    div().flex().ml(px(GUTTER)).pt(px(20.)).border_t_1().border_color(rgb(GROOVE))
}

/// Anything that can be pressed, by mouse, keyboard or screen reader.
fn button(
    id: impl Into<SharedString>,
    name: impl Into<SharedString>,
    on: impl Into<Option<bool>>,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id.into())
        .focusable()
        .tab_stop(true)
        .role(Role::Button)
        .aria_label(name)
        .when_some(on.into(), |s, on| s.aria_toggled(on.into()))
        .cursor_pointer()
        .border_1()
        .border_color(gpui::transparent_black())
        .focus_visible(|s| s.border_color(rgb(ORANGE)))
}

fn small_key(
    label: &'static str,
    name: &'static str,
    on: Option<bool>,
) -> gpui::Stateful<gpui::Div> {
    button(label, name, on)
        .px(px(12.))
        .py(px(6.))
        .rounded(px(8.))
        .bg(rgb(GROOVE))
        .text_size(px(13.))
        .when(on == Some(true), |s| s.bg(rgb(ORANGE)).text_color(rgb(PANEL)))
        .active(|s| s.opacity(0.7))
        .child(label)
}

/// Text that a screen reader can find.
fn said(id: impl Into<ElementId>, text: impl Into<SharedString>) -> gpui::Stateful<gpui::Div> {
    div().id(id.into()).role(Role::Label).aria_label(text)
}

fn saved_note(path: &Path, Recorded { pictures, torn, clipped }: Recorded) -> String {
    let mut note = format!("Saved {}", path.display());
    if torn > 0 {
        note += &format!(". {torn} of {pictures} changed while they were read");
    }
    if clipped > 0 {
        note += &format!(". {clipped} of {pictures} over the range: choose a larger one");
    }
    note
}

/// The first free name in the folder.
fn new_file(folder: &Path, kind: &str) -> io::Result<PathBuf> {
    std::fs::create_dir_all(folder)?;
    let mut names = (1..).map(|n| folder.join(format!("{kind} {n}.csv")));
    Ok(names.find(|path| !path.exists()).expect("the numbers do not run out"))
}

/// The position of this Time setting, or of the next one.
fn next_time(time_ms: u16) -> usize {
    TIMES.iter().position(|t| *t >= time_ms).unwrap_or(TIMES.len() - 1)
}

/// Opens the window and waits until it is closed. Files go to `folder`.
pub fn run(connection: Connection, setup: Setup, folder: Option<PathBuf>) -> io::Result<()> {
    let folder = folder
        .or_else(|| Some(dirs::document_dir()?.join("Labor Scope")))
        .ok_or_else(|| io::Error::other("No Documents folder found. Use --folder."))?;
    let failed = Rc::new(RefCell::new(None));
    let failure = failed.clone();
    gpui_platform::application().run(move |cx: &mut App| {
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::centered(None, size(px(1240.), px(800.)), cx)),
            window_min_size: Some(size(px(900.), px(560.))),
            titlebar: Some(gpui::TitlebarOptions {
                title: Some("Labor Scope".into()),
                appears_transparent: cfg!(windows),
                ..Default::default()
            }),
            ..Default::default()
        };
        let opening = cx.open_window(options, move |window, cx| {
            let panel = cx.new(|cx| Panel::new(connection, setup, folder, cx));
            let focus = panel.read(cx).focus.clone();
            window.focus(&focus, cx);
            panel
        });
        cx.spawn(async move |cx| {
            if let Err(e) = opening.await {
                *failure.borrow_mut() = Some(io::Error::other(e.to_string()));
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
        cx.activate(true);
    });
    failed.take().map_or(Ok(()), Err)
}
