//! The `demo.film` generator (`cgs::kit::Generator`): records (or replays) the session,
//! judges expectations and privacy, contracts parts (`text.script`, `audio.voiceover`,
//! `graphic.markup`, `sound.effect`), resolves `cds` descriptions, renders through
//! `make.tool` (`cgs::tools`), prepares audio cues via `cstt-cut`, and emits `film`, `poster`,
//! captions, and `step`/`click`/`cue` marks.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use cgs::descriptions::Uses;
use cgs::kit::{Check, Generator, InputBlob, Made, MadeCaption, MadeOutput, Make, PartsCall};
use cgs::noun::{
    By, Declaration, Determinism, KindDecl, Mark, MarkDecl, MarkKind, MarkPosition, Pixels, Styles,
};
use cgs::parts::{PartOrder, PartWork, VouchedInput};
use cgs::store::Store;
use cgs::tools::ToolCatalog;
use serde_json::{Map, Value, json};

use crate::brief::{
    self, Brief, CONTRACT_PART_KINDS, DEFAULT_LOUDNESS, PartSpec, SoundEntry, default_output_role,
    ext_for_media_type, is_visual_part_kind,
};
use crate::cage::{self, Files, RecordingCage};
use crate::callout;
use crate::checks::{self, Notes};
use crate::judge::judge_with_scripts;
use crate::measure::{self, FILM_FORMATS, Ffmpeg};
use crate::process::TempDir;
use crate::render::{RenderPlan, RenderQuality, RenderResult};
use crate::session::{self, Session};
use crate::style::ResolvedDemoStyle;
use crate::{Refusal, Result, scene, sound, timing};

pub const KIND: &str = "demo.film";
/// Input role for program source/page files.
pub const FILE: &str = "file";
pub const USES_TOML: &str = include_str!("../uses.toml");
pub const MISTAKES_MD: &str = include_str!("../skill/mistakes.md");
pub const TOOLS_DEFAULT_TOML: &str = include_str!("../tools/default.toml");
pub const TOOL_HYPERFRAMES_TOML: &str = include_str!("../tools/hyperframes/tool.toml");

pub struct Demo {
    pub cage: RecordingCage,
    pub sandbox: bool,
}

impl Demo {
    pub fn new(cage: RecordingCage) -> Self {
        let sandbox = cage.sandbox;
        Demo { cage, sandbox }
    }

    pub fn from_env() -> Self {
        Self::new(RecordingCage::from_env())
    }

    pub fn with_sandbox(mut self, sandbox: bool) -> Self {
        self.sandbox = sandbox;
        self
    }
}

pub fn record(cage: &RecordingCage, brief: &Brief, files: &[(String, Vec<u8>)]) -> Result<Session> {
    match &brief.show {
        brief::Show::Terminal(t) => crate::terminal::record(cage, t, files, &brief.steps),
        brief::Show::Web(w) => crate::web::record(cage, w, files, &brief.steps),
    }
}

fn read(path: &Path) -> Result<Vec<u8>> {
    std::fs::read(path).map_err(|e| Refusal::unavailable(format!("{}: {e}", path.display())))
}

fn files(brief: &Brief, inputs: &BTreeMap<String, Vec<InputBlob>>) -> Result<Files> {
    let given = inputs.get(FILE).map(Vec::as_slice).unwrap_or_default();
    if given.len() != brief.files.len() {
        return Err(Refusal::invalid(format!(
            "files: {} named, {} inputs of role `file`",
            brief.files.len(),
            given.len()
        )));
    }
    Ok(brief
        .files
        .iter()
        .cloned()
        .zip(given.iter().map(|b| b.bytes.clone()))
        .collect())
}

fn input_sounds(
    sound_entries: &[SoundEntry],
    inputs: &BTreeMap<String, Vec<InputBlob>>,
    dir: &Path,
) -> Result<Vec<(SoundEntry, PathBuf)>> {
    sound_entries
        .iter()
        .enumerate()
        .map(|(i, entry)| {
            let given: Vec<&InputBlob> = inputs
                .get(&entry.role)
                .into_iter()
                .flatten()
                .filter(|b| b.descriptor.media_type.starts_with("audio/"))
                .collect();
            let [blob] = given.as_slice() else {
                return Err(Refusal::invalid(format!(
                    "sound {}: the order needs exactly one audio input with this role, it has {}",
                    entry.role,
                    given.len()
                )));
            };
            let path = dir.join(format!("sound{i}"));
            std::fs::write(&path, &blob.bytes)
                .map_err(|e| Refusal::unavailable(format!("{}: {e}", path.display())))?;
            Ok((entry.clone(), path))
        })
        .collect()
}

