//! Resolved `cds` descriptions across all 9 `demo.film` categories (`brand`, `ui`, `journey`,
//! `outline`, `motion`, `sound`, `page`, `tone`, `look`) and `"cgsu-neutral-light"` default.
//! Person's verbatim words always win over derived fields.

use std::collections::BTreeMap;

use cgs::Result;
use cgs::descriptions::{EntryView, MadeNotFollowed};
use cgs::door::Usual;
use cgs::faces::Fonts;
use cgs::noun::PersonNote;
use cgs_tone::{self, Tone, ToneSetting};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::usual;

pub const NEUTRAL_DESCRIPTION: &str = "cgsu-neutral-light";
const TONE_USES_FIELDS: [&str; 4] = ["never", "language-tag", "exclamation-marks", "emoji"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StereoWidth {
    Mono,
    Focused,
    #[default]
    Wide,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DynamicsMode {
    Flat,
    #[default]
    Controlled,
    Wide,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrandParams {
    pub character: Vec<String>,
    pub signature: Option<String>,
    pub never: Vec<String>,
    pub accent: Option<String>,
    pub ground: Option<String>,
    pub ink: Option<String>,
    pub palette: Vec<String>,
    pub polarity: Option<String>,
    pub min_size_px: Option<f64>,
    pub display_face: Vec<String>,
    pub body_face: Vec<String>,
    pub mono_face: Vec<String>,
    pub display_name: Option<String>,
    pub short_name: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LookParams {
    pub brand: Option<String>,
    pub character: Vec<String>,
    pub signature: Option<String>,
    pub never: Vec<String>,
    pub polarity: String,
    pub ground: String,
    pub surface: String,
    pub surface_alt: String,
    pub ink: String,
    pub ink_muted: String,
    pub accent: String,
    pub accent_ink: String,
    pub border: String,
    pub palette: Vec<String>,
    pub info: String,
    pub success: String,
    pub warning: String,
    pub danger: String,
    pub contrast_min: f64,
    pub display_face: Vec<String>,
    pub body_face: Vec<String>,
    pub mono_face: Vec<String>,
    pub type_base_px: f64,
    pub type_ratio: f64,
    pub type_steps_px: Option<Vec<f64>>,
    pub weight_display: f64,
    pub weight_body: f64,
    pub line_height: f64,
    pub line_height_display: f64,
    pub tracking_display_em: f64,
    pub radius_px: f64,
    pub border_width_px: f64,
    pub border_style: String,
    pub pattern: String,
    pub elevation: String,
    pub shadow: Option<String>,
    pub space_base_px: f64,
    pub space_steps: Option<Vec<f64>>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiParams {
    pub character: Vec<String>,
    pub signature: Option<String>,
    pub never: Vec<String>,
    pub look_ref: Option<String>,
    pub motion_ref: Option<String>,
    pub density: String,
    pub density_scale: f64,
    pub input_mode: String,
    pub shortcut_hints: Vec<String>,
    pub focus_indicator: String,
    pub appearance: String,
    pub target_size_px: Option<f64>,
    pub reduced_motion: String,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JourneyParams {
    pub character: Vec<String>,
    pub signature: Option<String>,
    pub never: Vec<String>,
    pub actor: Option<String>,
    pub trigger: Option<String>,
    pub goal: Option<String>,
    pub scope: Option<String>,
    pub progress_cue: String,
    pub time_budget_min: Option<f64>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OutlineParams {
    pub character: Vec<String>,
    pub signature: Option<String>,
    pub never: Vec<String>,
    pub aim: Option<String>,
    pub progression: Option<String>,
    pub flow: Option<String>,
    pub unit: Option<String>,
    pub size_seconds: Option<[f64; 2]>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MotionParams {
    pub character: Vec<String>,
    pub signature: Option<String>,
    pub never: Vec<String>,
    pub move_duration_ms: [f64; 2],
    pub motion_pace: String,
    pub motion_pace_scale: f64,
    pub time_scale: String,
    pub time_scale_factor: f64,
    pub easing: String,
    pub easing_curve: String,
    pub stillness: String,
    pub stillness_hold_ratio: f64,
    pub cadence: String,
    pub cadence_step_frames: u32,
    pub weight: String,
    pub weight_mass: f64,
    pub reveal: Vec<String>,
    pub path: Vec<String>,
    pub overshoot: String,
    pub overshoot_amount: f64,
    pub anticipation: String,
    pub anticipation_ratio: f64,
    pub squash_stretch: String,
    pub squash_stretch_amount: f64,
    pub stagger_ms: f64,
    #[serde(rename = "loop")]
    pub loop_mode: String,
    pub secondary_motion: Vec<String>,
    pub shot_duration_s: Option<[f64; 2]>,
    pub cut_rhythm: String,
    pub transition: String,
    pub audio_sync: String,
    pub camera_move: Vec<String>,
    pub camera_pace: String,
    pub camera_pace_factor: f64,
    pub steadiness: String,
    pub camera_shake_px: f64,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundParams {
    pub loudness_lufs: Option<f64>,
    pub stereo_width: StereoWidth,
    pub attack: String,
    pub default_fade_in_s: f64,
    pub release: String,
    pub default_fade_out_s: f64,
    pub dynamics: DynamicsMode,
    pub tempo_bpm: Option<f64>,
    pub beat_seconds: Option<f64>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageParams {
    pub look_ref: Option<String>,
    pub orientation: Option<String>,
    pub text_alignment: String,
}

#[derive(Clone, Debug)]
pub struct ResolvedDemoStyle {
    pub description_name: String,
    pub rough: bool,
    pub brand: BrandParams,
    pub look: LookParams,
    pub ui: UiParams,
    pub journey: JourneyParams,
    pub outline: OutlineParams,
    pub motion: MotionParams,
    pub sound: SoundParams,
    pub page: PageParams,
    pub tone: Tone,
    pub person_words: Vec<String>,
    pub entry_words: BTreeMap<String, Vec<Value>>,
    pub examples: Vec<Value>,
    pub words_overrides: Vec<String>,
    pub used_fields: BTreeMap<String, Vec<String>>,
    pub not_followed: Vec<MadeNotFollowed>,
    /// How wide a letter of the terminal's face is, in em; `None` without its file.
    pub mono_advance: Option<f64>,
    usual_looks: UsualLooks,
}

/// The look that counts on a light and on a dark ground when nobody describes one.
#[derive(Clone, Debug, Default)]
struct UsualLooks {
    light: LookParams,
    dark: LookParams,
}

impl UsualLooks {
    fn on(&self, polarity: &str) -> &LookParams {
        if polarity == "dark" {
            &self.dark
        } else {
            &self.light
        }
    }
}

impl ResolvedDemoStyle {
    /// Asks the file of the mono face that stands first how wide its letters are: the grid of the
    /// terminal is laid out by that, and a guess leaves the cursor and marks beside their letters.
    pub fn measure_mono(&mut self, fonts: &Fonts) {
        self.mono_advance = self
            .look
            .mono_face
            .first()
            .and_then(|family| fonts.named(family)?.face(400, false))
            .and_then(|face| cgs_convert::advances_em(&face.bytes, 400.0, "M"))
            .and_then(|advances| advances.first().copied().flatten());
    }

    /// Where an order starts that nobody described, from this generator's own copy.
    pub fn neutral(rough: bool) -> Self {
        Self::from_usual(rough, usual::copy())
    }

    /// Where every order starts: what `cds` calls usual, read by the code that reads a described
    /// entry, first from this generator's copy and then from the door's answer.
    pub fn from_usual(rough: bool, door: &Usual) -> Self {
        let mut s = Self::empty(rough);
        let mut polarity = "light".to_owned();
        for usual in [usual::copy(), door] {
            for (dark, mut entry) in [
                (false, usual.entry("look")),
                (true, usual.entry_on_dark("look")),
            ] {
                // The ground is chosen below, when both looks are read.
                if let Some(said) = entry.value("polarity").and_then(Value::as_str)
                    && matches!(said, "light" | "dark")
                {
                    polarity = said.to_owned();
                }
                entry.fields.retain(|f| f.id != "polarity");
                s.look = if dark {
                    s.usual_looks.dark.clone()
                } else {
                    s.usual_looks.light.clone()
                };
                s.apply_look("look", &entry, false, false);
                if dark {
                    s.usual_looks.dark = s.look.clone();
                } else {
                    s.usual_looks.light = s.look.clone();
                }
            }
            s.apply_ui(&usual.entry("ui"), false, false);
            s.apply_journey(&usual.entry("journey"));
            s.apply_motion(&usual.entry("motion"), false);
            s.apply_sound(&usual.entry("sound"));
            s.apply_page(&usual.entry("page"), false);
        }
        s.look = s.usual_looks.light.clone();
        s.set_polarity(&polarity);
        // Nobody asked for any of it, so nothing is followed; the recording decides its own format
        // when the order names none.
        s.page.orientation = None;
        s.used_fields.clear();
        s.not_followed.clear();
        s
    }

    fn empty(rough: bool) -> Self {
        Self {
            description_name: NEUTRAL_DESCRIPTION.to_owned(),
            rough,
            brand: BrandParams::default(),
            look: LookParams::default(),
            ui: UiParams::default(),
            journey: JourneyParams::default(),
            outline: OutlineParams::default(),
            motion: MotionParams::default(),
            sound: SoundParams::default(),
            page: PageParams::default(),
            tone: Tone::default(),
            person_words: Vec::new(),
            entry_words: BTreeMap::new(),
            examples: Vec::new(),
            words_overrides: Vec::new(),
            used_fields: BTreeMap::new(),
            not_followed: Vec::new(),
            mono_advance: None,
            usual_looks: UsualLooks::default(),
        }
    }

    /// Resolves all 9 `cds` categories (`brand`, `ui`, `journey`, `outline`, `motion`, `sound`,
    /// `page`, `tone`, `look`) and applies verbatim `person_words` so the person's words win.
    pub fn resolve(
        entries: &BTreeMap<String, EntryView>,
        person_words: &[PersonNote],
        rough: bool,
    ) -> Result<Self> {
        Self::resolve_with_usual(entries, person_words, rough, usual::copy())
    }

    /// The same, from what the door says counts when nobody says anything.
    pub fn resolve_with_usual(
        entries: &BTreeMap<String, EntryView>,
        person_words: &[PersonNote],
        rough: bool,
        usual: &Usual,
    ) -> Result<Self> {
        let mut s = Self::from_usual(rough, usual);
        let mut names = Vec::new();
        for (cat, entry) in entries {
            names.push(format!("{cat}:{}", entry.resolved));
            if !entry.words.is_empty() {
                let words: Vec<Value> = entry
                    .words
                    .iter()
                    .map(|w| json!({ "level": w.level, "text": w.text }))
                    .collect();
                s.entry_words.insert(cat.clone(), words);
            }
            for ex in &entry.examples {
                s.examples.push(json!({
                    "category": cat,
                    "level": ex.level,
                    "id": ex.id,
                    "shows": ex.shows,
                    "like": ex.like,
                    "note": ex.note,
                }));
            }
        }
        if !names.is_empty() {
            s.description_name = names.join(", ");
        }
        s.person_words = person_words.iter().map(|p| p.text.clone()).collect();

        // Resolve `look` from explicit `look`, else `ui.look`, else `page.look`.
        let ref_look = entries
            .get("ui")
            .and_then(|e| find_ref(e, "look"))
            .or_else(|| entries.get("page").and_then(|e| find_ref(e, "look")));
        let ref_brand = entries
            .get("look")
            .or(ref_look)
            .and_then(|e| find_ref(e, "brand"));

        // Brand acts as the baseline palette/type fallback before `look` overrides it.
        if let Some(brand) = entries.get("brand") {
            s.apply_brand(brand, true);
        } else if let Some(brand) = ref_brand {
            s.apply_brand(brand, false);
        }

        let has_brand_ref = entries.get("brand").is_some() || ref_brand.is_some();
        if let Some(look_entry) = entries.get("look") {
            s.apply_look("look", look_entry, true, has_brand_ref);
        } else if let Some(look_entry) = ref_look {
            s.apply_look("look", look_entry, false, has_brand_ref);
        }

        if let Some(page) = entries.get("page") {
            s.apply_page(page, entries.get("look").is_some());
        }
        if let Some(ui) = entries.get("ui") {
            s.apply_ui(
                ui,
                entries.get("look").is_some(),
                entries.get("motion").is_some(),
            );
        }
        if let Some(journey) = entries.get("journey") {
            s.apply_journey(journey);
        }
        if let Some(outline) = entries.get("outline") {
            s.apply_outline(outline);
        }

        // Resolve `motion` from explicit `motion`, else `ui.motion` reference.
        let ref_motion = entries.get("ui").and_then(|e| find_ref(e, "motion"));
        if let Some(motion) = entries.get("motion") {
            s.apply_motion(motion, true);
        } else if let Some(motion) = ref_motion {
            s.apply_motion(motion, false);
        }

        if let Some(sound) = entries.get("sound") {
            s.apply_sound(sound);
        }
        if let Some(tone_entry) = entries.get("tone") {
            let inputs = tone_entry
                .fields
                .iter()
                .filter(|f| TONE_USES_FIELDS.contains(&f.id.as_str()))
                .map(|f| cgs_tone::FieldInput {
                    id: &f.id,
                    value: f.value.as_ref(),
                    example: f.example.as_ref().map(|ex| cgs_tone::ExampleWordsRef {
                        id: &ex.id,
                        level: &ex.level,
                        note: &ex.note,
                    }),
                });
            let read = Tone::read(inputs);
            for nf in read.not_followed {
                s.not_followed.push(MadeNotFollowed {
                    category: "tone".to_owned(),
                    field: nf.field,
                    value: nf.value,
                    reason: nf.reason,
                });
            }
            for fid in read.used_fields {
                mark_in(&mut s.used_fields, "tone", &fid);
            }
            s.tone = read.tone;
        }

        s.apply_person_words(entries, ref_look, ref_motion, person_words);
        Ok(s)
    }

    pub fn design_json(&self) -> Value {
        json!({
            "description": self.description_name,
            "rough": self.rough,
            "personWords": self.person_words,
            "wordsOverrides": self.words_overrides,
            "entryWords": self.entry_words,
            "examples": self.examples,
            "brand": self.brand,
            "look": self.look,
            "ui": self.ui,
            "journey": self.journey,
            "outline": self.outline,
            "motion": self.motion,
            "sound": self.sound,
            "page": self.page,
            "tone": self.tone,
        })
    }

    pub fn readable_px(&self) -> f64 {
        crate::timing::READABLE
    }

    pub fn tone_language_tag(&self) -> Option<&str> {
        match &self.tone.language_tag {
            Some(ToneSetting::Value(tag)) => Some(tag.as_str()),
            _ => None,
        }
    }

    fn mark(&mut self, cat: &str, field: &str) {
        mark_in(&mut self.used_fields, cat, field);
    }

    fn reject(&mut self, cat: &str, field: &str, val: &Value, reason: impl Into<String>) {
        self.not_followed.push(MadeNotFollowed {
            category: cat.to_owned(),
            field: field.to_owned(),
            value: val.clone(),
            reason: reason.into(),
        });
    }

    fn override_with_words(
        &mut self,
        cat: &str,
        field: &str,
        entry: Option<&EntryView>,
        declared: bool,
        why: &str,
    ) {
        self.words_overrides.push(format!("{cat}.{field}: {why}"));
        if let Some(list) = self.used_fields.get_mut(cat) {
            list.retain(|f| f != field);
        }
        if declared && let Some(val) = entry.and_then(|e| e.value(field)) {
            if let Some(existing) = self
                .not_followed
                .iter_mut()
                .find(|nf| nf.category == cat && nf.field == field)
            {
                existing.reason = format!("overridden by person's verbatim words: {why}");
                existing.value = val.clone();
            } else {
                self.not_followed.push(MadeNotFollowed {
                    category: cat.to_owned(),
                    field: field.to_owned(),
                    value: val.clone(),
                    reason: format!("overridden by person's verbatim words: {why}"),
                });
            }
        }
    }

    /// A light or a dark ground with its usual surfaces, inks and lines. The terminal and the
    /// accent keep their colours.
    fn set_polarity(&mut self, polarity: &str) {
        let usual = self.usual_looks.on(polarity).clone();
        self.look.polarity = polarity.to_owned();
        self.look.ground = usual.ground;
        self.look.surface = usual.surface;
        self.look.surface_alt = usual.surface_alt;
        self.look.ink = usual.ink;
        self.look.ink_muted = usual.ink_muted;
        self.look.border = usual.border;
    }

    fn apply_brand(&mut self, entry: &EntryView, record_used: bool) {
        let cat = "brand";
        if let Some(v) = entry.value("polarity") {
            match v.as_str() {
                Some("light" | "dark") => {
                    let pol = v.as_str().unwrap_or("light").to_owned();
                    self.brand.polarity = Some(pol.clone());
                    self.set_polarity(&pol);
                    mark_if(&mut self.used_fields, record_used, cat, "polarity");
                }
                Some("substrate") => {
                    if record_used {
                        self.reject(
                            cat,
                            "polarity",
                            v,
                            "substrate polarity is for physical print, not screen demos",
                        );
                    }
                }
                _ if record_used => self.reject(cat, "polarity", v, "expected light or dark"),
                _ => {}
            }
        }
        for (fid, dst, look_dst) in [
            ("accent", &mut self.brand.accent, &mut self.look.accent),
            ("ground", &mut self.brand.ground, &mut self.look.ground),
            ("ink", &mut self.brand.ink, &mut self.look.ink),
        ] {
            if let Some(s) = entry.value(fid).and_then(Value::as_str) {
                *dst = Some(s.to_owned());
                *look_dst = s.to_owned();
                mark_if(&mut self.used_fields, record_used, cat, fid);
            }
        }
        if let Some(list) = entry.value("palette").and_then(str_list) {
            self.brand.palette = list.clone();
            self.look.palette = list;
            mark_if(&mut self.used_fields, record_used, cat, "palette");
        }
        for (fid, dst, look_dst) in [
            (
                "display-face",
                &mut self.brand.display_face,
                &mut self.look.display_face,
            ),
            (
                "body-face",
                &mut self.brand.body_face,
                &mut self.look.body_face,
            ),
            (
                "mono-face",
                &mut self.brand.mono_face,
                &mut self.look.mono_face,
            ),
        ] {
            if let Some(list) = entry.value(fid).and_then(str_list) {
                *dst = list.clone();
                *look_dst = list;
                mark_if(&mut self.used_fields, record_used, cat, fid);
            }
        }
        if let Some(s) = entry.value("display-name").and_then(Value::as_str) {
            self.brand.display_name = Some(s.to_owned());
            mark_if(&mut self.used_fields, record_used, cat, "display-name");
        }
        if let Some(s) = entry.value("short-name").and_then(Value::as_str) {
            self.brand.short_name = Some(s.to_owned());
            mark_if(&mut self.used_fields, record_used, cat, "short-name");
        }
    }

    fn apply_look(&mut self, cat: &str, entry: &EntryView, record_used: bool, has_brand: bool) {
        if let Some(v) = entry.value("brand") {
            if let Some(s) = v.as_str()
                && has_brand
            {
                self.look.brand = Some(s.to_owned());
                mark_if(&mut self.used_fields, record_used, cat, "brand");
            } else if record_used {
                self.reject(cat, "brand", v, "referenced brand entry not resolved");
            }
        }
        if let Some(v) = entry.value("polarity") {
            match v.as_str() {
                Some(pol @ ("light" | "dark")) => {
                    self.set_polarity(pol);
                    mark_if(&mut self.used_fields, record_used, cat, "polarity");
                }
                _ if record_used => self.reject(cat, "polarity", v, "expected light or dark"),
                _ => {}
            }
        }
        for (fid, dst) in [
            ("ground", &mut self.look.ground),
            ("surface", &mut self.look.surface),
            ("surface-alt", &mut self.look.surface_alt),
            ("ink", &mut self.look.ink),
            ("ink-muted", &mut self.look.ink_muted),
            ("accent", &mut self.look.accent),
            ("border", &mut self.look.border),
        ] {
            if let Some(s) = entry.value(fid).and_then(Value::as_str) {
                *dst = s.to_owned();
                mark_if(&mut self.used_fields, record_used, cat, fid);
            }
        }
        if let Some(list) = entry.value("palette").and_then(str_list) {
            self.look.palette = list;
            mark_if(&mut self.used_fields, record_used, cat, "palette");
        }
        for (fid, dst) in [
            ("display-face", &mut self.look.display_face),
            ("body-face", &mut self.look.body_face),
            ("mono-face", &mut self.look.mono_face),
        ] {
            if let Some(list) = entry.value(fid).and_then(str_list) {
                *dst = list;
                mark_if(&mut self.used_fields, record_used, cat, fid);
            }
        }
        let mut rejections: Vec<(&str, &Value, String)> = Vec::new();
        for (fid, dst, min, max, strict_min) in [
            (
                "type-base",
                &mut self.look.type_base_px,
                1.0,
                f64::INFINITY,
                false,
            ),
            (
                "type-ratio",
                &mut self.look.type_ratio,
                1.0,
                f64::INFINITY,
                false,
            ),
            (
                "weight-display",
                &mut self.look.weight_display,
                1.0,
                1000.0,
                false,
            ),
            (
                "weight-body",
                &mut self.look.weight_body,
                1.0,
                1000.0,
                false,
            ),
            (
                "line-height",
                &mut self.look.line_height,
                0.0,
                f64::INFINITY,
                true,
            ),
            (
                "line-height-display",
                &mut self.look.line_height_display,
                0.0,
                f64::INFINITY,
                true,
            ),
            (
                "radius",
                &mut self.look.radius_px,
                0.0,
                f64::INFINITY,
                false,
            ),
            (
                "border-width",
                &mut self.look.border_width_px,
                0.0,
                f64::INFINITY,
                false,
            ),
            (
                "space-base",
                &mut self.look.space_base_px,
                1.0,
                f64::INFINITY,
                false,
            ),
        ] {
            if let Some(v) = entry.value(fid) {
                let valid = v.as_f64().filter(|&x| {
                    x.is_finite() && (if strict_min { x > min } else { x >= min }) && x <= max
                });
                if let Some(n) = valid {
                    *dst = n;
                    mark_if(&mut self.used_fields, record_used, cat, fid);
                } else if record_used {
                    rejections.push((fid, v, format!("value out of range for {fid}")));
                }
            }
        }
        for (fid, v, msg) in rejections {
            self.reject(cat, fid, v, msg);
        }
        if let Some(v) = entry.value("tracking-display") {
            if let Some(n) = v.as_f64().filter(|x| x.is_finite()) {
                self.look.tracking_display_em = n;
                mark_if(&mut self.used_fields, record_used, cat, "tracking-display");
            } else if record_used {
                self.reject(cat, "tracking-display", v, "expected finite em value");
            }
        }
        if let Some(v) = entry.value("border-style") {
            match v.as_str() {
                Some(s @ ("solid" | "dashed" | "dotted")) => {
                    self.look.border_style = s.to_owned();
                    mark_if(&mut self.used_fields, record_used, cat, "border-style");
                }
                _ if record_used => {
                    self.reject(cat, "border-style", v, "expected solid, dashed, or dotted");
                }
                _ => {}
            }
        }
        if let Some(v) = entry.value("elevation") {
            match v.as_str() {
                Some(s @ ("flat" | "hairline" | "soft-shadow" | "hard-shadow")) => {
                    self.look.elevation = s.to_owned();
                    mark_if(&mut self.used_fields, record_used, cat, "elevation");
                }
                _ if record_used => {
                    self.reject(
                        cat,
                        "elevation",
                        v,
                        "expected flat, hairline, soft-shadow, or hard-shadow",
                    );
                }
                _ => {}
            }
        }
        if let Some(s) = entry.value("shadow").and_then(Value::as_str) {
            self.look.shadow = Some(s.to_owned());
            mark_if(&mut self.used_fields, record_used, cat, "shadow");
        }
    }

    fn apply_ui(&mut self, entry: &EntryView, has_explicit_look: bool, has_explicit_motion: bool) {
        let cat = "ui";
        if let Some(v) = entry.value("look") {
            if let Some(s) = v.as_str()
                && (has_explicit_look || find_ref(entry, "look").is_some())
            {
                self.ui.look_ref = Some(s.to_owned());
                self.mark(cat, "look");
            } else {
                self.reject(cat, "look", v, "referenced look entry not resolved");
            }
        }
        if let Some(v) = entry.value("motion") {
            if let Some(s) = v.as_str()
                && (has_explicit_motion || find_ref(entry, "motion").is_some())
            {
                self.ui.motion_ref = Some(s.to_owned());
                self.mark(cat, "motion");
            } else {
                self.reject(cat, "motion", v, "referenced motion entry not resolved");
            }
        }
        if let Some(v) = entry.value("density") {
            match v.as_str() {
                Some("compact") => {
                    self.ui.density = "compact".to_owned();
                    self.ui.density_scale = 0.85;
                    self.mark(cat, "density");
                }
                Some("comfortable") => {
                    self.ui.density = "comfortable".to_owned();
                    self.ui.density_scale = 1.0;
                    self.mark(cat, "density");
                }
                Some("spacious") => {
                    self.ui.density = "spacious".to_owned();
                    self.ui.density_scale = 1.25;
                    self.mark(cat, "density");
                }
                _ => self.reject(
                    cat,
                    "density",
                    v,
                    "expected compact, comfortable, or spacious",
                ),
            }
        }
        if let Some(s) = entry.value("input-mode").and_then(Value::as_str) {
            self.ui.input_mode = s.to_owned();
            self.mark(cat, "input-mode");
        }
        if let Some(list) = entry.value("shortcut-hints").and_then(str_list) {
            self.ui.shortcut_hints = list;
            self.mark(cat, "shortcut-hints");
        }
        if let Some(s) = entry.value("focus-indicator").and_then(Value::as_str) {
            self.ui.focus_indicator = s.to_owned();
            self.mark(cat, "focus-indicator");
        }
        if let Some(v) = entry.value("target-size") {
            match v.as_f64().filter(|x| x.is_finite() && *x >= 0.0) {
                Some(px) => {
                    self.ui.target_size_px = Some(px);
                    self.mark(cat, "target-size");
                }
                None => self.reject(cat, "target-size", v, "expected non-negative px"),
            }
        }
        if let Some(v) = entry.value("reduced-motion") {
            match v.as_str() {
                Some(mode @ ("none" | "opacity-only" | "essential-only")) => {
                    self.ui.reduced_motion = mode.to_owned();
                    self.mark(cat, "reduced-motion");
                }
                _ => self.reject(
                    cat,
                    "reduced-motion",
                    v,
                    "expected none, opacity-only, or essential-only",
                ),
            }
        }
    }

    fn apply_journey(&mut self, entry: &EntryView) {
        let cat = "journey";
        if let Some(s) = entry.value("progress-cue").and_then(Value::as_str) {
            self.journey.progress_cue = s.to_owned();
            self.mark(cat, "progress-cue");
        }
    }

    fn apply_outline(&mut self, entry: &EntryView) {
        let cat = "outline";
        if let Some(v) = entry.value("unit") {
            match v.as_str() {
                Some("seconds") => {
                    self.outline.unit = Some("seconds".to_owned());
                    self.mark(cat, "unit");
                }
                _ => self.reject(
                    cat,
                    "unit",
                    v,
                    "demo.film measures duration in seconds only",
                ),
            }
        }
        if let Some(v) = entry.value("size") {
            if self.outline.unit.as_deref().is_none_or(|u| u == "seconds")
                && let Some(range) = range_pair(v, 0.0)
            {
                self.outline.size_seconds = Some(range);
                self.mark(cat, "size");
            } else {
                self.reject(
                    cat,
                    "size",
                    v,
                    "expected [min, max] seconds when outline.unit is seconds",
                );
            }
        }
    }

    fn apply_page(&mut self, entry: &EntryView, has_explicit_look: bool) {
        let cat = "page";
        if let Some(v) = entry.value("look") {
            if let Some(s) = v.as_str()
                && (has_explicit_look || find_ref(entry, "look").is_some())
            {
                self.page.look_ref = Some(s.to_owned());
                self.mark(cat, "look");
            } else {
                self.reject(cat, "look", v, "referenced look entry not resolved");
            }
        }
        if let Some(v) = entry.value("orientation") {
            match v.as_str() {
                Some(ori @ ("portrait" | "landscape" | "square")) => {
                    self.page.orientation = Some(ori.to_owned());
                    self.mark(cat, "orientation");
                }
                _ => self.reject(
                    cat,
                    "orientation",
                    v,
                    "expected portrait, landscape, or square",
                ),
            }
        }
        if let Some(v) = entry.value("text-alignment") {
            match v.as_str() {
                Some(align @ ("left" | "centre" | "right" | "justify")) => {
                    self.page.text_alignment = align.to_owned();
                    self.mark(cat, "text-alignment");
                }
                _ => self.reject(
                    cat,
                    "text-alignment",
                    v,
                    "expected left, centre, right, or justify",
                ),
            }
        }
    }

    fn apply_motion(&mut self, entry: &EntryView, record_used: bool) {
        let cat = "motion";
        if let Some(v) = entry.value("move-duration") {
            match range_pair(v, 0.0) {
                Some(r) => {
                    self.motion.move_duration_ms = r;
                    mark_if(&mut self.used_fields, record_used, cat, "move-duration");
                }
                None if record_used => {
                    self.reject(cat, "move-duration", v, "expected [min, max] ms >= 0");
                }
                None => {}
            }
        }
        if let Some(v) = entry.value("motion-pace") {
            match v.as_str() {
                Some("subtle") => {
                    self.motion.motion_pace = "subtle".to_owned();
                    self.motion.motion_pace_scale = 0.7;
                    mark_if(&mut self.used_fields, record_used, cat, "motion-pace");
                }
                Some("measured") => {
                    self.motion.motion_pace = "measured".to_owned();
                    self.motion.motion_pace_scale = 1.0;
                    mark_if(&mut self.used_fields, record_used, cat, "motion-pace");
                }
                Some("brisk") => {
                    self.motion.motion_pace = "brisk".to_owned();
                    self.motion.motion_pace_scale = 1.35;
                    mark_if(&mut self.used_fields, record_used, cat, "motion-pace");
                }
                _ if record_used => {
                    self.reject(cat, "motion-pace", v, "expected subtle, measured, or brisk");
                }
                _ => {}
            }
        }
        if let Some(v) = entry.value("time-scale") {
            match v.as_str() {
                Some("real-time") => {
                    self.motion.time_scale = "real-time".to_owned();
                    self.motion.time_scale_factor = 1.0;
                    mark_if(&mut self.used_fields, record_used, cat, "time-scale");
                }
                Some("slow-motion") => {
                    self.motion.time_scale = "slow-motion".to_owned();
                    self.motion.time_scale_factor = 0.5;
                    mark_if(&mut self.used_fields, record_used, cat, "time-scale");
                }
                Some("time-lapse") => {
                    self.motion.time_scale = "time-lapse".to_owned();
                    self.motion.time_scale_factor = 2.0;
                    mark_if(&mut self.used_fields, record_used, cat, "time-scale");
                }
                _ if record_used => {
                    self.reject(
                        cat,
                        "time-scale",
                        v,
                        "expected real-time, slow-motion, or time-lapse",
                    );
                }
                _ => {}
            }
        }
        if let Some(v) = entry.value("easing") {
            let curve = match v.as_str() {
                Some("linear") => Some("linear".to_owned()),
                Some("ease-out") => Some("cubic-bezier(0.22, 1, 0.36, 1)".to_owned()),
                Some("ease-in") => Some("cubic-bezier(0.4, 0, 1, 1)".to_owned()),
                Some("ease-in-out") => Some("cubic-bezier(0.45, 0, 0.55, 1)".to_owned()),
                Some("stepped") => Some("steps(4, end)".to_owned()),
                _ => None,
            };
            if let Some(c) = curve {
                self.motion.easing = v.as_str().unwrap_or_default().to_owned();
                self.motion.easing_curve = c;
                mark_if(&mut self.used_fields, record_used, cat, "easing");
            } else if record_used {
                self.reject(
                    cat,
                    "easing",
                    v,
                    "unsupported easing (expected linear, ease-in, ease-out, ease-in-out, or stepped)",
                );
            }
        }
        if let Some(v) = entry.value("stillness") {
            match v.as_str() {
                Some("none") => {
                    self.motion.stillness = "none".to_owned();
                    self.motion.stillness_hold_ratio = 0.0;
                    mark_if(&mut self.used_fields, record_used, cat, "stillness");
                }
                Some("brief") => {
                    self.motion.stillness = "brief".to_owned();
                    self.motion.stillness_hold_ratio = 0.15;
                    mark_if(&mut self.used_fields, record_used, cat, "stillness");
                }
                Some("measured") => {
                    self.motion.stillness = "measured".to_owned();
                    self.motion.stillness_hold_ratio = 0.35;
                    mark_if(&mut self.used_fields, record_used, cat, "stillness");
                }
                Some("dominant") => {
                    self.motion.stillness = "dominant".to_owned();
                    self.motion.stillness_hold_ratio = 0.65;
                    mark_if(&mut self.used_fields, record_used, cat, "stillness");
                }
                _ if record_used => {
                    self.reject(
                        cat,
                        "stillness",
                        v,
                        "expected none, brief, measured, or dominant",
                    );
                }
                _ => {}
            }
        }
        if let Some(v) = entry.value("cadence") {
            match v.as_str() {
                Some("ones") => {
                    self.motion.cadence = "ones".to_owned();
                    self.motion.cadence_step_frames = 1;
                    mark_if(&mut self.used_fields, record_used, cat, "cadence");
                }
                Some("twos") => {
                    self.motion.cadence = "twos".to_owned();
                    self.motion.cadence_step_frames = 2;
                    mark_if(&mut self.used_fields, record_used, cat, "cadence");
                }
                Some("threes") => {
                    self.motion.cadence = "threes".to_owned();
                    self.motion.cadence_step_frames = 3;
                    mark_if(&mut self.used_fields, record_used, cat, "cadence");
                }
                Some("fours") => {
                    self.motion.cadence = "fours".to_owned();
                    self.motion.cadence_step_frames = 4;
                    mark_if(&mut self.used_fields, record_used, cat, "cadence");
                }
                _ if record_used => {
                    self.reject(cat, "cadence", v, "expected ones, twos, threes, or fours");
                }
                _ => {}
            }
        }
        if let Some(v) = entry.value("path") {
            if let Some(list) = str_list(v)
                && !list.is_empty()
                && list.iter().all(|m| matches!(m.as_str(), "linear" | "arc"))
            {
                self.motion.path = list;
                mark_if(&mut self.used_fields, record_used, cat, "path");
            } else if record_used {
                self.reject(cat, "path", v, "expected linear or arc pointer trajectory");
            }
        }
        for (fid, dst) in [
            ("cut-rhythm", &mut self.motion.cut_rhythm),
            ("audio-sync", &mut self.motion.audio_sync),
        ] {
            if let Some(s) = entry.value(fid).and_then(Value::as_str) {
                *dst = s.to_owned();
                mark_if(&mut self.used_fields, record_used, cat, fid);
            }
        }
        if let Some(v) = entry.value("camera-move") {
            if let Some(list) = str_list(v) {
                let supported = |m: &str| {
                    matches!(
                        m,
                        "static"
                            | "pan"
                            | "tilt"
                            | "dolly"
                            | "truck"
                            | "pedestal"
                            | "tracking"
                            | "zoom"
                            | "drift"
                    )
                };
                if list.iter().any(|m| !supported(m)) {
                    if record_used {
                        self.reject(
                            cat,
                            "camera-move",
                            v,
                            "unsupported 3D or interactive camera move (only 2D pan/zoom/static supported)",
                        );
                    }
                } else {
                    self.motion.camera_move = list;
                    mark_if(&mut self.used_fields, record_used, cat, "camera-move");
                }
            } else if record_used {
                self.reject(cat, "camera-move", v, "expected list of camera moves");
            }
        }
        if let Some(v) = entry.value("camera-pace") {
            match v.as_str() {
                Some("creep") => {
                    self.motion.camera_pace = "creep".to_owned();
                    self.motion.camera_pace_factor = 0.25;
                    mark_if(&mut self.used_fields, record_used, cat, "camera-pace");
                }
                Some("slow") => {
                    self.motion.camera_pace = "slow".to_owned();
                    self.motion.camera_pace_factor = 0.5;
                    mark_if(&mut self.used_fields, record_used, cat, "camera-pace");
                }
                Some("measured") => {
                    self.motion.camera_pace = "measured".to_owned();
                    self.motion.camera_pace_factor = 1.0;
                    mark_if(&mut self.used_fields, record_used, cat, "camera-pace");
                }
                Some("brisk") => {
                    self.motion.camera_pace = "brisk".to_owned();
                    self.motion.camera_pace_factor = 1.5;
                    mark_if(&mut self.used_fields, record_used, cat, "camera-pace");
                }
                Some("whip") => {
                    self.motion.camera_pace = "whip".to_owned();
                    self.motion.camera_pace_factor = 2.5;
                    mark_if(&mut self.used_fields, record_used, cat, "camera-pace");
                }
                _ if record_used => {
                    self.reject(
                        cat,
                        "camera-pace",
                        v,
                        "expected creep, slow, measured, brisk, or whip",
                    );
                }
                _ => {}
            }
        }
    }

    fn apply_sound(&mut self, entry: &EntryView) {
        let cat = "sound";
        if let Some(v) = entry.value("loudness") {
            match v
                .as_f64()
                .filter(|x| x.is_finite() && (-70.0..=-5.0).contains(x))
            {
                Some(lufs) => {
                    self.sound.loudness_lufs = Some(lufs);
                    self.mark(cat, "loudness");
                }
                None => self.reject(cat, "loudness", v, "expected LUFS in -70..=-5"),
            }
        }
        if let Some(v) = entry.value("stereo-width") {
            match v.as_str() {
                Some("mono") => {
                    self.sound.stereo_width = StereoWidth::Mono;
                    self.mark(cat, "stereo-width");
                }
                Some("focused") => {
                    self.sound.stereo_width = StereoWidth::Focused;
                    self.mark(cat, "stereo-width");
                }
                Some("wide") => {
                    self.sound.stereo_width = StereoWidth::Wide;
                    self.mark(cat, "stereo-width");
                }
                _ => self.reject(cat, "stereo-width", v, "expected mono, focused, or wide"),
            }
        }
        if let Some(v) = entry.value("attack") {
            match v.as_str() {
                Some("immediate") => {
                    self.sound.attack = "immediate".to_owned();
                    self.sound.default_fade_in_s = 0.0;
                    self.mark(cat, "attack");
                }
                Some("gentle") => {
                    self.sound.attack = "gentle".to_owned();
                    self.sound.default_fade_in_s = 0.04;
                    self.mark(cat, "attack");
                }
                Some("swell") => {
                    self.sound.attack = "swell".to_owned();
                    self.sound.default_fade_in_s = 0.6;
                    self.mark(cat, "attack");
                }
                _ => self.reject(cat, "attack", v, "expected immediate, gentle, or swell"),
            }
        }
        if let Some(v) = entry.value("release") {
            match v.as_str() {
                Some("clean-stop") => {
                    self.sound.release = "clean-stop".to_owned();
                    self.sound.default_fade_out_s = 0.005;
                    self.mark(cat, "release");
                }
                Some("ring-out") => {
                    self.sound.release = "ring-out".to_owned();
                    self.sound.default_fade_out_s = 0.0;
                    self.mark(cat, "release");
                }
                Some("fade-out") => {
                    self.sound.release = "fade-out".to_owned();
                    self.sound.default_fade_out_s = 0.5;
                    self.mark(cat, "release");
                }
                _ => self.reject(
                    cat,
                    "release",
                    v,
                    "expected clean-stop, ring-out, or fade-out (seamless looping not implemented)",
                ),
            }
        }
        if let Some(v) = entry.value("tempo") {
            match v.as_f64().filter(|x| x.is_finite() && *x >= 1.0) {
                Some(bpm) => {
                    self.sound.tempo_bpm = Some(bpm);
                    self.sound.beat_seconds = Some(60.0 / bpm);
                    self.mark(cat, "tempo");
                }
                None => self.reject(cat, "tempo", v, "expected positive BPM"),
            }
        }
    }

    fn apply_person_words(
        &mut self,
        entries: &BTreeMap<String, EntryView>,
        ref_look: Option<&EntryView>,
        ref_motion: Option<&EntryView>,
        person_words: &[PersonNote],
    ) {
        let motion_entry = entries.get("motion").or(ref_motion);
        let sound_entry = entries.get("sound");
        let look_entry = entries.get("look").or(ref_look);
        let ui_entry = entries.get("ui");

        for note in person_words {
            let lower = note.text.to_ascii_lowercase();

            for (phrase, name, step) in [
                ("cadence ones", "ones", 1),
                ("on ones", "ones", 1),
                ("cadence twos", "twos", 2),
                ("on twos", "twos", 2),
                ("cadence threes", "threes", 3),
                ("on threes", "threes", 3),
                ("cadence fours", "fours", 4),
                ("on fours", "fours", 4),
            ] {
                if has_affirmative_phrase(&lower, phrase) {
                    let had = motion_entry.and_then(|e| e.value("cadence")).is_some();
                    self.motion.cadence = name.to_owned();
                    self.motion.cadence_step_frames = step;
                    if had {
                        self.override_with_words(
                            "motion",
                            "cadence",
                            motion_entry,
                            entries.contains_key("motion"),
                            phrase,
                        );
                    }
                }
            }

            if let Some(lufs) = extract_lufs(&lower) {
                let had = sound_entry.and_then(|e| e.value("loudness")).is_some();
                self.sound.loudness_lufs = Some(lufs);
                if had {
                    self.override_with_words(
                        "sound",
                        "loudness",
                        sound_entry,
                        entries.contains_key("sound"),
                        &format!("{lufs} LUFS"),
                    );
                }
            }

            for (phrase, width) in [
                ("mono audio", StereoWidth::Mono),
                ("stereo mono", StereoWidth::Mono),
                ("focused stereo", StereoWidth::Focused),
                ("wide stereo", StereoWidth::Wide),
            ] {
                if has_affirmative_phrase(&lower, phrase) {
                    let had = sound_entry.and_then(|e| e.value("stereo-width")).is_some();
                    self.sound.stereo_width = width;
                    if had {
                        self.override_with_words(
                            "sound",
                            "stereo-width",
                            sound_entry,
                            entries.contains_key("sound"),
                            phrase,
                        );
                    }
                }
            }

            for (phrase, pol) in [
                ("dark mode", "dark"),
                ("dark polarity", "dark"),
                ("light mode", "light"),
                ("light polarity", "light"),
            ] {
                if has_affirmative_phrase(&lower, phrase) {
                    let look_declared = entries.contains_key("look");
                    let had = look_entry.and_then(|e| e.value("polarity")).is_some();
                    self.set_polarity(pol);
                    if had {
                        self.override_with_words(
                            "look",
                            "polarity",
                            look_entry,
                            look_declared,
                            phrase,
                        );
                    }
                    for colour_fid in [
                        "ground",
                        "surface",
                        "surface-alt",
                        "ink",
                        "ink-muted",
                        "border",
                    ] {
                        if look_entry.and_then(|e| e.value(colour_fid)).is_some() {
                            self.override_with_words(
                                "look",
                                colour_fid,
                                look_entry,
                                look_declared,
                                phrase,
                            );
                        }
                    }
                }
            }

            for (phrase, mode) in [("reduced motion", "opacity-only"), ("no motion", "none")] {
                if has_affirmative_phrase(&lower, phrase) {
                    let had = ui_entry.and_then(|e| e.value("reduced-motion")).is_some();
                    self.ui.reduced_motion = mode.to_owned();
                    if had {
                        self.override_with_words(
                            "ui",
                            "reduced-motion",
                            ui_entry,
                            entries.contains_key("ui"),
                            phrase,
                        );
                    }
                }
            }
        }
    }
}

fn has_affirmative_phrase(lower: &str, phrase: &str) -> bool {
    let mut start = 0;
    while let Some(rel) = lower[start..].find(phrase) {
        let idx = start + rel;
        let clause_start = lower[..idx]
            .rfind(['.', ',', ';', '!', '?'])
            .map_or(0, |p| p + 1);
        let prefix = lower[clause_start..idx].trim_end();
        let words: Vec<&str> = prefix
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '\'')
            .filter(|w| !w.is_empty())
            .collect();
        let negated = words.iter().rev().take(4).any(|w| {
            matches!(
                *w,
                "not" | "no" | "don't" | "dont" | "never" | "without" | "avoid"
            )
        });
        if !negated {
            return true;
        }
        start = idx + phrase.len();
    }
    false
}

fn find_ref<'a>(entry: &'a EntryView, category: &str) -> Option<&'a EntryView> {
    let prefix = format!("{category}/");
    entry
        .references
        .values()
        .find(|r| r.category == category)
        .or_else(|| {
            entry
                .references
                .iter()
                .find(|(k, _)| k.starts_with(&prefix))
                .map(|(_, v)| v)
        })
}

fn mark_in(used: &mut BTreeMap<String, Vec<String>>, cat: &str, field: &str) {
    let list = used.entry(cat.to_owned()).or_default();
    if !list.iter().any(|f| f == field) {
        list.push(field.to_owned());
    }
}

fn mark_if(used: &mut BTreeMap<String, Vec<String>>, record: bool, cat: &str, field: &str) {
    if record {
        mark_in(used, cat, field);
    }
}

fn str_list(v: &Value) -> Option<Vec<String>> {
    v.as_array().and_then(|arr| {
        arr.iter()
            .map(|x| x.as_str().map(str::to_owned))
            .collect::<Option<Vec<_>>>()
    })
}

fn range_pair(v: &Value, min: f64) -> Option<[f64; 2]> {
    let arr = v.as_array()?;
    if arr.len() != 2 {
        return None;
    }
    let lo = arr[0].as_f64().filter(|x| x.is_finite() && *x >= min)?;
    let hi = arr[1].as_f64().filter(|x| x.is_finite() && *x >= lo)?;
    Some([lo, hi])
}

fn extract_lufs(lower: &str) -> Option<f64> {
    let tokens: Vec<&str> = lower.split_whitespace().collect();
    for (i, tok) in tokens.iter().enumerate() {
        let word = tok.trim_matches(|c: char| !c.is_ascii_alphanumeric());
        if word == "lufs" && i > 0 {
            let num =
                tokens[i - 1].trim_matches(|c: char| !c.is_ascii_digit() && c != '-' && c != '.');
            if let Ok(v) = num.parse::<f64>()
                && (-70.0..=-5.0).contains(&v)
            {
                return Some(v);
            }
        }
        if word == "loudness" && i + 1 < tokens.len() {
            let num =
                tokens[i + 1].trim_matches(|c: char| !c.is_ascii_digit() && c != '-' && c != '.');
            if let Ok(v) = num.parse::<f64>()
                && (-70.0..=-5.0).contains(&v)
            {
                return Some(v);
            }
        }
    }
    None
}
