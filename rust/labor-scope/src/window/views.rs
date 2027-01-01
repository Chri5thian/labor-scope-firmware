//! The Scope's screens besides the scope itself: what each shows at the left, and its own controls
//! at the right.

use gpui::{
    AnyElement, Context, CursorStyle, FontWeight, MouseButton, MouseDownEvent, MouseMoveEvent,
    Window, div, prelude::*, px, rgb,
};

use scope_meters::lissajous::AXES;

use super::{
    EDGE, FAINT, GROOVE, INPUTS, Knob, ORANGE, PANEL, PRINT, Panel, channel_color,
    feed::{Job, Readings, State},
    parts, plots, print, row, said, section, tip,
};
use crate::{
    settings::{STATES, Screen, Setting},
    trace::CHANNELS,
};

/// The screens of the window, in the order of the Scope's own menu.
pub const SCREENS: [(Screen, &str); 7] = [
    (Screen::Scope, "Scope"),
    (Screen::Lissajous, "Lissajous"),
    (Screen::Spectrum, "Spectrum"),
    (Screen::Voltmeter, "Voltmeter"),
    (Screen::Tuner, "Tuner"),
    (Screen::State, "State"),
    (Screen::Settings, "Settings"),
];
/// Columns of the Scope's spectrum.
const COLUMNS: f32 = scope_meters::spectrum::COLUMNS as f32;
const NUMBERS: [(&str, i16); CHANNELS] = [("CH 1", 0), ("CH 2", 1), ("CH 3", 2)];
const GRIDS: [(&str, i16); 4] = [("Off", 0), ("Cross", 1), ("Dots", 2), ("On", 3)];
const SWITCH: [(&str, i16); 2] = [("Off", 0), ("On", 1)];

/// Whether a screen shows something that is calculated from all samples.
pub fn measures(screen: Screen) -> bool {
    matches!(screen, Screen::Lissajous | Screen::Spectrum | Screen::Voltmeter | Screen::Tuner)
}

/// Which screen the window goes to when the Scope shows this one. It stays where it is for the menu
/// and the others that it does not have.
pub fn followed(screen: i16) -> Option<Screen> {
    SCREENS.into_iter().map(|(screen, _)| screen).find(|known| *known as i16 == screen)
}

/// Volts with three digits and always a sign, as on the Scope.
fn signed(volts: f32) -> String {
    // Adding zero turns -0 into 0.
    format!("{:+.3} V", (volts * 1000.).round() / 1000. + 0.)
}

fn cents(off: i32) -> String {
    if off == 0 { "0 cents".into() } else { format!("{off:+} cents") }
}

/// How far off a note is, in words.
fn off(by: i32) -> String {
    let how = match by {
        -5..=5 => "In tune",
        6.. => "Too high",
        _ => "Too low",
    };
    format!("{how}, {}", cents(by))
}

/// Small text that explains something.
fn hint(text: &'static str) -> gpui::Div {
    div().text_size(px(12.5)).text_color(rgb(FAINT)).child(text)
}

/// A part of a page, on the panel.
fn card(title: &'static str) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .flex_none()
        .gap(px(12.))
        .p(px(16.))
        .rounded(px(8.))
        .border_1()
        .border_color(rgb(EDGE))
        .bg(rgb(PANEL))
        .child(print(title, 13.).font_weight(FontWeight::MEDIUM))
}

/// What a control is for, with the control at the right.
fn line(name: &'static str, about: &'static str) -> gpui::Div {
    div().flex().items_center().gap(px(20.)).child(
        div().flex_1().min_w_0().flex().flex_col().child(print(name, 13.)).child(hint(about)),
    )
}

impl Panel {
    /// Opens a screen here and on the Scope.
    pub fn open(&mut self, screen: Screen, cx: &mut Context<Self>) {
        (self.screen, self.playback, self.asking) = (screen, false, None);
        // What was said about another screen is old.
        if !self.note.1 {
            self.note = ("".into(), false);
        }
        // Only the newest version 2 can open another one.
        if self.feed.state().complete() {
            self.set(Setting::Screen, screen as i16, cx);
        }
        cx.notify();
    }