fn withheld(brief: &Brief, style: ResolvedDemoStyle) -> Made {
    Made {
        outputs: Vec::new(),
        alt: brief.alt.clone(),
        captions: Vec::new(),
        language: None,
        rights: brief.effective_rights(),
        people: Vec::new(),
        settings: Map::new(),
        prompt: None,
        seed: None,
        by: By::CODE,
        used_fields: style.used_fields,
        not_followed: style.not_followed,
        adjustments: Vec::new(),
        check_results: Vec::new(),
        marks: vec![
            Mark {
                id: "step".to_owned(),
                kind: MarkKind::Time,
                position: MarkPosition::Number(0),
                length: Some(0),
                words: Some(brief.title.clone()),
            },
            Mark {
                id: "click".to_owned(),
                kind: MarkKind::Time,
                position: MarkPosition::Number(0),
                length: Some(0),
                words: None,
            },
        ],
    }
}

fn build_part_order(spec: &PartSpec, parent_rough: bool) -> PartOrder {
    let mut po = PartOrder::new(&spec.role, &spec.kind);
    if let Some(style) = &spec.style {
        po = po.with_style(style);
    }
    if let Some(preset) = &spec.preset {
        po = po.with_preset(preset);
    }
    if !spec.brief.is_empty() {
        po = po.with_brief(spec.brief.clone());
    }
    if let Some(words) = &spec.words {
        po = po.with_words(words);
    }
    for (cat, expr) in &spec.entries {
        po = po.with_entry(cat, expr);
    }
    for inp in &spec.inputs {
        po = po.with_input(inp.clone());
    }
    for nm in &spec.needs_marks {
        po = po.with_need_mark(&nm.id, nm.kind);
    }
    for md in &spec.mark_deps {
        po = po.with_mark_dep(md.part.as_deref(), &md.mark);
    }
    if let Some(share) = &spec.share {
        po = po.with_share(share.clone());
    }
    if let Some(model) = &spec.model {
        po = po.with_model(model);
    }
    if let Some(tier) = &spec.tier {
        po = po.with_tier(tier);
    }
    if parent_rough || spec.rough.unwrap_or(false) {
        po = po.rough();
    }
    if spec.optional {
        po = po.optional();
    }
    po
}

fn order_parts_subset<'a>(
    specs: &[&'a PartSpec],
    all_roles: &BTreeSet<&str>,
    done: &mut BTreeMap<String, PartWork>,
    parts_call: &PartsCall<'_>,
    parent_rough: bool,
    grounds: &BTreeMap<String, VouchedInput>,
) -> Result<Vec<(&'a PartSpec, PartWork)>> {
    let mut remaining: Vec<&'a PartSpec> = specs.to_vec();
    while !remaining.is_empty() {
        let mut ready = Vec::new();
        let mut later = Vec::new();
        for spec in remaining {
            let deps_met = spec.mark_deps.iter().all(|md| {
                md.part
                    .as_deref()
                    .is_none_or(|p| !all_roles.contains(p) || done.contains_key(p))
            });
            if deps_met {
                ready.push(spec);
            } else {
                later.push(spec);
            }
        }
        if ready.is_empty() {
            return Err(Refusal::invalid(
                "parts markDeps form a cycle between contracted parts",
            ));
        }
        let batch: Vec<PartOrder> = ready
            .iter()
            .map(|spec| {
                let order = build_part_order(spec, parent_rough);
                match grounds.get(&spec.role) {
                    Some(ground) => order.with_vouched_input(ground.clone()),
                    None => order,
                }
            })
            .collect();
        let res = parts_call.order(&batch)?;
        for spec in ready {
            if let Some(pw) = res.works.get(&spec.role) {
                done.insert(spec.role.clone(), pw.clone());
            } else if !spec.optional {
                return Err(Refusal::unavailable(format!(
                    "contracted part {:?} did not return a work",
                    spec.role
                )));
            }
        }
        remaining = later;
    }

    let mut ordered = Vec::new();
    for spec in specs {
        if let Some(pw) = done.get(&spec.role) {
            ordered.push((*spec, pw.clone()));
        }
    }
    Ok(ordered)
}

/// Extracts optional step->sentence lines from a `text.script` output JSON (`lines` array or
/// key-value map).
fn extract_script_lines(bytes: &[u8]) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let Ok(val) = serde_json::from_slice::<Value>(bytes) else {
        return out;
    };
    if let Some(lines) = val.get("lines").and_then(Value::as_array) {
        for item in lines {
            let id = item
                .get("step")
                .or_else(|| item.get("id"))
                .and_then(Value::as_str);
            let text = item
                .get("text")
                .or_else(|| item.get("line"))
                .and_then(Value::as_str);
            if let (Some(id), Some(text)) = (id, text)
                && !text.trim().is_empty()
            {
                out.insert(id.to_owned(), text.to_owned());
            }
        }
    } else if let Some(obj) = val.as_object() {
        for (k, v) in obj {
            if let Some(text) = v.as_str()
                && !text.trim().is_empty()
            {
                out.insert(k.clone(), text.to_owned());
            }
        }
    }
    out
}

