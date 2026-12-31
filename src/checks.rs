//! The checks of `demo.film`: session expectation & privacy, text readability & reading time,
//! UI target size, outline bounds, tone checks, and rendered MP4 / audio / caption measurements.

use std::path::Path;

use cgs::descriptions::{EntryCheck, MadeEntryCheck};
use cgs::door::Usual;
use cgs::kit::{Check, Fault, Finding, Made, Make};
use cgs::noun::{CdsqAnswer, CheckDecl, Judge};
use cgs::reason::ReasonCode;
use cgs_tone::{CheckOptions, CheckOutcome, ToneSetting};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::brief::Brief;
use crate::cage;
use crate::judge::Judged;
use crate::measure;
use crate::process::TempDir;
use crate::render::Problem;
use crate::sound::SoundReport;
use crate::style::{ResolvedDemoStyle, StereoWidth};
use crate::timing::{self, Looked, Said, TargetSize};
use crate::usual;

pub const CHECKS: [(&str, ReasonCode); 21] = [
    ("u.expect", ReasonCode::Defect),
    ("u.private", ReasonCode::Defect),
    ("u.readable", ReasonCode::TextUnreadable),
    ("u.time", ReasonCode::Duration),
    ("u.target_size", ReasonCode::SafeArea),
    ("u.outline_size", ReasonCode::Duration),
    ("u.tone", ReasonCode::OffStyle),
    ("u.language_tag", ReasonCode::Language),
    ("u.exclamation_marks", ReasonCode::OffStyle),
    ("u.emoji", ReasonCode::OffStyle),
    ("u.page", ReasonCode::TextUnreadable),
    ("u.picture", ReasonCode::Dimensions),
    ("u.duration", ReasonCode::Duration),
    ("u.empty", ReasonCode::Defect),
    ("u.flicker", ReasonCode::Defect),
    ("u.frame_jump", ReasonCode::Defect),
    ("u.cadence", ReasonCode::OffStyle),
    ("u.loudness", ReasonCode::Loudness),
    ("u.silence", ReasonCode::Silence),
    ("u.stereo_width", ReasonCode::OffStyle),
    ("u.captions", ReasonCode::Captions),
];

pub const NOTES: &str = "demo";
const EMPTY_SECONDS: f64 = 0.5;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Notes {
    pub judged: Judged,
    pub withheld: bool,
    #[serde(default)]
    pub rough: bool,
    pub looked: Vec<Looked>,
    pub said: Vec<Said>,
    #[serde(default)]
    pub target_sizes: Vec<TargetSize>,
    #[serde(default)]
    pub page: Vec<Problem>,
    #[serde(default)]
    pub seconds: f64,
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
    #[serde(default)]
    pub fps: u32,
    #[serde(default)]
    pub has_sound: bool,
    #[serde(default)]
    pub target_lufs: f64,
    #[serde(default)]
    pub readable_px: f64,
    #[serde(default)]
    pub sentences: Vec<String>,
    #[serde(default)]
    pub cut_frames: Vec<u64>,
}

fn ans(category: &str, field: &str, measure: &str) -> CdsqAnswer {
    CdsqAnswer {
        category: category.to_owned(),
        field: field.to_owned(),
        measure: Some(measure.to_owned()),
    }
}

fn tone_cdsq_id(id: &str) -> Option<&'static str> {
    match id {
        "u.language_tag" => Some("cdsq.tone.language-tag"),
        "u.exclamation_marks" => Some("cdsq.tone.exclamation-marks"),
        "u.emoji" => Some("cdsq.tone.emoji"),
        _ => None,
    }
}