    /// The seven screens, above the picture.
    pub fn tabs(&self, state: &State, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let plays = self.plays(state);
        let why = if state.connected() {
            "This needs the newest version 2 on the Labor Scope"
        } else {
            "There is no Scope yet"
        };
        let tabs = SCREENS.map(|(screen, name)| {
            let on = self.screen == screen;
            let can = screen == Screen::Scope || state.complete();
            let mark = match (on, plays) {
                (true, false) => rgb(ORANGE).into(),
                // The recording shows instead.
                (true, true) => rgb(GROOVE).into(),
                _ => gpui::transparent_black(),
            };
            super::button(format!("screen {name}"), format!("{name} screen"), on)
                .flex()
                .flex_col()
                .items_center()
                .px(px(10.))
                .pt(px(4.))
                .gap(px(4.))
                .rounded(px(5.))
                .text_color(rgb(if on { PRINT } else { FAINT }))
                .child(print(name, 13.).when(on, |s| s.font_weight(FontWeight::MEDIUM)))
                .child(div().w_full().h(px(2.)).rounded_full().bg(mark))
                .map(|s| {
                    if can {
                        s.hover(|s| s.text_color(rgb(PRINT)))
                            .on_click(cx.listener(move |panel, _, _, cx| panel.open(screen, cx)))
                    } else {
                        s.opacity(0.45).cursor_default().tooltip(tip(why))
                    }
                })
        });
        div().flex().flex_none().gap(px(4.)).ml(px(-10.)).children(tabs)
    }

    /// What the chosen screen shows, besides that of the scope.
    pub fn view(&self, state: &State, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let wide = window.viewport_size().width > px(1050.);
        let readings = state.readings.clone();
        match (self.screen, readings) {
            (Screen::Lissajous, Some(readings)) => self.figure(state, readings).into_any_element(),
            (Screen::Spectrum, Some(readings)) => {
                self.spectrum(state, readings, cx).into_any_element()
            }
            (Screen::Voltmeter, Some(readings)) => {
                self.voltmeter(state, &readings, wide, cx).into_any_element()
            }
            (Screen::Tuner, Some(readings)) => self.tuner(state, &readings, cx).into_any_element(),
            (Screen::State, _) => self.states(state, wide, cx).into_any_element(),
            (Screen::Settings, _) => self.settings(state, cx).into_any_element(),
            _ => div().into_any_element(),
        }
    }

    /// The controls of the chosen screen, besides those of the scope.
    pub fn view_controls(&self, state: &State, cx: &mut Context<Self>) -> Vec<AnyElement> {
        match self.screen {
            Screen::Lissajous => vec![
                self.inputs(state, true, cx).into_any_element(),
                self.figure_controls(state, cx).into_any_element(),
            ],
            Screen::Spectrum => vec![
                section()
                    .gap(px(6.))
                    .child(self.jacks(cx))
                    .child(self.coupling(state, cx))
                    .into_any_element(),
                self.spectrum_controls(state, cx).into_any_element(),
            ],
            Screen::Voltmeter => {
                let mode = [("Mean", 0), ("RMS", 1)];
                let mode = self.setting(state, "Value", Setting::VoltmeterMode, mode, cx);
                let channel = self.channel(state, Setting::VoltmeterChannel, cx);
                let about = "Mean is the average, as for a control voltage. RMS tells how strong a \
                             sound is. Coupling does not count here.";
                vec![
                    section()
                        .gap(px(8.))
                        .child(channel)
                        .child(row("Value").child(mode.flex_1()))
                        .child(hint(about).pt(px(4.)))
                        .into_any_element(),
                ]
            }
            Screen::Tuner => {
                let about = "The tuner needs a signal that goes below -1 V. AC coupling helps when \
                             all of it is above zero.";
                vec![
                    section()
                        .child(self.channel(state, Setting::TunerChannel, cx))
                        .into_any_element(),
                    section()
                        .gap(px(6.))
                        .child(heads([true; CHANNELS]))
                        .child(self.coupling(state, cx))
                        .child(hint(about).pt(px(4.)))
                        .into_any_element(),
                ]
            }
            Screen::State => vec![
                section()
                    .gap(px(8.))
                    .child(hint(
                        "A state keeps how the screens from Scope to Tuner are set, and which of \
                         them was open. Loading one opens that screen again.",
                    ))
                    .child(hint("What the Settings screen has is not in a state."))
                    .into_any_element(),
            ],
            _ => vec![
                section()
                    .gap(px(8.))
                    .child(hint(
                        "Calibrating and the factory reset are only on the Scope itself. Hold its \
                         knob for the menu, and choose Settings.",
                    ))
                    .into_any_element(),
            ],
        }
    }