fn internal_hit_offset_s(marks: &[Mark]) -> f64 {
    marks
        .iter()
        .find(|m| m.kind == MarkKind::Time && m.id == "hit")
        .and_then(|m| match m.position {
            MarkPosition::Number(ms) if ms > 0 => Some(ms as f64 / 1000.0),
            _ => None,
        })
        .unwrap_or(0.0)
}

pub fn tile_in(
    film: &Path,
    frames: &[u64],
    columns: usize,
    width: Option<u32>,
    out: &Path,
    sandbox: bool,
) -> Result<()> {
    let wanted: Vec<String> = frames.iter().map(|n| format!("eq(n\\,{n})")).collect();
    let mut filter = format!("select='{}'", wanted.join("+"));
    if let Some(width) = width {
        filter.push_str(&format!(",scale={width}:-2"));
    }
    let columns = columns.min(frames.len()).max(1);
    filter.push_str(&format!(
        ",tile={columns}x{}",
        frames.len().div_ceil(columns).max(1)
    ));
    if out.extension().is_some_and(|e| e == "jpg" || e == "jpeg") {
        filter.push_str(
            ",scale=in_color_matrix=bt709:out_color_matrix=bt601:out_range=pc,format=yuvj420p",
        );
    }
    let ext = out.extension().and_then(|e| e.to_str()).unwrap_or("png");
    let out_name = format!("tile.{ext}");
    Ffmpeg::new()
        .sandbox(sandbox)
        .pre_args(["-threads", "1"])
        .input(film, FILM_FORMATS)
        .args([
            "-vf",
            &filter,
            "-frames:v",
            "1",
            "-update",
            "1",
            "-fps_mode",
            "passthrough",
            "-q:v",
            "3",
            "-fflags",
            "+bitexact",
            "-flags:v",
            "+bitexact",
        ])
        .run_to(&out_name, out)?;
    Ok(())
}

pub fn tile(
    film: &Path,
    frames: &[u64],
    columns: usize,
    width: Option<u32>,
    out: &Path,
) -> Result<()> {
    tile_in(film, frames, columns, width, out, cage::sandbox_enabled())
}

fn frame_at(seconds: f64, fps: u32, second: f64) -> u64 {
    let frames = (seconds * f64::from(fps)).round() as u64;
    ((second * f64::from(fps) + 1e-6).floor() as u64).min(frames.saturating_sub(1))
}

impl Generator for Demo {
    fn declaration(&self) -> Declaration {
        Declaration {
            contract: cgs::CONTRACT,
            letter: "u".to_owned(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            kinds: vec![KindDecl {
                kind: KIND.to_owned(),
                brief: brief::brief_schema(),
                styles: Styles::none(),
                presets: BTreeMap::new(),
                determinism: Determinism::Repeatable,
                needs: CONTRACT_PART_KINDS
                    .iter()
                    .map(|s| (*s).to_owned())
                    .collect(),
                marks: vec![
                    MarkDecl::new("step", MarkKind::Time),
                    MarkDecl::new("click", MarkKind::Time),
                ],
                rough: true,
            }],
            checks: checks::declared(),
        }
    }

    fn corrects_itself(&self) -> bool {
        false
    }

    fn uses(&self) -> Result<Option<Uses>> {
        Uses::from_toml(USES_TOML).map(Some)
    }

    fn tools(&self) -> Result<Option<ToolCatalog>> {
        ToolCatalog::from_texts(
            TOOLS_DEFAULT_TOML,
            &[("hyperframes", TOOL_HYPERFRAMES_TOML)],
        )
        .map(Some)
    }

    fn mistakes(&self) -> Result<Option<String>> {
        Ok(Some(MISTAKES_MD.to_owned()))
    }

    fn build_commit(&self) -> Option<&'static str> {
        option_env!("CGS_BUILD_COMMIT")
    }

    fn checks(&self) -> Vec<Box<dyn Check>> {
        checks::all_in(self.sandbox)
    }