/// `cdsq` code checks directly answered by `cgsu` measurement.
pub fn cdsq_answers(id: &str) -> Vec<CdsqAnswer> {
    if let Some(cdsq_id) = tone_cdsq_id(id)
        && let Some(info) = cgs_tone::CODE_CHECKS.iter().find(|c| c.id == cdsq_id)
    {
        return vec![ans("tone", info.field, info.measure)];
    }
    match id {
        "u.target_size" => vec![ans("ui", "target-size", "layout.target_size")],
        "u.outline_size" => vec![ans("outline", "size", "structure.total_size")],
        "u.picture" => vec![ans("motion", "whole", "video.encoded_stream")],
        "u.flicker" => vec![ans("motion", "whole", "video.flicker")],
        "u.frame_jump" => vec![ans("motion", "whole", "video.frame_jump")],
        "u.cadence" => vec![ans("motion", "cadence", "video.cadence")],
        "u.loudness" => vec![ans("sound", "whole", "audio.level_safety")],
        "u.stereo_width" => vec![ans("sound", "stereo-width", "audio.stereo_width")],
        _ => Vec::new(),
    }
}

pub fn declared() -> Vec<CheckDecl> {
    CHECKS
        .iter()
        .map(|&(id, code)| CheckDecl {
            id: id.to_owned(),
            code,
            answers: cdsq_answers(id),
        })
        .collect()
}

pub fn notes(made: &Made) -> Option<Notes> {
    serde_json::from_value(made.settings.get(NOTES)?.clone()).ok()
}

struct DemoCheck {
    id: &'static str,
    code: ReasonCode,
    sandbox: bool,
}

impl Check for DemoCheck {
    fn id(&self) -> &str {
        self.id
    }

    fn code(&self) -> ReasonCode {
        self.code
    }

    fn commit(&self) -> Option<String> {
        option_env!("CGS_BUILD_COMMIT").map(str::to_owned)
    }

    fn run(&self, made: &Made, make: &Make<'_>) -> Finding {
        evaluate_with_usual(
            self.id,
            made,
            &make.order.brief,
            make.entries,
            make.person_words,
            make.order.rough,
            self.sandbox,
            make.design.usual(),
        )
    }
}

pub fn evaluate_check_in(
    id: &str,
    made: &Made,
    order_brief: &serde_json::Map<String, Value>,
    entries: &std::collections::BTreeMap<String, cgs::descriptions::EntryView>,
    person_words: &[cgs::noun::PersonNote],
    rough: bool,
    sandbox: bool,
) -> Finding {
    evaluate_with_usual(
        id,
        made,
        order_brief,
        entries,
        person_words,
        rough,
        sandbox,
        usual::copy(),
    )
}

/// The same, from what the door says counts when nobody says anything.
#[allow(clippy::too_many_arguments)]
fn evaluate_with_usual(
    id: &str,
    made: &Made,
    order_brief: &serde_json::Map<String, Value>,
    entries: &std::collections::BTreeMap<String, cgs::descriptions::EntryView>,
    person_words: &[cgs::noun::PersonNote],
    rough: bool,
    sandbox: bool,
    usual: &Usual,
) -> Finding {
    let Some(notes) = notes(made) else {
        return Finding::fail("the round notes nothing on the demo");
    };
    if notes.withheld && !matches!(id, "u.expect" | "u.private") {
        return Finding::unproven("recording failed expectation or privacy checks; film withheld");
    }
    let style = match ResolvedDemoStyle::resolve_with_usual(entries, person_words, rough, usual) {
        Ok(s) => s,
        Err(r) => return Finding::fail(r.reason),
    };
    let brief = match Brief::from_map(order_brief) {
        Ok(b) => b,
        Err(r) => return Finding::fail(r.reason),
    };
    finding_in(id, &notes, &brief, &style, made, sandbox)
}

pub fn evaluate_check(
    id: &str,
    made: &Made,
    order_brief: &serde_json::Map<String, Value>,
    entries: &std::collections::BTreeMap<String, cgs::descriptions::EntryView>,
    person_words: &[cgs::noun::PersonNote],
    rough: bool,
) -> Finding {
    evaluate_check_in(
        id,
        made,
        order_brief,
        entries,
        person_words,
        rough,
        cage::sandbox_enabled(),
    )
}

fn on_film<T>(made: &Made, look: impl FnOnce(&Path) -> crate::Result<T>) -> Result<T, String> {
    let video = made
        .outputs
        .iter()
        .find(|o| o.role == "film")
        .ok_or("no film was made")?;
    let dir = TempDir::new("check").map_err(|r| r.reason)?;
    let path = dir.path().join("film.mp4");
    std::fs::write(&path, &video.bytes).map_err(|e| e.to_string())?;
    look(&path).map_err(|r| r.reason)
}