    fn channel(&self, state: &State, setting: Setting, cx: &mut Context<Self>) -> gpui::Div {
        row("Channel").child(self.setting(state, "Channel", setting, NUMBERS, cx).flex_1())
    }

    /// Which channels go right and up.
    fn axes(&self, state: &State) -> [usize; 2] {
        let pair = self.value(state, Setting::LissajousAxes).clamp(0, 2);
        AXES[pair as usize].map(usize::from)
    }

    /// The channels above the knobs of the figure, with a plug in the two that it has.
    pub fn figure_heads(&self, state: &State) -> gpui::Div {
        let axes = self.axes(state);
        heads(std::array::from_fn(|ch| axes.contains(&ch)))
    }

    fn figure(
        &self,
        state: &State,
        readings: std::sync::Arc<Readings>,
    ) -> impl IntoElement + use<> {
        let axis = |ch: usize, name| {
            let range = self.value(state, Setting::LissajousRange(ch as u8));
            (ch, format!("{name}  {}   {}/div", INPUTS[ch], Knob::Range(0).text(range, 1)))
        };
        let [x, y] = self.axes(state);
        said("figure", format!("Channel {} against channel {}", y + 1, x + 1)).size_full().child(
            plots::figure(plots::Figure {
                readings,
                lines: self.value(state, Setting::LissajousDraw) != 0,
                grid: self.value(state, Setting::LissajousGrid),
                axes: [axis(x, "X"), axis(y, "Y")],
                time: format!("{} ms", self.value(state, Setting::LissajousTime)),
            }),
        )
    }

    fn figure_controls(&self, state: &State, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let axes = [("X1 Y2", 0), ("X1 Y3", 1), ("X2 Y3", 2)];
        let axes = self.setting(state, "Axes", Setting::LissajousAxes, axes, cx);
        let draw = [("Dots", 0), ("Lines", 1)];
        let draw = self.setting(state, "Draw", Setting::LissajousDraw, draw, cx);
        let grid = self.setting(state, "Grid", Setting::LissajousGrid, GRIDS, cx);
        let knob = self.setting(state, "Scope knob", Setting::LissajousChannel, NUMBERS, cx);
        div()
            .child(self.time_and(state, Knob::FigureTime, [("Axes", axes), ("Draw", draw)], cx))
            .child(
                section()
                    .gap(px(6.))
                    .child(row("Grid").child(grid.flex_1()))
                    .child(
                        row("Knob").child(
                            div()
                                .id("knob of the Scope")
                                .flex_1()
                                .tooltip(tip("The channel that the knob on the Scope sets"))
                                .child(knob),
                        ),
                    )
                    .child(
                        hint(
                            "One channel goes right, the other up. The figure stands still when \
                             the two are in tune.",
                        )
                        .pt(px(4.)),
                    ),
            )
    }

    fn scales(&self, state: &State) -> plots::Scales {
        plots::Scales {
            log: self.value(state, Setting::SpectrumFrequency) != 0,
            max: self.value(state, Setting::SpectrumMax).max(1500) as f32,
            decibel: self.value(state, Setting::SpectrumScale) != 0,
            top: self.value(state, Setting::SpectrumTop).max(1) as f32,
        }
    }

    fn spectrum_channel(&self, state: &State) -> usize {
        self.value(state, Setting::SpectrumChannel).clamp(0, 2) as usize
    }

    /// The column of the cursor of the Scope, once it was moved.
    fn cursor(&self, state: &State) -> Option<u8> {
        let column = self.value(state, Setting::SpectrumCursor);
        (1..COLUMNS as i16).contains(&column).then_some(column as u8)
    }

