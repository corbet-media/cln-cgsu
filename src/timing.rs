//! Every time, view, mark, and caption of the demo film, computed here from the brief,
//! recorded session, and resolved `cds` descriptions.

use std::collections::BTreeMap;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde::{Deserialize, Serialize};

use crate::brief::{Brief, Do, Show, Step};
use crate::screen::{Cells, Emulator, Screen, changed};
use crate::session::{Recording, Rect, Session, Spot, TerminalStep, WebStep};
use crate::style::ResolvedDemoStyle;
use crate::{Refusal, Result};

const WORD: f64 = 0.35;
const LEAST: f64 = 1.2;
pub const LONGEST_WAIT: f64 = 0.8;
pub const READABLE: f64 = 26.0;

const LEAD: f64 = 0.6;
const TAIL: f64 = 0.6;
const BETWEEN: f64 = 0.2;
const KEY: f64 = 0.065;
const ENTER: f64 = 0.35;
const POINTER: f64 = 0.7;
const CAMERA_IN: f64 = 0.9;
const CAMERA_OUT: f64 = 0.7;
const ZOOM_MOST: f64 = 2.5;
const ZOOM: f64 = 1.45;

pub fn reading(words: usize) -> f64 {
    (words as f64 * WORD).max(LEAST)
}

fn ms(t: f64) -> f64 {
    (t * 1000.0).round() / 1000.0
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct View {
    pub x: f64,
    pub y: f64,
    pub s: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Move {
    pub from: f64,
    pub to: f64,
    pub a: View,
    pub b: View,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Text {
    pub from: f64,
    pub to: f64,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Span {
    pub from: f64,
    pub to: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct At<T> {
    pub at: f64,
    pub v: T,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Travel {
    pub from: f64,
    pub to: f64,
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Click {
    pub at: f64,
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Overlay {
    pub from: f64,
    pub to: f64,
    pub picture: usize,
    pub rect: Rect,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Window {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub title: f64,
    pub pad: f64,
    pub font: f64,
    pub cell_w: f64,
    pub cell_h: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Said {
    pub step: String,
    pub words: usize,
    pub seconds: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Looked {
    pub step: String,
    pub px: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StepMark {
    pub id: String,
    pub from: f64,
    pub to: f64,
    pub words: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClickMark {
    pub id: String,
    pub at: f64,
    pub target: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetSize {
    pub step: String,
    pub min_px: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub width: u32,
    pub height: u32,
    pub seconds: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    pub area: f64,
    pub window: Option<Window>,
    pub screens: Vec<At<Screen>>,
    pub pages: Vec<At<usize>>,
    pub overlays: Vec<Overlay>,
    pub pointer: Vec<Travel>,
    pub clicks: Vec<Click>,
    pub keys: Vec<Text>,
    pub cuts: Vec<Span>,
    #[serde(default)]
    pub cut_points_s: Vec<f64>,
    pub camera: Vec<Move>,
    pub sentences: Vec<Text>,
    pub said: Vec<Said>,
    pub looked: Vec<Looked>,
    pub step_marks: Vec<StepMark>,
    pub click_marks: Vec<ClickMark>,
    pub target_sizes: Vec<TargetSize>,
    pub poster: f64,
}

type Look = Option<(Rect, f64)>;

struct Film {
    t: f64,
    plan: Plan,
    view: View,
    readable_px: f64,
    key_s: f64,
    enter_s: f64,
    pointer_s: f64,
    camera_in_s: f64,
    camera_out_s: f64,
    time_scale: f64,
    stillness_factor: f64,
    allow_camera_move: bool,
    allow_pointer_arc: bool,
}

impl Film {
    fn whole(&self) -> View {
        View {
            x: f64::from(self.plan.width) / 2.0,
            y: self.plan.area / 2.0,
            s: 1.0,
        }
    }

    fn frame(&self, rect: Rect, text: f64) -> View {
        if !self.allow_camera_move {
            return self.whole();
        }
        let (aw, ah) = (f64::from(self.plan.width), self.plan.area);
        let fit = (aw / (rect.w + 48.0))
            .min(ah / (rect.h + 48.0))
            .clamp(1.0, ZOOM_MOST);
        let need = self.readable_px / text.max(1.0);
        let s = need.max(ZOOM).min(fit);
        if s < 1.05 {
            return self.whole();
        }
        let inside = |c: f64, size: f64| c.clamp(size / (2.0 * s), size - size / (2.0 * s));
        let cx = if rect.w * s > aw {
            rect.x + aw / (2.0 * s)
        } else {
            rect.x + rect.w / 2.0
        };
        View {
            x: inside(cx, aw),
            y: inside(rect.y + rect.h / 2.0, ah),
            s,
        }
    }

    fn move_to(&mut self, view: View, seconds: f64) {
        if !self.allow_camera_move {
            return;
        }
        if view != self.view {
            self.plan.camera.push(Move {
                from: ms(self.t),
                to: ms(self.t + seconds),
                a: self.view,
                b: view,
            });
            self.view = view;
            self.t += seconds;
        }
    }

    fn wait(&mut self, seconds: f64) {
        let scaled = seconds / self.time_scale;
        let shown = (scaled.min(LONGEST_WAIT) * 10.0).round() / 10.0;
        if scaled > LONGEST_WAIT {
            let from = ms(self.t);
            let to = ms(self.t + shown + 0.4);
            self.plan.cuts.push(Span { from, to });
            self.plan.cut_points_s.push(from);
            self.plan.cut_points_s.push(to);
        }
        self.t += shown;
    }

    fn key(&mut self, text: String) {
        self.plan.keys.push(Text {
            from: ms(self.t),
            to: ms(self.t + 0.9),
            text,
        });
        self.t += 0.5 / self.time_scale;
    }

    fn page(&mut self, picture: usize) {
        self.plan.pages.push(At {
            at: ms(self.t),
            v: picture,
        });
    }

    fn read(&mut self, step: &Step, sentence: Option<&str>, from: f64, look: Look) {
        self.t += 0.2 * self.stillness_factor;
        if let Some((rect, text)) = look {
            let view = self.frame(rect, text);
            self.move_to(view, self.camera_in_s);
            self.plan.looked.push(Looked {
                step: step.id.clone(),
                px: (text * view.s * 10.0).round() / 10.0,
            });
        }
        let words = sentence.map_or(0, |s| s.split_whitespace().count());
        let hold = step.hold.unwrap_or(0.0);
        self.t += reading(words).max(hold);
        if let Some(text) = sentence {
            self.plan.sentences.push(Text {
                from: ms(from),
                to: ms(self.t),
                text: text.to_owned(),
            });
            self.plan.said.push(Said {
                step: step.id.clone(),
                words,
                seconds: ms(self.t) - ms(from),
            });
        }
    }
}

fn band(height: u32) -> f64 {
    (f64::from(height) * 0.17).round()
}

const MAX_FONT_1080: f64 = 36.0;

fn window(
    width: u32,
    area: f64,
    w: f64,
    h: f64,
    most: Option<f64>,
    density_scale: f64,
) -> (f64, Window) {
    let title = (area * 0.055 * density_scale).round();
    let pad = (area * 0.018 * density_scale).round();
    let inner_w = f64::from(width) * 0.92 - 2.0 * pad;
    let inner_h = area * 0.9 - title - 2.0 * pad;
    let scale = (inner_w / w).min(inner_h / h);
    let scale = most.map_or(scale, |m| scale.min(m));
    let (ww, wh) = (w * scale + 2.0 * pad, h * scale + title + 2.0 * pad);
    let window = Window {
        x: ((f64::from(width) - ww) / 2.0).round(),
        y: ((area - wh) / 2.0).round(),
        w: ww,
        h: wh,
        title,
        pad,
        font: 0.0,
        cell_w: 0.0,
        cell_h: 0.0,
    };
    (scale, window)
}

/// The width of a letter in em where the face is not at hand.
const CELL_W: f64 = 0.602;
const CELL_H: f64 = 1.3;

struct Terminal {
    screen: Emulator,
    window: Window,
}

impl Terminal {
    fn rect(&self, cells: Cells) -> Rect {
        let w = self.window;
        Rect {
            x: w.x + w.pad + cells.x as f64 * w.cell_w,
            y: w.y + w.title + w.pad + cells.y as f64 * w.cell_h,
            w: cells.w as f64 * w.cell_w,
            h: cells.h as f64 * w.cell_h,
        }
    }

    fn show(&mut self, film: &mut Film) {
        let at = ms(film.t);
        let screen = self.screen.screen();
        match film.plan.screens.last_mut() {
            Some(last) if last.at == at => last.v = screen,
            _ => film.plan.screens.push(At { at, v: screen }),
        }
    }

    fn step(&mut self, film: &mut Film, step: &Step, record: &TerminalStep) -> Look {
        let before = self.screen.grid();
        match step.action {
            Do::Type => {
                for echo in &record.typed {
                    film.t += film.key_s;
                    self.screen.feed(echo);
                    self.show(film);
                }
                film.t += film.enter_s;
                film.plan.click_marks.push(ClickMark {
                    id: step.id.clone(),
                    at: ms(film.t),
                    target: Some("Enter".to_owned()),
                });
            }
            Do::Press => {
                film.key(step.keys.join(" "));
                film.plan.click_marks.push(ClickMark {
                    id: step.id.clone(),
                    at: ms(film.t),
                    target: Some(step.keys.join("+")),
                });
            }
            _ => {}
        }
        let mut last = 0;
        for (at, text) in &record.output {
            let gap = f64::from(at.saturating_sub(last)) / 1000.0;
            if gap >= 0.15 {
                film.wait(gap);
                last = *at;
            }
            self.screen.feed(text);
            self.show(film);
        }
        film.t += 0.2;
        let cells = match &step.look {
            Some(text) => self.screen.find(text),
            None => changed(&before, &self.screen.grid()),
        };
        cells.map(|c| (self.rect(c), self.window.font))
    }
}

struct Page {
    window: Window,
    scale: f64,
    pointer: (f64, f64),
}

impl Page {
    fn rect(&self, rect: Rect) -> Rect {
        let w = self.window;
        Rect {
            x: w.x + w.pad + rect.x * self.scale,
            y: w.y + w.title + w.pad + rect.y * self.scale,
            w: rect.w * self.scale,
            h: rect.h * self.scale,
        }
    }

    fn spot(&self, spot: Spot) -> (Rect, f64) {
        (self.rect(spot.rect), spot.text * self.scale)
    }

    fn step(&mut self, film: &mut Film, step: &Step, record: &WebStep, pictures: usize) -> Look {
        film.page(pictures);
        match step.action {
            Do::Press => film.key(step.keys.join(" ")),
            Do::Open => film.key(step.address.clone().unwrap_or_default()),
            _ => {}
        }
        if let Some(css_target) = record.target {
            film.plan.target_sizes.push(TargetSize {
                step: step.id.clone(),
                min_px: css_target.w.min(css_target.h),
            });
            let target = self.rect(css_target);
            let to = (
                target.x + (target.w / 2.0).min(80.0),
                target.y + target.h / 2.0,
            );
            if film.allow_pointer_arc {
                film.plan.pointer.push(Travel {
                    from: ms(film.t),
                    to: ms(film.t + film.pointer_s),
                    x0: self.pointer.0,
                    y0: self.pointer.1,
                    x1: to.0,
                    y1: to.1,
                });
                film.t += film.pointer_s + 0.15;
            }
            self.pointer = to;
            let click_at = ms(film.t);
            film.plan.clicks.push(Click {
                at: click_at,
                x: to.0,
                y: to.1,
            });
            film.plan.click_marks.push(ClickMark {
                id: step.id.clone(),
                at: click_at,
                target: step.on.clone(),
            });
            film.t += 0.2;
            let first = film.plan.overlays.len();
            for i in 0..record.typed.len() {
                film.t += film.key_s;
                if let Some(last) = film.plan.overlays[first..].last_mut() {
                    last.to = ms(film.t);
                }
                film.plan.overlays.push(Overlay {
                    from: ms(film.t),
                    to: ms(film.t),
                    picture: pictures + 2 + i,
                    rect: target,
                });
            }
            film.t += 0.25;
            film.wait(f64::from(record.waited) / 1000.0);
            if let Some(last) = film.plan.overlays[first..].last_mut() {
                last.to = ms(film.t);
            }
        } else {
            film.wait(f64::from(record.waited) / 1000.0);
        }
        film.t += 0.15;
        if step.action == Do::Open {
            film.plan.cut_points_s.push(ms(film.t));
        }
        film.page(pictures + 1);
        record.look.map(|spot| self.spot(spot))
    }
}

/// Lays the film out from the brief, session, optional language, optional script lines, and
/// resolved `cds` descriptions.
pub fn plan_with_style(
    brief: &Brief,
    session: &Session,
    language: Option<&str>,
    script_lines: &BTreeMap<String, String>,
    style: &ResolvedDemoStyle,
) -> Result<Plan> {
    session.fits(brief)?;
    let chosen = brief.pick_language(language.or(style.tone_language_tag()))?;
    let (width, height) = brief.resolved_dimensions(style.page.orientation.as_deref());
    let area = f64::from(height) - band(height);
    let pace = style.motion.motion_pace_scale.max(0.25);
    let cam_pace = style.motion.camera_pace_factor.max(0.25);
    let time_scale = style.motion.time_scale_factor.max(0.25);
    let stillness_factor = 0.5 + style.motion.stillness_hold_ratio * 3.0;
    let [move_lo, move_hi] = style.motion.move_duration_ms;
    let clamp_move = |base: f64| {
        let lo = (move_lo / 1000.0).max(0.1);
        let hi = (move_hi / 1000.0).max(lo);
        base.clamp(lo, hi)
    };
    let reduced_none = style.ui.reduced_motion == "none";
    let reduced_opacity = style.ui.reduced_motion == "opacity-only";
    let allow_camera_move = !reduced_none
        && !reduced_opacity
        && !style.motion.camera_move.iter().all(|m| m == "static");
    let allow_pointer_arc = !reduced_none && style.ui.input_mode != "keyboard-only";

    let mut film = Film {
        t: 0.0,
        plan: Plan {
            width,
            height,
            language: chosen.map(str::to_owned),
            area,
            ..Plan::default()
        },
        view: View {
            x: f64::from(width) / 2.0,
            y: area / 2.0,
            s: 1.0,
        },
        readable_px: style.readable_px(),
        key_s: KEY / (pace * time_scale),
        enter_s: ENTER / (pace * time_scale),
        pointer_s: clamp_move(POINTER / pace),
        camera_in_s: clamp_move(CAMERA_IN / (pace * cam_pace)),
        camera_out_s: clamp_move(CAMERA_OUT / (pace * cam_pace)),
        time_scale,
        stillness_factor,
        allow_camera_move,
        allow_pointer_arc,
    };

    enum Actor<'a> {
        Terminal(Box<Terminal>, &'a [TerminalStep]),
        Page(Page, &'a [WebStep]),
    }
    let mut actor = match (&brief.show, &session.recording) {
        (Show::Terminal(t), Recording::Terminal { start, steps }) => {
            let (cols, rows) = (f64::from(t.columns), f64::from(t.rows));
            let most = MAX_FONT_1080 * f64::from(height) / 1080.0;
            let cell_w = style.mono_advance.unwrap_or(CELL_W);
            let (font, mut w) = window(
                width,
                area,
                cols * cell_w,
                rows * CELL_H,
                Some(most),
                style.ui.density_scale,
            );
            (w.font, w.cell_w, w.cell_h) = (font, font * cell_w, font * CELL_H);
            let mut screen = Emulator::new(t.columns, t.rows)?;
            screen.feed(start);
            film.plan.window = Some(w);
            let mut terminal = Terminal { screen, window: w };
            terminal.show(&mut film);
            Actor::Terminal(Box::new(terminal), steps)
        }
        (Show::Web(web), Recording::Web { steps }) => {
            let (scale, w) = window(
                width,
                area,
                f64::from(web.width),
                f64::from(web.height),
                None,
                style.ui.density_scale,
            );
            film.plan.window = Some(w);
            film.page(0);
            let pointer = (w.x + w.w * 0.62, w.y + w.h * 0.7);
            Actor::Page(
                Page {
                    window: w,
                    scale,
                    pointer,
                },
                steps,
            )
        }
        _ => {
            return Err(Refusal::invalid(
                "the session is of another kind of program",
            ));
        }
    };

    film.t = LEAD * stillness_factor;
    let mut pictures = 0;
    let mut visible_started = false;
    for (i, step) in brief.steps.iter().enumerate() {
        let from = film.t;
        let look = match &mut actor {
            Actor::Terminal(terminal, records) => {
                if step.hidden {
                    for echo in &records[i].typed {
                        terminal.screen.feed(echo);
                    }
                    for (_, text) in &records[i].output {
                        terminal.screen.feed(text);
                    }
                    if !visible_started && let Some(first) = film.plan.screens.first_mut() {
                        first.v = terminal.screen.screen();
                    }
                    continue;
                }
                visible_started = true;
                terminal.step(&mut film, step, &records[i])
            }
            Actor::Page(page, records) => {
                let first = pictures;
                pictures += 2 + records[i].typed.len();
                if step.hidden {
                    continue;
                }
                visible_started = true;
                page.step(&mut film, step, &records[i], first)
            }
        };
        let sentence = brief
            .sentence_in(&step.id, chosen)
            .or_else(|| script_lines.get(&step.id).map(String::as_str));
        film.read(step, sentence, from, look);
        film.plan.poster = ms(film.t - 0.2);
        film.move_to(film.whole(), film.camera_out_s);
        film.plan.step_marks.push(StepMark {
            id: step.id.clone(),
            from: ms(from),
            to: ms(film.t),
            words: sentence.map(str::to_owned),
        });
        film.t += BETWEEN * stillness_factor;
    }
    film.t += TAIL * stillness_factor;
    let fps = f64::from(brief.fps);
    let step = style.motion.cadence_step_frames.max(1);
    let frames = ((film.t * fps).ceil() as u32).next_multiple_of(step);
    film.plan.seconds = f64::from(frames) / fps;
    Ok(film.plan)
}

/// Convenience wrapper with neutral defaults.
pub fn plan(brief: &Brief, session: &Session, language: Option<&str>) -> Result<Plan> {
    plan_with_style(
        brief,
        session,
        language,
        &BTreeMap::new(),
        &ResolvedDemoStyle::neutral(false),
    )
}

/// Synthesizes a placeholder [`Session`] for `rough: true` orders when no live recording or
/// `session` input is supplied, preserving exact step/click geometry and marks.
pub fn rough_session(brief: &Brief) -> Session {
    match &brief.show {
        Show::Terminal(t) => {
            let start = format!("{}\r\n", t.prompt);
            let steps = brief
                .steps
                .iter()
                .map(|step| {
                    let typed_text = step.text.as_deref().unwrap_or_default();
                    let typed: Vec<String> = typed_text.chars().map(|c| c.to_string()).collect();
                    let expected = match &step.expect {
                        Some(crate::brief::Expect::Text(s)) => s.clone(),
                        _ => step
                            .look
                            .clone()
                            .unwrap_or_else(|| format!("[rough {}]", step.id)),
                    };
                    let exit = match &step.expect {
                        Some(crate::brief::Expect::Exit { exit }) => Some(*exit),
                        _ => Some(0),
                    };
                    let output = vec![(40, format!("\r\n{expected}\r\n{}", t.prompt))];
                    TerminalStep {
                        id: step.id.clone(),
                        typed,
                        output,
                        exit,
                    }
                })
                .collect();
            Session {
                recording: Recording::Terminal { start, steps },
            }
        }
        Show::Web(w) => {
            let png = rough_png_base64(64, 64);
            let steps = brief
                .steps
                .iter()
                .enumerate()
                .map(|(i, step)| {
                    let target = step.on.as_ref().map(|_| Rect {
                        x: (f64::from(w.width) * 0.2).round(),
                        y: (f64::from(w.height) * (0.2 + 0.1 * (i as f64)))
                            .min(f64::from(w.height) - 80.0),
                        w: 240.0,
                        h: 48.0,
                    });
                    let typed = if step.action == Do::Type {
                        step.text
                            .as_deref()
                            .unwrap_or_default()
                            .chars()
                            .map(|_| png.clone())
                            .collect()
                    } else {
                        Vec::new()
                    };
                    let expect_text = match &step.expect {
                        Some(crate::brief::Expect::Text(s)) => s.as_str(),
                        _ => "",
                    };
                    WebStep {
                        id: step.id.clone(),
                        before: png.clone(),
                        after: png.clone(),
                        target,
                        typed,
                        look: Some(Spot {
                            rect: target.unwrap_or(Rect {
                                x: f64::from(w.width) * 0.15,
                                y: f64::from(w.height) * 0.2,
                                w: f64::from(w.width) * 0.5,
                                h: 64.0,
                            }),
                            text: 18.0,
                        }),
                        page: format!(
                            "rough {} {} {}",
                            step.id,
                            step.look.as_deref().unwrap_or(""),
                            expect_text
                        ),
                        missing: None,
                        waited: 0,
                    }
                })
                .collect();
            Session {
                recording: Recording::Web { steps },
            }
        }
    }
}

/// Generates a minimal uncompressed solid-colour RGBA PNG encoded as base64 for rough web
/// placeholder frames without external tools.
fn rough_png_base64(width: u32, height: u32) -> String {
    fn crc32(data: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFF_u32;
        for &b in data {
            crc ^= u32::from(b);
            for _ in 0..8 {
                let mask = (crc & 1).wrapping_neg();
                crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
            }
        }
        !crc
    }
    fn adler32(data: &[u8]) -> u32 {
        let (mut s1, mut s2) = (1_u32, 0_u32);
        for &b in data {
            s1 = (s1 + u32::from(b)) % 65521;
            s2 = (s2 + s1) % 65521;
        }
        (s2 << 16) | s1
    }
    fn push_chunk(out: &mut Vec<u8>, tag: &[u8; 4], body: &[u8]) {
        out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        out.extend_from_slice(tag);
        out.extend_from_slice(body);
        let mut crc_in = Vec::with_capacity(4 + body.len());
        crc_in.extend_from_slice(tag);
        crc_in.extend_from_slice(body);
        out.extend_from_slice(&crc32(&crc_in).to_be_bytes());
    }

    let row: Vec<u8> = std::iter::once(0)
        .chain((0..width).flat_map(|_| [241, 245, 249, 255]))
        .collect();
    let mut raw = Vec::with_capacity(row.len() * height as usize);
    for _ in 0..height {
        raw.extend_from_slice(&row);
    }
    let mut zlib = Vec::with_capacity(raw.len() + 16);
    zlib.extend_from_slice(&[0x78, 0x01]);
    for chunk in raw.chunks(65535) {
        let is_last = usize::from(chunk.len() < 65535) as u8;
        zlib.push(is_last);
        let len = chunk.len() as u16;
        zlib.extend_from_slice(&len.to_le_bytes());
        zlib.extend_from_slice(&(!len).to_le_bytes());
        zlib.extend_from_slice(chunk);
    }
    if raw.len().is_multiple_of(65535) {
        zlib.push(1);
        zlib.extend_from_slice(&0_u16.to_le_bytes());
        zlib.extend_from_slice(&0xFFFF_u16.to_le_bytes());
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());

    let mut png = Vec::new();
    png.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    push_chunk(&mut png, b"IHDR", &ihdr);
    push_chunk(&mut png, b"IDAT", &zlib);
    push_chunk(&mut png, b"IEND", &[]);
    BASE64.encode(&png)
}

/// The sentences as a WebVTT track.
pub fn captions(sentences: &[Text]) -> String {
    let stamp = |t: f64| {
        let ms = (t * 1000.0).round() as u64;
        format!(
            "{:02}:{:02}:{:02}.{:03}",
            ms / 3_600_000,
            ms / 60_000 % 60,
            ms / 1000 % 60,
            ms % 1000
        )
    };
    let mut out = "WEBVTT\n".to_owned();
    for s in sentences {
        let text = s.text.replace('&', "&amp;").replace('<', "&lt;");
        out.push_str(&format!(
            "\n{} --> {}\n{text}\n",
            stamp(s.from),
            stamp(s.to)
        ));
    }
    out
}