pub fn finding_in(
    id: &str,
    notes: &Notes,
    brief: &Brief,
    style: &ResolvedDemoStyle,
    made: &Made,
    sandbox: bool,
) -> Finding {
    let readable = if notes.readable_px > 0.0 {
        notes.readable_px
    } else {
        style.readable_px()
    };
    let expected_frames = (notes.seconds * f64::from(notes.fps)).round() as u64;
    let cut_frames = &notes.cut_frames;

    match id {
        "u.expect" => {
            let lines: Vec<String> = notes
                .judged
                .expect
                .iter()
                .map(|f| format!("step {}: {}", f.step, f.note))
                .collect();
            if lines.is_empty() {
                Finding::Pass
            } else {
                Finding::fail(lines.join("; "))
            }
        }
        "u.private" => {
            let lines: Vec<String> = notes
                .judged
                .private
                .iter()
                .map(|p| format!("step {}: the recording holds {}", p.step, p.what))
                .collect();
            if lines.is_empty() {
                Finding::Pass
            } else {
                Finding::fail(lines.join("; "))
            }
        }
        "u.readable" => {
            let faults: Vec<Fault> = notes
                .looked
                .iter()
                .filter(|l| l.px < readable - 0.05)
                .map(|l| {
                    Fault::new(
                        format!(
                            "step {}: text looked at is {} px high, under {readable} px",
                            l.step, l.px
                        ),
                        format!("raise film height or zoom into step {} so looked text >= {readable} px", l.step),
                    )
                    .with_place(l.step.clone())
                })
                .collect();
            if faults.is_empty() {
                Finding::Pass
            } else {
                Finding::Faults(faults)
            }
        }
        "u.time" => {
            let faults: Vec<Fault> = notes
                .said
                .iter()
                .filter(|s| s.seconds < timing::reading(s.words) - 0.001)
                .map(|s| {
                    Fault::new(
                        format!(
                            "step {}: sentence stands {} s, reading it takes {} s",
                            s.step,
                            s.seconds,
                            timing::reading(s.words)
                        ),
                        format!("shorten sentence or increase hold on step {}", s.step),
                    )
                    .with_place(s.step.clone())
                })
                .collect();
            if faults.is_empty() {
                Finding::Pass
            } else {
                Finding::Faults(faults)
            }
        }
        "u.target_size" => {
            if notes.rough {
                return Finding::unproven(
                    "rough synthetic session uses placeholder boxes; real UI target sizes unmeasured",
                );
            }
            let Some(min_target) = style.ui.target_size_px else {
                return Finding::unproven("ui.target-size not configured");
            };
            if notes.target_sizes.is_empty() {
                return Finding::unproven(
                    "no web pointer target sizes recorded (terminal demo or no targeted step)",
                );
            }
            let faults: Vec<Fault> = notes
                .target_sizes
                .iter()
                .filter(|ts| ts.min_px < min_target - 0.05)
                .map(|ts| {
                    Fault::new(
                        format!(
                            "step {}: target min dimension {:.1} px is below ui.target-size ({min_target} px)",
                            ts.step, ts.min_px
                        ),
                        format!("enlarge target hit box on step {} to >= {min_target} px", ts.step),
                    )
                    .with_place(ts.step.clone())
                })
                .collect();
            if faults.is_empty() {
                Finding::Pass
            } else {
                Finding::Faults(faults)
            }
        }
        "u.outline_size" => {
            let Some([min_s, max_s]) = style.outline.size_seconds else {
                return Finding::unproven("outline.size not configured");
            };
            if notes.seconds + 0.001 < min_s || notes.seconds - 0.001 > max_s {
                Finding::fail(format!(
                    "demo duration {:.2} s lies outside outline.size [{min_s}, {max_s}] s",
                    notes.seconds
                ))
            } else {
                Finding::Pass
            }
        }
        "u.tone" => {
            if !style.used_fields.contains_key("tone") {
                return Finding::unproven("no tone entry ordered");
            }
            match &style.tone.never {
                Some(ToneSetting::Value(terms)) if !terms.is_empty() => {
                    let mut texts = vec![brief.title.as_str()];
                    texts.extend(brief.alt.values().map(String::as_str));
                    texts.extend(notes.sentences.iter().map(String::as_str));
                    let mut faults = Vec::new();
                    for term in terms {
                        let needle = term.to_lowercase();
                        if needle.is_empty() {
                            continue;
                        }
                        for text in &texts {
                            if text.to_lowercase().contains(&needle) {
                                faults.push(format!("banned term {term:?} appears in {text:?}"));
                            }
                        }
                    }
                    if faults.is_empty() {
                        Finding::Pass
                    } else {
                        Finding::fail(faults.join("; "))
                    }
                }
                Some(ToneSetting::Example(ex)) => Finding::unproven(format!(
                    "tone.never is set via example {:?} and cannot be checked in code",
                    ex.id
                )),
                _ => Finding::unproven("no literal tone.never rule active"),
            }
        }
        "u.language_tag" | "u.exclamation_marks" | "u.emoji" => {
            let Some(cdsq_id) = tone_cdsq_id(id) else {
                return Finding::Pass;
            };
            let field = cdsq_id.strip_prefix("cdsq.tone.").unwrap_or("");
            if made
                .not_followed
                .iter()
                .any(|nf| nf.category == "tone" && nf.field == field)
                && !(field == "language-tag" && made.language.is_some())
            {
                return Finding::unproven(format!("tone.{field} was not followed"));
            }
            let active_lang = made
                .language
                .as_deref()
                .or_else(|| style.tone_language_tag());
            let mut parts: Vec<&str> = vec![brief.title.as_str()];
            if id == "u.language_tag"
                && let Some(lang) = active_lang
            {
                parts.extend(
                    brief
                        .alt
                        .iter()
                        .filter(|(k, _)| k.eq_ignore_ascii_case(lang))
                        .map(|(_, v)| v.as_str()),
                );
            } else {
                parts.extend(brief.alt.values().map(String::as_str));
            }
            parts.extend(notes.sentences.iter().map(String::as_str));
            let prose = parts.join("\n\n");
            let known_proper: Vec<&str> = [
                style.brand.display_name.as_deref(),
                style.brand.short_name.as_deref(),
            ]
            .into_iter()
            .flatten()
            .collect();
            let opts = CheckOptions {
                language_override: made.language.as_deref(),
                bare_title: false,
                is_sung: false,
                known_proper_nouns: &known_proper,
            };
            match cgs_tone::check(cdsq_id, &style.tone, &prose, &opts) {
                CheckOutcome::Pass => Finding::Pass,
                CheckOutcome::Fail(faults) => Finding::Faults(
                    faults
                        .into_iter()
                        .map(|f| Fault::new(f.note, f.fix).with_place(f.place))
                        .collect(),
                ),
                CheckOutcome::Unproven { reason } => Finding::unproven(reason),
            }
        }
        "u.page" => {
            if notes.page.is_empty() {
                Finding::Pass
            } else {
                let lines: Vec<String> = notes
                    .page
                    .iter()
                    .take(10)
                    .map(|p| format!("{}: {}", p.code, p.message))
                    .collect();
                Finding::fail(format!(
                    "{} engine finding(s): {}",
                    notes.page.len(),
                    lines.join("; ")
                ))
            }
        }
        "u.picture" => match on_film(made, |p| {
            Ok((
                measure::picture_in(p, sandbox)?,
                measure::pts_monotonic_in(p, sandbox)?,
            ))
        }) {
            Ok((p, pts_ok)) => {
                let found = (
                    p.codec.as_str(),
                    p.pixel_format.as_str(),
                    p.width,
                    p.height,
                    p.rate.as_str(),
                );
                let rate = format!("{}/1", notes.fps);
                let wanted = ("h264", "yuv420p", notes.width, notes.height, rate.as_str());
                let colour = [&p.space, &p.transfer, &p.primaries];
                let range_ok = p.range.is_empty() || p.range == "tv";
                if found == wanted && colour.iter().all(|c| *c == "bt709") && range_ok && pts_ok {
                    Finding::Pass
                } else {
                    Finding::fail(format!(
                        "got {found:?} {colour:?} range={:?} pts_ok={pts_ok}, wanted {wanted:?} in bt709 tv",
                        p.range
                    ))
                }
            }
            Err(why) => Finding::fail(why),
        },
        "u.duration" => match on_film(made, |p| measure::picture_in(p, sandbox)) {
            Ok(p) if p.frames == expected_frames => Finding::Pass,
            Ok(p) => Finding::fail(format!("{} frames, wanted {expected_frames}", p.frames)),
            Err(why) => Finding::fail(why),
        },
        "u.empty" => match on_film(made, |p| measure::longest_empty_in(p, sandbox)) {
            Ok(run) => {
                let seconds = run as f64 / f64::from(notes.fps.max(1));
                if seconds <= EMPTY_SECONDS {
                    Finding::Pass
                } else {
                    Finding::fail(format!("{seconds:.2} s of one single colour"))
                }
            }
            Err(why) => Finding::fail(why),
        },
        "u.flicker" => {
            match on_film(made, |p| measure::detect_flicker_in(p, cut_frames, sandbox)) {
                Ok(None) => Finding::Pass,
                Ok(Some(frame)) => {
                    let ms = frame * 1000 / u64::from(notes.fps.max(1));
                    Finding::Faults(vec![
                        Fault::new(
                            format!("1-frame flicker spike at frame {frame} ({ms} ms)"),
                            "remove 1-frame flash or unstable layer toggle",
                        )
                        .with_time_ms(ms),
                    ])
                }
                Err(why) => Finding::fail(why),
            }
        }
        "u.frame_jump" => {
            if style.motion.cut_rhythm != "continuous" {
                return Finding::unproven(
                    "non-continuous cut-rhythm without explicit cut marks; cut jumps unmeasured",
                );
            }
            match on_film(made, |p| {
                measure::detect_frame_jump_in(p, cut_frames, sandbox)
            }) {
                Ok(None) => Finding::Pass,
                Ok(Some(frame)) => {
                    let ms = frame * 1000 / u64::from(notes.fps.max(1));
                    Finding::Faults(vec![
                        Fault::new(
                            format!("unscripted frame jump spike at frame {frame} ({ms} ms)"),
                            "smooth camera transition or declare intentional cut",
                        )
                        .with_time_ms(ms),
                    ])
                }
                Err(why) => Finding::fail(why),
            }
        }
        "u.cadence" => {
            let cadence_set = style
                .used_fields
                .get("motion")
                .is_some_and(|fs| fs.iter().any(|f| f == "cadence"))
                || style.motion.cadence_step_frames > 1;
            if !cadence_set || style.motion.cadence_step_frames <= 1 {
                return Finding::unproven("motion.cadence is not stepped (> 1 frame hold)");
            }
            match on_film(made, |p| {
                measure::check_cadence_in(p, style.motion.cadence_step_frames, sandbox)
            }) {
                Ok(measure::CadenceCheck::Measured) => Finding::Pass,
                Ok(measure::CadenceCheck::Static(why)) => Finding::unproven(why),
                Ok(measure::CadenceCheck::Violation(why)) => Finding::fail(why),
                Err(why) => Finding::fail(why),
            }
        }
        "u.loudness" => {
            if !notes.has_sound {
                return Finding::unproven("no audio ordered; loudness unmeasured");
            }
            match on_film(made, |p| measure::loudness_in(p, sandbox)) {
                Ok(measured) => match (measured.integrated, measured.true_peak) {
                    (Some(i), Some(tp)) if (i - notes.target_lufs).abs() <= 0.5 && tp <= -1.0 => {
                        Finding::Pass
                    }
                    (i, tp) => Finding::fail(format!(
                        "{i:?} LUFS and {tp:?} dBTP, wanted {} within 0.5 LU and at most -1 dBTP",
                        notes.target_lufs
                    )),
                },
                Err(why) => Finding::fail(why),
            }
        }
        "u.silence" => {
            if !notes.has_sound {
                return Finding::unproven("no audio ordered; silence check unmeasured");
            }
            match on_film(made, |p| measure::has_audio_in(p, sandbox)) {
                Ok(true) => {}
                Ok(false) => return Finding::fail("sound is ordered and the film has none"),
                Err(why) => return Finding::fail(why),
            }
            match on_film(made, |p| measure::loudness_in(p, sandbox)) {
                Ok(l) => match l.integrated {
                    Some(i) if i > -60.0 => Finding::Pass,
                    i => Finding::fail(format!("the sound is silent ({i:?} LUFS)")),
                },
                Err(why) => Finding::fail(why),
            }
        }
        "u.stereo_width" => {
            let sw_set = style
                .used_fields
                .get("sound")
                .is_some_and(|fs| fs.iter().any(|f| f == "stereo-width"));
            if !sw_set {
                return Finding::unproven("sound.stereo-width not configured");
            }
            if !notes.has_sound {
                return Finding::unproven("no sound ordered; stereo-width unmeasured");
            }
            match on_film(made, |p| measure::stereo_side_to_mid_ratio_in(p, sandbox)) {
                Ok(None) => Finding::unproven("silent or missing audio; stereo-width unmeasured"),
                Ok(Some(ratio)) => match style.sound.stereo_width {
                    StereoWidth::Mono if ratio > 0.03 => Finding::fail(format!(
                        "stereo side/mid ratio {ratio:.3} exceeds 0.03 for mono"
                    )),
                    StereoWidth::Focused if ratio > 0.65 => Finding::fail(format!(
                        "stereo side/mid ratio {ratio:.3} exceeds 0.65 for focused"
                    )),
                    _ => Finding::Pass,
                },
                Err(why) => Finding::fail(why),
            }
        }
        "u.captions" => {
            if made.captions.is_empty() {
                return Finding::unproven("no captions emitted");
            }
            for track in &made.captions {
                if let Err(why) =
                    measure::check_vtt(&String::from_utf8_lossy(&track.bytes), notes.seconds)
                {
                    return Finding::fail(format!("captions {}: {why}", track.language));
                }
            }
            Finding::Pass
        }
        _ => Finding::Pass,
    }
}