    fn spectrum(
        &self,
        state: &State,
        readings: std::sync::Arc<Readings>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let drawing = plots::Spectrum {
            readings,
            scales: self.scales(state),
            shown: self.shown,
            chosen: self.spectrum_channel(state),
            grid: self.value(state, Setting::SpectrumGrid) != 0,
            cursor: self.cursor(state),
            mouse: self.mouse,
            plot: self.plot.clone(),
        };
        said("spectrum", "Spectrum")
            .size_full()
            .cursor(CursorStyle::Crosshair)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|panel, event: &MouseDownEvent, _, cx| {
                    let column = (panel.across(event.position.x) as f32 * COLUMNS) as i16;
                    panel.set(Setting::SpectrumCursor, column.min(COLUMNS as i16 - 1), cx);
                }),
            )
            .on_mouse_move(cx.listener(|panel, event: &MouseMoveEvent, _, cx| {
                panel.mouse = Some(event.position);
                cx.notify();
            }))
            .on_hover(cx.listener(|panel, over: &bool, _, cx| {
                if !over {
                    panel.mouse = None;
                    cx.notify();
                }
            }))
            .child(plots::spectrum(drawing))
    }

    fn spectrum_controls(&self, state: &State, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let height = [("Volts", 0), ("dB", 1)];
        let height = self.setting(state, "Height", Setting::SpectrumScale, height, cx);
        let scale = [("Linear", 0), ("Log", 1)];
        let scale = self.setting(state, "Frequency", Setting::SpectrumFrequency, scale, cx);
        let max = [("1.5", 1500), ("3", 3000), ("6", 6000), ("12", 12_000), ("24", 24_000)];
        let max = self.setting(state, "Up to, in kHz", Setting::SpectrumMax, max, cx);
        let block = [("256", 256), ("512", 512), ("1024", 1024), ("2048", 2048), ("4096", 4096)];
        let block = self.setting(state, "Block size", Setting::SpectrumBlock, block, cx);
        let grid = self.setting(state, "Grid", Setting::SpectrumGrid, SWITCH, cx);
        let decibel = self.value(state, Setting::SpectrumScale) != 0;
        let top = self.knob(state, Knob::Top, "Volts at the top".into(), cx);
        let top = div().when(decibel, |s| s.opacity(0.4)).child(top);
        div()
            .child(
                section()
                    .gap(px(6.))
                    .child(self.channel(state, Setting::SpectrumChannel, cx))
                    .child(
                        row("Height")
                            .child(height.flex_1())
                            .child(print("Top", 12.5).pl(px(14.)).pr(px(6.)).text_color(rgb(FAINT)))
                            .child(top),
                    ),
            )
            .child(
                section()
                    .gap(px(6.))
                    .child(row("Scale").child(scale.flex_1()))
                    .child(row("Max kHz").child(max.flex_1()))
                    .child(row("Block").child(block.flex_1()))
                    .child(row("Grid").child(grid.flex_1()))
                    .child(
                        hint(
                            "A larger block tells frequencies that are close together apart, but \
                             follows slower. Click in the picture to set the cursor.",
                        )
                        .pt(px(4.)),
                    ),
            )
    }

    /// The peak of each channel, and what it has at the cursor.
    pub fn peaks(&self, state: &State) -> Option<impl IntoElement + use<>> {
        let readings = state.readings.as_ref()?;
        let (scales, cursor) = (self.scales(state), self.cursor(state));
        let cells = |ch: usize| {
            let amplitudes = &readings.amplitudes[ch];
            let peak = amplitudes.peak();
            let there = cursor.and_then(|column| scales.in_column(amplitudes, column));
            [
                peak.map(|(hertz, _)| format!("{hertz:.1} Hz")),
                peak.map(|(_, volts)| scales.level(volts)),
                cursor.map(|column| format!("{:.0} Hz", scales.hertz(scales.place(column)))),
                there.map(|volts| scales.level(volts)),
            ]
            .map(|text| text.unwrap_or("-".into()))
        };
        const HEAD: [&str; 4] = ["Peak", "Level", "Cursor", "Level there"];
        let shown = (0..CHANNELS).filter(|ch| self.shown[*ch]);
        Some(super::table("Spectrum", HEAD, shown.map(|ch| (ch, cells(ch)))))
    }

    fn voltmeter(
        &self,
        state: &State,
        readings: &Readings,
        wide: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let rms = self.value(state, Setting::VoltmeterMode) != 0;
        let chosen = self.value(state, Setting::VoltmeterChannel);
        let (levels, kind) = if rms { (&readings.rms, "RMS") } else { (&readings.mean, "Mean") };
        let rows = (0..CHANNELS).map(|ch| {
            let (level, on) = (levels[ch], ch as i16 == chosen);
            let [now, min, max] = [level.now, level.min, level.max].map(signed);
            let spoken = format!("Channel {}: {kind} {now}, lowest {min}, highest {max}", ch + 1);
            let extreme = |name, value: String| {
                div()
                    .flex()
                    .gap(px(14.))
                    .child(print(name, 13.).w(px(32.)).text_color(rgb(FAINT)))
                    .child(print(value, 15.))
            };
            let row = super::button(format!("voltmeter {ch}"), spoken, on)
                .relative()
                .flex_1()
                .flex()
                .items_center()
                .px(px(28.))
                .when(on, |s| s.bg(rgb(0x10151a)))
                .hover(|s| s.bg(rgb(0x10151a)))
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .top(px(0.))
                        .bottom(px(0.))
                        .w(px(3.))
                        .when(on, |s| s.bg(channel_color(ch))),
                )
                .child(
                    div()
                        .w(px(if wide { 110. } else { 64. }))
                        .flex_none()
                        .child(print(INPUTS[ch], 15.).text_color(channel_color(ch)))
                        .child(print(kind, 12.5).text_color(rgb(FAINT))),
                )
                .child(print(now, if wide { 64. } else { 40. }).flex_1().text_color(rgb(if on {
                    PRINT
                } else {
                    FAINT
                })))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .items_end()
                        .child(extreme("Max", max))
                        .child(extreme("Min", min)),
                )
                .on_click(cx.listener(move |panel, _, _, cx| {
                    panel.set(Setting::VoltmeterChannel, ch as i16, cx);
                }));
            // Its own border is for the keyboard.
            let line = (ch > 0).then(|| div().h(px(1.)).bg(rgb(EDGE)));
            div().flex_1().flex().flex_col().children(line).child(row)
        });
        div().size_full().flex().flex_col().children(rows)
    }

    fn tuner(
        &self,
        state: &State,
        readings: &Readings,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let chosen = self.value(state, Setting::TunerChannel).clamp(0, 2) as usize;
        let note = readings.notes[chosen].as_ref();
        let large = match note {
            Some(note) => div()
                .flex()
                .flex_col()
                .items_center()
                .child(
                    print(note.name.clone(), 104.)
                        .line_height(px(112.))
                        .text_color(rgb(plots::tuned(note.cents))),
                )
                .child(print(format!("{:.1} Hz", note.hertz), 22.))
                .child(print(off(note.cents), 14.).pt(px(4.)).text_color(rgb(FAINT))),
            None => div()
                .flex()
                .flex_col()
                .items_center()
                .child(print("-", 104.).line_height(px(112.)).text_color(rgb(GROOVE)))
                .child(print("No note", 22.))
                .child(
                    print("It needs a signal that goes below -1 V.", 14.)
                        .pt(px(4.))
                        .text_color(rgb(FAINT)),
                ),
        };
        let spoken = match note {
            Some(note) => {
                format!("Channel {}: {}, {}", chosen + 1, note.name, off(note.cents))
            }
            None => format!("Channel {}: no note", chosen + 1),
        };
        let others = (0..CHANNELS).filter(|ch| *ch != chosen).map(|ch| {
            let note = readings.notes[ch].as_ref();
            let name = note.map_or("-".into(), |note| note.name.clone());
            let about = note.map_or("No note".into(), |note| {
                format!("{}   {:.1} Hz", cents(note.cents), note.hertz)
            });
            super::button(
                format!("tuner {ch}"),
                format!("Channel {}: {name}, {about}. Tune this one", ch + 1),
                None,
            )
            .flex_1()
            .flex()
            .items_center()
            .gap(px(16.))
            .px(px(20.))
            .py(px(12.))
            .hover(|s| s.bg(rgb(0x10151a)))
            .child(print(INPUTS[ch], 13.).text_color(channel_color(ch)))
            .child(print(name, 24.))
            .child(print(about, 12.5).text_color(rgb(FAINT)))
            .on_click(cx.listener(move |panel, _, _, cx| {
                panel.set(Setting::TunerChannel, ch as i16, cx);
            }))
        });
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                said("tuned", spoken)
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .absolute()
                            .top(px(8.))
                            .left(px(12.))
                            .child(print(INPUTS[chosen], 12.).text_color(channel_color(chosen))),
                    )
                    .child(plots::dial(note.map(|note| note.cents)))
                    .child(large.mt(px(-28.))),
            )
            .child(div().h(px(1.)).bg(rgb(EDGE)))
            .child(div().flex().flex_none().children(others))
    }

    /// The eight states of the Scope.
    fn states(
        &self,
        state: &State,
        wide: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let filled = state.device().map_or(0, |device| device.states);
        let cards: Vec<_> = (0..STATES)
            .map(|slot| {
                let (full, asks) = (filled >> slot & 1 == 1, self.asking == Some(slot));
                let keys = if asks {
                    [
                        key(slot, "Replace", "Replace state")
                            .bg(rgb(ORANGE))
                            .text_color(rgb(PANEL))
                            .on_click(cx.listener(move |p, _, _, cx| p.save_state(slot, cx))),
                        key(slot, "Cancel", "Keep state").on_click(cx.listener(|p, _, _, cx| {
                            p.asking = None;
                            cx.notify();
                        })),
                    ]
                } else {
                    [
                        key(slot, "Load", "Load state")
                            .when(!full, |s| s.opacity(0.35).cursor_default())
                            .when(full, |s| {
                                s.on_click(cx.listener(move |p, _, _, cx| {
                                    p.state_job(Job::Load(slot), cx);
                                }))
                            }),
                        key(slot, "Save", "Save state")
                            .on_click(cx.listener(move |p, _, _, cx| p.ask_state(slot, full, cx))),
                    ]
                };
                let status = match (asks, full) {
                    (true, _) => "Replace what it has?",
                    (_, true) => "In use",
                    _ => "Empty",
                };
                let number = slot + 1;
                div()
                    .flex()
                    .flex_col()
                    .justify_between()
                    .gap(px(14.))
                    .p(px(16.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(rgb(if asks { ORANGE } else { EDGE }))
                    .bg(rgb(PANEL))
                    .child(
                        said(("state", slot as usize), format!("State {number}: {status}"))
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        print(number.to_string(), 30.).text_color(rgb(if full {
                                            PRINT
                                        } else {
                                            FAINT
                                        })),
                                    )
                                    .child(parts::led(full.then_some(ORANGE))),
                            )
                            .child(print(status, 12.5).text_color(rgb(if asks {
                                ORANGE
                            } else {
                                FAINT
                            }))),
                    )
                    .child(div().flex().gap(px(6.)).children(keys))
            })
            .collect();
        div()
            .id("states")
            .size_full()
            .overflow_y_scroll()
            .child(div().grid().grid_cols(if wide { 4 } else { 2 }).gap(px(12.)).children(cards))
    }

    /// Saves in an empty state, and asks first for one that has something.
    fn ask_state(&mut self, slot: u8, full: bool, cx: &mut Context<Self>) {
        if full {
            self.asking = Some(slot);
            cx.notify();
        } else {
            self.save_state(slot, cx);
        }
    }

    fn save_state(&mut self, slot: u8, cx: &mut Context<Self>) {
        self.asking = None;
        self.state_job(Job::Save(slot), cx);
    }

    fn state_job(&mut self, job: Job, cx: &mut Context<Self>) {
        if self.running {
            let why =
                "Not while recording: the Scope misses samples when it saves or loads a state.";
            self.note = (why.into(), true);
        } else {
            self.feed.ask(job);
        }
        cx.notify();
    }

    /// What the Settings screen of the Scope has, besides what only its own knob can do.
    fn settings(&self, state: &State, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let knobs = [
            (Knob::Brightness, "Brightness"),
            (Knob::Dim, "Dim after"),
            (Knob::ScreenSaver, "Screen saver after"),
        ]
        .map(|(knob, name)| {
            div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .child(print(name, 12.5).text_color(rgb(FAINT)))
                .child(self.knob(state, knob, name.into(), cx))
        });
        let fine = self.setting(state, "Fine time", Setting::FineTime, SWITCH, cx);
        let free =
            [("100 ms", 0), ("200 ms", 1), ("500 ms", 2), ("1 s", 3), ("2 s", 4), ("Never", 5)];
        let free = self.setting(state, "Trigger off from", Setting::NoTrigger, free, cx);
        let width = [("x1", 128), ("x2", 256), ("x4", 512)];
        let width = self.setting(state, "Scope width", Setting::Width, width, cx);
        let device = state.device().unwrap_or_default();
        let board = match device.board {
            0 => "Unknown".into(),
            board => board.to_string(),
        };
        let fact = |id: &'static str, name: &'static str, value: String| {
            said(id, format!("{name}: {value}"))
                .flex()
                .gap(px(12.))
                .child(print(name, 13.).text_color(rgb(FAINT)))
                .child(print(value, 13.))
        };
        div().id("settings").size_full().overflow_y_scroll().child(
            div()
                .max_w(px(900.))
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(card("Display of the Scope").child(div().flex().children(knobs)))
                .child(
                    card("Scope screen")
                        .child(
                            line("Fine time", "The Time knob goes through every millisecond.")
                                .child(fine.w(px(150.))),
                        )
                        .child(
                            line(
                                "Trigger off from",
                                "From this Time on it draws without a trigger.",
                            )
                            .child(free.w(px(330.))),
                        )
                        .child(
                            line("Width", "How much of the signal one picture has.")
                                .child(width.w(px(150.))),
                        ),
                )
                .child(
                    card("About this Scope").child(
                        div()
                            .flex()
                            .gap(px(40.))
                            .child(fact("hardware", "Hardware version", board))
                            .child(fact(
                                "firmware",
                                "Firmware version",
                                format!("{}.{}", device.version[0], device.version[1]),
                            )),
                    ),
                ),
        )
    }
}