    fn assemble(&self, make: &Make<'_>) -> Result<Made> {
        let brief = Brief::from_map(&make.order.brief)?;
        let mut style = ResolvedDemoStyle::resolve_with_usual(
            make.entries,
            make.person_words,
            make.order.rough,
            make.design.usual(),
        )?;
        let language = make.order.language.as_deref();
        let chosen_lang = brief
            .pick_language(language.or(style.tone_language_tag()))?
            .map(str::to_owned);
        if let Some(ord_l) = language {
            let overridden = match style.tone.language_tag.as_ref() {
                Some(cgs_tone::ToneSetting::Value(tag)) if !ord_l.eq_ignore_ascii_case(tag) => {
                    Some(json!(tag))
                }
                Some(cgs_tone::ToneSetting::Example(ex)) => Some(json!(ex)),
                _ => None,
            };
            if let Some(val) = overridden {
                if let Some(fields) = style.used_fields.get_mut("tone") {
                    fields.retain(|f| f != "language-tag");
                    if fields.is_empty() {
                        style.used_fields.remove("tone");
                    }
                }
                style.not_followed.push(cgs::descriptions::MadeNotFollowed {
                    category: "tone".to_owned(),
                    field: "language-tag".to_owned(),
                    value: val,
                    reason: format!("overridden by order language {ord_l:?}"),
                });
            }
        }

        // Check active tool, ffmpeg, files, sound inputs, and part routes BEFORE recording or contracting any paid part.
        let tc = make.tool.ok_or_else(|| {
            Refusal::unavailable("demo generation requires a configured tool in tools/")
        })?;
        let facts = tc.facts();
        for cf in tc.spec().uses.less_far.keys() {
            if let Some((cat, field)) = cf.split_once('.')
                && let Some(fields) = style.used_fields.get_mut(cat)
            {
                fields.retain(|f| f != field);
                if fields.is_empty() {
                    style.used_fields.remove(cat);
                }
            }
        }
        let ffmpeg_version = measure::ffmpeg_version_in(self.sandbox)?;
        if !brief.parts.is_empty() && make.parts.is_none() {
            return Err(Refusal::unavailable(
                "order names parts, but the host gave no route list (--routes)",
            ));
        }
        let work = TempDir::new("work")?;
        let dir = work.path();
        let mut sounds = input_sounds(&brief.sound, make.inputs, dir)?;
        sound::validate_inputs_in(&sounds, self.sandbox)?;

        let session = match make.inputs.get(session::ROLE).map(Vec::as_slice) {
            Some([given]) => Session::from_json(&given.bytes)?,
            Some(_) => return Err(Refusal::invalid("one session, not several")),
            None if make.order.rough && brief.files.is_empty() => {
                if let brief::Show::Web(w) = &brief.show {
                    brief.check_address(&w.address)?;
                }
                timing::rough_session(&brief)
            }
            None => {
                if let brief::Show::Web(w) = &brief.show {
                    brief.check_address(&w.address)?;
                }
                let web_runtime = facts
                    .extra
                    .get("webRuntime")
                    .and_then(Value::as_str)
                    .map(PathBuf::from);
                let rec_cage = self.cage.clone().with_web_runtime(web_runtime);
                record(&rec_cage, &brief, &files(&brief, make.inputs)?)?
            }
        };
        session.fits(&brief)?;

        let mut notes = Notes {
            judged: judge_with_scripts(&brief, &session, &BTreeMap::new())?,
            rough: make.order.rough,
            readable_px: style.readable_px(),
            ..Notes::default()
        };
        if !notes.judged.ok() {
            notes.withheld = true;
            let mut made = withheld(&brief, style);
            made.settings.insert(checks::NOTES.to_owned(), json!(notes));
            return Ok(made);
        }

        // Phase 1 parts: run `text.script` after recording/judge succeeded so script lines can
        // drive reading durations without billing parts on failed preconditions.
        let all_roles: BTreeSet<&str> = brief.parts.iter().map(|p| p.role.as_str()).collect();
        let script_specs: Vec<&PartSpec> = brief
            .parts
            .iter()
            .filter(|p| p.kind == "text.script")
            .collect();
        let script_roles: BTreeSet<&str> = script_specs.iter().map(|p| p.role.as_str()).collect();
        for spec in &script_specs {
            for md in &spec.mark_deps {
                if let Some(dep) = md.part.as_deref()
                    && all_roles.contains(dep)
                    && !script_roles.contains(dep)
                {
                    return Err(Refusal::invalid(format!(
                        "part {:?} (text.script) cannot depend on phase-2 part {:?}; only other text.script parts can run before planning",
                        spec.role, dep
                    )));
                }
            }
        }
        let mut done_parts: BTreeMap<String, PartWork> = BTreeMap::new();
        let mut script_lines = BTreeMap::new();
        if !script_specs.is_empty() {
            let call = make.parts.ok_or_else(|| {
                Refusal::unavailable(
                    "order names parts, but the host gave no route list (--routes)",
                )
            })?;
            for (spec, pw) in order_parts_subset(
                &script_specs,
                &script_roles,
                &mut done_parts,
                call,
                make.order.rough,
                &BTreeMap::new(),
            )? {
                let role = match spec.output_role.as_deref() {
                    Some(r) => r.to_owned(),
                    None => default_output_role(&spec.kind, &pw.info.outputs).ok_or_else(|| {
                        Refusal::unavailable(format!("part {:?} produced no output", spec.role))
                    })?,
                };
                let bytes = pw.read_output(&role)?;
                script_lines.extend(extract_script_lines(&bytes));
            }
        }
        if !script_lines.is_empty() {
            notes.judged = judge_with_scripts(&brief, &session, &script_lines)?;
            if !notes.judged.ok() {
                notes.withheld = true;
                let mut made = withheld(&brief, style);
                made.settings.insert(checks::NOTES.to_owned(), json!(notes));
                return Ok(made);
            }
        }

        let plan = timing::plan_with_style(&brief, &session, language, &script_lines, &style)?;
        notes.looked = plan.looked.clone();
        notes.said = plan.said.clone();
        notes.target_sizes = plan.target_sizes.clone();
        notes.seconds = plan.seconds;
        notes.width = plan.width;
        notes.height = plan.height;
        notes.fps = brief.fps;
        notes.sentences = plan.sentences.iter().map(|s| s.text.clone()).collect();
        notes.cut_frames = plan
            .cut_points_s
            .iter()
            .flat_map(|t| {
                let f = (t * f64::from(brief.fps)).round() as u64;
                [f.saturating_sub(1), f, f + 1]
            })
            .collect();
        notes.cut_frames.sort_unstable();
        notes.cut_frames.dedup();

        // Pre-validate `brief.sound` timestamps and phase-2 part cue references against `plan`
        // before contracting any phase-2 paid parts.
        let target_lufs = brief
            .loudness
            .or(style.sound.loudness_lufs)
            .unwrap_or(DEFAULT_LOUDNESS);
        if !sounds.is_empty() {
            sound::prepare_cues_in(&sounds, plan.seconds, target_lufs, &style, self.sandbox)?;
        }

        // Phase 2 parts: `audio.voiceover`, `sound.effect`, `graphic.markup` (and any unrun parts).
        let remaining_specs: Vec<&PartSpec> = brief
            .parts
            .iter()
            .filter(|p| !done_parts.contains_key(&p.role))
            .collect();
        for spec in &remaining_specs {
            if let Some(ts) = &spec.at {
                for &t in ts {
                    if !t.is_finite() || t < 0.0 || t >= plan.seconds {
                        return Err(Refusal::invalid(format!(
                            "part {:?}: timestamp {t:.3} s is outside film duration 0..{:.3} s",
                            spec.role, plan.seconds
                        )));
                    }
                }
            }
            if let Some(step_id) = &spec.on_click
                && !plan.click_marks.iter().any(|c| c.id == *step_id)
            {
                return Err(Refusal::invalid(format!(
                    "part {:?}: no click mark recorded for onClick step {:?}",
                    spec.role, step_id
                )));
            }
            if let Some(step_id) = &spec.on_step
                && !plan.step_marks.iter().any(|s| s.id == *step_id)
            {
                return Err(Refusal::invalid(format!(
                    "part {:?}: no step mark recorded for onStep {:?}",
                    spec.role, step_id
                )));
            }
        }
        let mut ordered_parts: Vec<(&PartSpec, PartWork)> = brief
            .parts
            .iter()
            .filter_map(|p| done_parts.get(&p.role).map(|pw| (p, pw.clone())))
            .collect();
        let mut grounds = BTreeMap::new();
        if !remaining_specs.is_empty() {
            let call = make.parts.ok_or_else(|| {
                Refusal::unavailable(
                    "order names parts, but the host gave no route list (--routes)",
                )
            })?;
            grounds = callout::grounds(
                tc,
                &remaining_specs,
                callout::Film {
                    brief: &brief,
                    plan: &plan,
                    session: &session,
                    design: &style.design_json(),
                },
                dir,
                self.sandbox,
            )?;
            // The film vouches for a picture of itself: no filed work holds it yet.
            let vouched = grounds
                .iter()
                .map(|(role, ground)| {
                    let picture = VouchedInput::new(
                        "picture",
                        "image/png",
                        ground.bytes.clone(),
                        brief.effective_rights(),
                    )
                    .with_alt(brief.alt.clone());
                    (role.clone(), picture)
                })
                .collect();
            let extra = order_parts_subset(
                &remaining_specs,
                &all_roles,
                &mut done_parts,
                call,
                make.order.rough,
                &vouched,
            )?;
            ordered_parts.extend(extra);
        }

        let mut visual_parts: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        let mut merged_part_cues: BTreeMap<String, Vec<measure::VttCue>> = BTreeMap::new();
        let mut parts_design = Map::new();
        let mut part_marks: Vec<Mark> = Vec::new();

        for (idx, (spec, pw)) in ordered_parts.into_iter().enumerate() {
            let ground = grounds.get(&spec.role);
            let has_layer = pw.info.outputs.iter().any(|o| o.role == callout::LAYER);
            let chosen_role = match spec.output_role.as_deref() {
                Some(r) => r.to_owned(),
                None if ground.is_some() && has_layer => callout::LAYER.to_owned(),
                None => default_output_role(&spec.kind, &pw.info.outputs).ok_or_else(|| {
                    Refusal::unavailable(format!("part {:?} produced no output", spec.role))
                })?,
            };
            let output_meta = pw
                .info
                .outputs
                .iter()
                .find(|o| o.role == chosen_role)
                .ok_or_else(|| {
                    Refusal::not_found(format!(
                        "part {:?} has no output role {:?}",
                        spec.role, chosen_role
                    ))
                })?;
            let bytes = pw.read_output(&chosen_role)?;

            let hit_offset = if spec.kind == "sound.effect" {
                internal_hit_offset_s(&pw.marks)
            } else {
                0.0
            };
            let placements = if let Some(explicit) = &spec.at {
                explicit.clone()
            } else if let Some(step_id) = &spec.on_click {
                let click_at = plan
                    .click_marks
                    .iter()
                    .find(|c| c.id == *step_id)
                    .map(|c| c.at)
                    .ok_or_else(|| {
                        Refusal::invalid(format!(
                            "part {:?}: no click mark recorded for onClick step {:?}",
                            spec.role, step_id
                        ))
                    })?;
                vec![(click_at - hit_offset).max(0.0)]
            } else if let Some(step_id) = &spec.on_step {
                let start = plan
                    .step_marks
                    .iter()
                    .find(|s| s.id == *step_id)
                    .map(|s| s.from)
                    .ok_or_else(|| {
                        Refusal::invalid(format!(
                            "part {:?}: no step mark recorded for onStep {:?}",
                            spec.role, step_id
                        ))
                    })?;
                vec![start]
            } else {
                vec![0.0]
            };

            let marks_json: Vec<Value> = pw
                .marks
                .iter()
                .map(|m| {
                    json!({
                        "id": m.id,
                        "kind": m.kind,
                        "position": m.position,
                        "length": m.length,
                        "words": m.words,
                    })
                })
                .collect();
            for (p_idx, &place_s) in placements.iter().enumerate() {
                let offset_ms = (place_s * 1000.0).round() as i64;
                for m in &pw.marks {
                    if m.kind == MarkKind::Time
                        && let MarkPosition::Number(ms) = m.position
                    {
                        let shifted_ms = ms + offset_ms;
                        if shifted_ms >= 0 && (shifted_ms as f64 / 1000.0) < plan.seconds {
                            let id = if placements.len() == 1 {
                                format!("cue:{}:{}", spec.role, m.id)
                            } else {
                                format!("cue:{}:{}#{}", spec.role, m.id, p_idx)
                            };
                            part_marks.push(Mark {
                                id,
                                kind: MarkKind::Time,
                                position: MarkPosition::Number(shifted_ms),
                                length: m.length,
                                words: m.words.clone(),
                            });
                        }
                    }
                }
            }

            if is_visual_part_kind(&spec.kind) {
                let asset = spec.asset.clone().unwrap_or_else(|| {
                    format!(
                        "assets/parts/{}.{}",
                        spec.role,
                        ext_for_media_type(&output_meta.descriptor.media_type)
                    )
                });
                brief::check_rel_path(&asset)?;
                if visual_parts.contains_key(&asset) {
                    return Err(Refusal::conflict(format!(
                        "part {:?} asset {asset:?} collides with an existing asset",
                        spec.role
                    )));
                }
                visual_parts.insert(asset.clone(), bytes);
                let span = callout::span_of(spec, &plan);
                parts_design.insert(
                    spec.role.clone(),
                    json!({
                        "role": spec.role,
                        "kind": spec.kind,
                        "work": pw.work,
                        "version": pw.version,
                        "rough": pw.info.rough,
                        "output": chosen_role,
                        "asset": asset,
                        "mediaType": output_meta.descriptor.media_type,
                        "pixels": output_meta.pixels,
                        "from": span.map(|(from, _)| from),
                        "to": span.map(|(_, to)| to),
                        "place": ground.map(|g| g.place),
                        "marks": marks_json,
                    }),
                );
            } else if spec.kind == "text.script" {
                parts_design.insert(
                    spec.role.clone(),
                    json!({
                        "role": spec.role,
                        "kind": spec.kind,
                        "work": pw.work,
                        "version": pw.version,
                        "rough": pw.info.rough,
                        "mediaType": output_meta.descriptor.media_type,
                        "marks": marks_json,
                    }),
                );
            } else {
                let path = dir.join(format!("part_sound_{idx}"));
                std::fs::write(&path, &bytes)
                    .map_err(|e| Refusal::unavailable(format!("{}: {e}", path.display())))?;
                sounds.push((
                    SoundEntry {
                        role: spec.role.clone(),
                        at: placements.clone(),
                        gain: spec.gain,
                        fade_in: spec.fade_in,
                        fade_out: spec.fade_out,
                        from: spec.from,
                    },
                    path,
                ));
                for cap in &pw.info.captions {
                    let cap_bytes = cgs::store::FsStore::new(&pw.store).read_blob(
                        &cap.descriptor.digest,
                        0,
                        None,
                    )?;
                    let cues = measure::parse_vtt_cues(&String::from_utf8_lossy(&cap_bytes))
                        .map_err(|e| {
                            Refusal::invalid(format!(
                                "part {:?} captions {}: {e}",
                                spec.role, cap.language
                            ))
                        })?;
                    let bucket = merged_part_cues.entry(cap.language.clone()).or_default();
                    for &place_s in &placements {
                        for c in &cues {
                            let start = c.start + place_s;
                            if start >= plan.seconds {
                                continue;
                            }
                            let end = (c.end + place_s).min(plan.seconds);
                            if end > start + 0.001 {
                                bucket.push(measure::VttCue {
                                    start,
                                    end,
                                    text: c.text.clone(),
                                });
                            }
                        }
                    }
                }
                parts_design.insert(
                    spec.role.clone(),
                    json!({
                        "role": spec.role,
                        "kind": spec.kind,
                        "work": pw.work,
                        "version": pw.version,
                        "rough": pw.info.rough,
                        "mediaType": output_meta.descriptor.media_type,
                        "durationMs": output_meta.duration_ms,
                        "marks": marks_json,
                    }),
                );
            }
        }

        let part_captions: Vec<MadeCaption> = merged_part_cues
            .into_iter()
            .filter_map(|(lang, mut cues)| {
                if cues.is_empty() {
                    return None;
                }
                cues.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.end.total_cmp(&b.end)));
                Some(MadeCaption {
                    language: lang,
                    bytes: measure::format_vtt_cues(&cues).into_bytes(),
                })
            })
            .collect();

        let sound_cues =
            sound::prepare_cues_in(&sounds, plan.seconds, target_lufs, &style, self.sandbox)?;
        notes.has_sound = !sound_cues.is_empty();
        notes.target_lufs = target_lufs;

        let scene_dir = dir.join("scene");
        let mut design = style.design_json();
        if let Some(obj) = design.as_object_mut() {
            obj.insert("parts".to_owned(), Value::Object(parts_design));
        }
        scene::materialize(&scene_dir, &brief, &plan, &session, &design, &visual_parts)?;

        let render_plan = RenderPlan {
            scene_dir,
            width: plan.width,
            height: plan.height,
            fps: brief.fps,
            seconds: plan.seconds,
            cadence_step: style.motion.cadence_step_frames,
            quality: if make.order.rough {
                RenderQuality::Draft
            } else {
                RenderQuality::Delivery
            },
            span: None,
            stills_at: Vec::new(),
        };
        let built = tc.build(&render_plan, &dir.join("tool"))?;
        let render: RenderResult = built.parse_result()?;
        let page_problems = render.page;
        notes.page = page_problems.clone();

        let mut tool_json = serde_json::to_value(facts)
            .map_err(|e| Refusal::unavailable(format!("cannot serialize tool facts: {e}")))?;
        if let Some(obj) = tool_json.as_object_mut() {
            obj.remove("webRuntime");
        }

        let mut settings = Map::new();
        settings.insert("tool".to_owned(), tool_json);
        if let Some(workers) = render.workers {
            settings.insert("workers".to_owned(), json!(workers));
        }
        settings.insert("ffmpeg".to_owned(), json!(ffmpeg_version));
        settings.insert("page".to_owned(), json!(page_problems));
        settings.insert("design".to_owned(), design);
        settings.insert("soundCues".to_owned(), json!(sound_cues));
        settings.insert("rough".to_owned(), json!(make.order.rough));
        settings.insert("resolvedWidth".to_owned(), json!(plan.width));
        settings.insert("resolvedHeight".to_owned(), json!(plan.height));
        settings.insert(checks::NOTES.to_owned(), json!(notes));

        let duration_ms = (plan.seconds * 1000.0).round() as u64;
        let first_click_ms = plan
            .click_marks
            .first()
            .map_or((plan.poster * 1000.0).round() as i64, |c| {
                (c.at * 1000.0).round() as i64
            });
        let mut marks = vec![
            Mark {
                id: "step".to_owned(),
                kind: MarkKind::Time,
                position: MarkPosition::Number(0),
                length: Some(duration_ms),
                words: Some(brief.title.clone()),
            },
            Mark {
                id: "click".to_owned(),
                kind: MarkKind::Time,
                position: MarkPosition::Number(first_click_ms),
                length: Some(0),
                words: plan.click_marks.first().and_then(|c| c.target.clone()),
            },
        ];
        for sm in &plan.step_marks {
            marks.push(Mark {
                id: format!("step:{}", sm.id),
                kind: MarkKind::Time,
                position: MarkPosition::Number((sm.from * 1000.0).round() as i64),
                length: Some(((sm.to - sm.from) * 1000.0).round() as u64),
                words: sm.words.clone(),
            });
        }
        for cm in &plan.click_marks {
            marks.push(Mark {
                id: format!("click:{}", cm.id),
                kind: MarkKind::Time,
                position: MarkPosition::Number((cm.at * 1000.0).round() as i64),
                length: Some(0),
                words: cm.target.clone(),
            });
        }
        marks.extend(part_marks);

        let part_langs: BTreeSet<&str> =
            part_captions.iter().map(|c| c.language.as_str()).collect();
        let caption_map = scene::captions_for(&brief, &plan, language);
        let mut captions: Vec<MadeCaption> = caption_map
            .into_iter()
            .filter(|(lang, _)| !part_langs.contains(lang.as_str()))
            .map(|(language, text)| MadeCaption {
                language,
                bytes: text.into_bytes(),
            })
            .collect();
        captions.extend(part_captions);

        let mut made = Made {
            outputs: Vec::new(),
            alt: brief.alt.clone(),
            captions,
            language: make.order.language.clone().or(chosen_lang),
            rights: brief.effective_rights(),
            people: Vec::new(),
            settings,
            prompt: None,
            seed: None,
            by: By::CODE,
            used_fields: style.used_fields,
            not_followed: style.not_followed,
            adjustments: Vec::new(),
            check_results: Vec::new(),
            marks,
        };

        let silent = dir.join("silent.mp4");
        let Some(film_rel) = render.film.as_deref() else {
            if page_problems.is_empty() {
                return Err(Refusal::unavailable(format!(
                    "tool {:?} produced no film output",
                    tc.name()
                )));
            }
            return Ok(made);
        };
        let silent_bytes = built.read_file(film_rel)?;
        std::fs::write(&silent, silent_bytes)
            .map_err(|e| Refusal::unavailable(format!("{}: {e}", silent.display())))?;

        let finished = dir.join("film.mp4");
        let sound_report = if sound_cues.is_empty() {
            sound::join_video_only_in(&silent, &finished, self.sandbox)?;
            None
        } else {
            let report = sound::mix_and_join_in(
                &sounds,
                &sound_cues,
                plan.seconds,
                target_lufs,
                style.sound.stereo_width,
                &silent,
                &finished,
                self.sandbox,
            )?;
            if let Some(obj) = made.settings.get_mut("soundReport") {
                *obj = json!(report);
            } else {
                made.settings
                    .insert("soundReport".to_owned(), json!(report));
            }
            Some(report)
        };
        made.check_results = checks::evaluate_offered_entry_checks(
            make.entry_checks,
            sound_report.as_ref(),
            target_lufs,
        );

        let picture = measure::picture_in(&finished, self.sandbox)?;
        let pixels = Pixels {
            width: picture.width,
            height: picture.height,
        };
        made.outputs.push(MadeOutput {
            role: "film".to_owned(),
            bytes: read(&finished)?,
            media_type: "video/mp4".to_owned(),
            pixels: Some(pixels),
            duration_ms: Some(picture.frames * 1000 / u64::from(brief.fps)),
        });

        let last = picture.frames.saturating_sub(1);
        let poster = dir.join("poster.png");
        tile_in(
            &finished,
            &[frame_at(plan.seconds, brief.fps, plan.poster).min(last)],
            1,
            None,
            &poster,
            self.sandbox,
        )?;
        made.outputs.push(MadeOutput {
            role: "poster".to_owned(),
            bytes: read(&poster)?,
            media_type: "image/png".to_owned(),
            pixels: Some(pixels),
            duration_ms: None,
        });

        Ok(made)
    }
}