pub fn finding(
    id: &str,
    notes: &Notes,
    brief: &Brief,
    style: &ResolvedDemoStyle,
    made: &Made,
) -> Finding {
    finding_in(id, notes, brief, style, made, cage::sandbox_enabled())
}

pub fn all_in(sandbox: bool) -> Vec<Box<dyn Check>> {
    CHECKS
        .iter()
        .map(|&(id, code)| Box::new(DemoCheck { id, code, sandbox }) as Box<dyn Check>)
        .collect()
}

pub fn all() -> Vec<Box<dyn Check>> {
    all_in(cage::sandbox_enabled())
}

pub fn evaluate_offered_entry_checks(
    entry_checks: &[EntryCheck],
    sound_report: Option<&SoundReport>,
    target_lufs: f64,
) -> Vec<MadeEntryCheck> {
    let mut out = Vec::new();
    for ec in entry_checks {
        if ec.category == "sound" && ec.field == "loudness" {
            let finding = match sound_report.and_then(|r| r.loudness.integrated) {
                Some(got) if (got - target_lufs).abs() <= 0.5 => Finding::Pass,
                Some(got) => Finding::fail(format!(
                    "measured {got:.2} LUFS differs from {target_lufs:.1} LUFS by > 0.5 LU"
                )),
                None => Finding::unproven("no audio measured; loudness unproven"),
            };
            out.push(MadeEntryCheck {
                category: ec.category.clone(),
                field: ec.field.clone(),
                finding,
                judge: Some(Judge::CODE),
            });
        }
    }
    out
}

pub fn problem_values(made: &Made) -> Option<&Vec<Value>> {
    made.settings.get("page").and_then(Value::as_array)
}