/// A key of one of the states.
fn key(slot: u8, label: &'static str, name: &'static str) -> gpui::Stateful<gpui::Div> {
    let id = format!("{label} {slot}");
    super::numbered_key(id, label, format!("{name} {}", slot + 1), None).flex_1()
}

/// The names of the channels above a row for each of them.
fn heads(lit: [bool; CHANNELS]) -> gpui::Div {
    let heads = (0..CHANNELS).map(|ch| {
        div()
            .flex_1()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(4.))
            .py(px(4.))
            .text_color(rgb(if lit[ch] { PRINT } else { FAINT }))
            .child(parts::jack(lit[ch].then(|| channel_color(ch))))
            .child(print(INPUTS[ch], 13.))
    });
    div().flex().pl(px(super::NAMES)).children(heads)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goes_along_with_the_screens_it_has() {
        assert_eq!(followed(Screen::Tuner as i16), Some(Screen::Tuner));
        for other in [Screen::Menu, Screen::Calibration, Screen::ScreenSaver, Screen::Welcome] {
            assert_eq!(followed(other as i16), None);
        }
        assert_eq!(followed(0), None, "the first version 2 does not say");
        let needed: Vec<_> = SCREENS.into_iter().filter(|(s, _)| measures(*s)).collect();
        assert_eq!(needed.len(), 4);
    }

    #[test]
    fn says_volts_and_cents() {
        assert_eq!(
            [signed(-0.0001), signed(3.3), signed(-12.0456)],
            ["+0.000 V", "+3.300 V", "-12.046 V"]
        );
        assert_eq!(
            [off(0), off(-4), off(20), off(-6)],
            ["In tune, 0 cents", "In tune, -4 cents", "Too high, +20 cents", "Too low, -6 cents"]
        );
    }
}
