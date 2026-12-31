//! The brief of `demo.film`: what to show, the steps, the sentences, and contracted parts.

use std::collections::{BTreeMap, BTreeSet};

use cgs::noun::{Input, MarkKind, Money, Rights, ThirdParty, is_language};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{Refusal, Result};

/// Allowed film frame rates.
pub const FRAME_RATES: [u32; 5] = [24, 25, 30, 50, 60];
/// Default loudness target in LUFS when neither brief nor `cdsz` states one.
pub const DEFAULT_LOUDNESS: f64 = -14.0;

/// Contract part kinds `demo.film` may order (`KINDS.md` row `u`).
pub const CONTRACT_PART_KINDS: [&str; 4] = [
    "text.script",
    "audio.voiceover",
    "graphic.markup",
    "sound.effect",
];

/// A terminal of a fixed size.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Terminal {
    pub columns: u16,
    pub rows: u16,
    pub prompt: String,
}

/// A page served from the brief's files, in a window of a fixed size (CSS pixels).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Web {
    /// A path among the brief's files, such as `index.html?tab=2`.
    pub address: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum Show {
    Terminal(Terminal),
    Web(Web),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Do {
    /// Terminal: the command or answer, typed and run. Web: text into the thing `on`.
    Type,
    Click,
    Press,
    Open,
    /// Until the text `text` appears.
    Wait,
}

/// What must hold after a step.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged, deny_unknown_fields)]
pub enum Expect {
    /// This text is there.
    Text(String),
    /// The command ended with this code.
    Exit { exit: i32 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Step {
    pub id: String,
    #[serde(rename = "do")]
    pub action: Do,
    /// `type`: what is typed. `wait`: what is waited for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Web `click` and `type`: the thing, by role and name: `button "Save"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on: Option<String>,
    /// `press`: `Enter`, `Tab`, `Escape`, `Up`, `Down`, `Ctrl+C`, a single character.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keys: Vec<String>,
    /// `open`: a path among the brief's files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expect: Option<Expect>,
    /// Seconds the result stands, at least; never under the reading time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hold: Option<f64>,
    /// Where the viewer looks: a text on screen, or (web) a thing. Absent: at what changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<String>,
    /// Preparation: run, not shown.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
}

fn default_at() -> Vec<f64> {
    vec![0.0]
}

/// One sound of the film; the bytes come as an input of the order with the same role.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SoundEntry {
    pub role: String,
    /// Film seconds where it plays; default `[0.0]`.
    #[serde(default = "default_at")]
    pub at: Vec<f64>,
    /// Gain in dB.
    #[serde(default)]
    pub gain: f64,
    #[serde(default)]
    pub fade_in: f64,
    #[serde(default)]
    pub fade_out: f64,
    /// Start offset in seconds within the source sound.
    #[serde(default)]
    pub from: f64,
}

/// Mark requirement checked on a returned part.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NeedMarkSpec {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<MarkKind>,
}

/// Upstream mark dependency for a contracted part.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MarkDepSpec {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
    pub mark: String,
}

/// A part contracted out through `make.parts` (`text.script`, `audio.voiceover`, `graphic.markup`,
/// `sound.effect`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PartSpec {
    pub role: String,
    pub kind: String,
    /// Path under the staged scene directory for visual parts (defaults to `assets/parts/<role>.<ext>`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset: Option<String>,
    /// Output role to pull from the part (defaults by contract kind).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    #[serde(default)]
    pub brief: Map<String, Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub entries: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<Input>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub needs_marks: Vec<NeedMarkSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mark_deps: Vec<MarkDepSpec>,
    #[serde(default)]
    pub optional: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rough: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub share: Option<Money>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tier: Option<String>,
    /// Explicit film seconds where an audio part plays.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<Vec<f64>>,
    /// Attach an audio part to a step's `click:<id>` timestamp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_click: Option<String>,
    /// Attach an audio part to a step's `step:<id>` timestamp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_step: Option<String>,
    #[serde(default)]
    pub gain: f64,
    #[serde(default)]
    pub fade_in: f64,
    #[serde(default)]
    pub fade_out: f64,
    #[serde(default)]
    pub from: f64,
}

/// Rights in the finished film, when stated in the brief.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BriefRights {
    pub holder: String,
    pub license: String,
    pub territories: Vec<String>,
    pub audience: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub third_party: Vec<ThirdParty>,
}

fn default_fps() -> u32 {
    30
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Brief {
    pub title: String,
    /// The text alternative by language.
    pub alt: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rights: Option<BriefRights>,
    /// Film width in even pixels >= 16; derived from `page.orientation` / `1920` when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    /// Film height in even pixels >= 16; derived from `page.orientation` / `1080` when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(default = "default_fps")]
    pub fps: u32,
    pub show: Show,
    pub steps: Vec<Step>,
    /// By step id: the sentence shown while it happens, by language.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub say: BTreeMap<String, BTreeMap<String, String>>,
    /// Names of the files the program needs; their bytes are the order's inputs of role
    /// `file`, in this order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sound: Vec<SoundEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loudness: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<PartSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub third_party: Vec<ThirdParty>,
}

pub fn brief_schema() -> Value {
    schemars::schema_for!(Brief).to_value()
}

pub fn schema_files() -> Vec<(&'static str, String)> {
    let brief_text = serde_json::to_string_pretty(&brief_schema()).unwrap_or_default() + "\n";
    let session_text =
        serde_json::to_string_pretty(&schemars::schema_for!(crate::session::Session).to_value())
            .unwrap_or_default()
            + "\n";
    vec![
        ("demo.film.brief.json", brief_text),
        ("session.schema.json", session_text),
    ]
}

/// Checks that a relative path within the staged demo folder has only normal components and no
/// hidden dot-segments.
pub fn check_rel_path(path: &str) -> Result<()> {
    use std::path::{Component, Path};
    if path.is_empty() || path.contains('\0') {
        return Err(Refusal::invalid(format!(
            "file path {path:?}: must be a non-empty relative path"
        )));
    }
    let p = Path::new(path);
    if p.is_absolute() {
        return Err(Refusal::invalid(format!(
            "file path {path:?}: must be relative, not absolute"
        )));
    }
    for comp in p.components() {
        match comp {
            Component::Normal(s) => {
                let s = s.to_string_lossy();
                if s.starts_with('.') {
                    return Err(Refusal::invalid(format!(
                        "file path {path:?}: hidden dot-files are not allowed"
                    )));
                }
            }
            _ => {
                return Err(Refusal::invalid(format!(
                    "file path {path:?}: '..' or '.' segments are not allowed"
                )));
            }
        }
    }
    Ok(())
}

/// Returns whether a contract kind is visual (`graphic.markup`).
pub fn is_visual_part_kind(kind: &str) -> bool {
    kind.starts_with("graphic.")
}

/// Default output role for a contracted part kind (`KINDS.md`).
pub fn default_output_role(kind: &str, outputs: &[cgs::noun::Output]) -> Option<String> {
    let preferred = match kind {
        "text.script" => "script",
        "audio.voiceover" => "audio",
        "sound.effect" => "wav",
        k if k.starts_with("graphic.") => "png",
        _ => "",
    };
    if !preferred.is_empty() && outputs.iter().any(|o| o.role == preferred) {
        return Some(preferred.to_owned());
    }
    if kind.starts_with("graphic.") && outputs.iter().any(|o| o.role == "svg") {
        return Some("svg".to_owned());
    }
    outputs.first().map(|o| o.role.clone())
}

pub fn ext_for_media_type(media_type: &str) -> &'static str {
    match media_type {
        "image/png" => "png",
        "image/svg+xml" => "svg",
        "image/jpeg" => "jpg",
        "audio/wav" | "audio/x-wav" => "wav",
        "application/json" => "json",
        _ => "bin",
    }
}

/// A thing as a person names it: `role "name"`.
pub fn thing(text: &str) -> Option<(&str, &str)> {
    let (role, rest) = text.split_once(' ')?;
    let name = rest.trim().strip_prefix('"')?.strip_suffix('"')?;
    let plain = !role.is_empty() && role.bytes().all(|c| c.is_ascii_lowercase());
    (plain && !name.is_empty() && !name.contains(['"', '\\'])).then_some((role, name))
}

impl Brief {
    pub fn from_map(map: &Map<String, Value>) -> Result<Brief> {
        let brief: Brief = serde_json::from_value(Value::Object(map.clone()))
            .map_err(|e| Refusal::invalid(format!("brief: {e}")))?;
        brief.check()?;
        Ok(brief)
    }

    /// Resolves `(width, height)` honoring explicit brief dimensions or `page.orientation`.
    pub fn resolved_dimensions(&self, orientation: Option<&str>) -> (u32, u32) {
        let (def_w, def_h) = match orientation {
            Some("portrait") => (1080, 1920),
            Some("square") => (1080, 1080),
            _ => (1920, 1080),
        };
        (self.width.unwrap_or(def_w), self.height.unwrap_or(def_h))
    }

    /// Rights as carried into the creation: stated `rights` when given, else an unstated
    /// placeholder, with `third_party` merged once each.
    pub fn effective_rights(&self) -> Rights {
        let mut third_party = self
            .rights
            .as_ref()
            .map_or_else(Vec::new, |r| r.third_party.clone());
        for part in &self.third_party {
            if !third_party.contains(part) {
                third_party.push(part.clone());
            }
        }
        match &self.rights {
            Some(r) => Rights {
                holder: r.holder.clone(),
                license: r.license.clone(),
                territories: r.territories.clone(),
                audience: r.audience.clone(),
                third_party,
            },
            None => Rights {
                holder: "unstated".to_owned(),
                license: "LicenseRef-Unstated".to_owned(),
                territories: vec!["001".to_owned()],
                audience: "general".to_owned(),
                third_party,
            },
        }
    }

    /// Picks the language for `say`, refusing when an ordered language is missing rather than
    /// falling back to another language in silence.
    pub fn pick_language<'a>(&'a self, language: Option<&'a str>) -> Result<Option<&'a str>> {
        if let Some(l) = language {
            if !is_language(l) {
                return Err(Refusal::invalid(format!(
                    "language {l:?}: write a BCP 47 tag like \"en\""
                )));
            }
            for (step, by_language) in &self.say {
                if !by_language.contains_key(l) {
                    return Err(Refusal::invalid(format!(
                        "say.{step}: no sentence for language {l:?}"
                    )));
                }
            }
            return Ok(Some(l));
        }
        let mut steps = self.say.values();
        let Some(first) = steps.next() else {
            return Ok(None);
        };
        let common: Vec<&str> = first
            .keys()
            .map(String::as_str)
            .filter(|l| steps.clone().all(|by| by.contains_key(*l)))
            .collect();
        match common.as_slice() {
            [] => Err(Refusal::invalid(
                "say: steps share no common language; state the order's language",
            )),
            [only] => Ok(Some(*only)),
            many => {
                if self.alt.len() == 1
                    && let Some(alt_lang) = self.alt.keys().next().map(String::as_str)
                    && let Some(&found) = many.iter().find(|&&l| l == alt_lang)
                {
                    return Ok(Some(found));
                }
                if let Some(&en) = many.iter().find(|&&l| l == "en") {
                    return Ok(Some(en));
                }
                Err(Refusal::invalid(
                    "say has several languages; state the order's language",
                ))
            }
        }
    }

    /// The sentence of `step` in the chosen language.
    pub fn sentence_in(&self, step: &str, language: Option<&str>) -> Option<&str> {
        self.say.get(step)?.get(language?).map(String::as_str)
    }

    /// Collects every validation fault at once with actionable repair hints.
    pub fn check(&self) -> Result<()> {
        let mut faults = Vec::new();
        if self.title.trim().is_empty() {
            faults.push("title: must not be blank (provide a short demo title)".to_owned());
        }
        if self.alt.is_empty() || self.alt.values().any(|t| t.trim().is_empty()) {
            faults.push(
                "alt: provide at least one non-blank text alternative (e.g. {\"en\": \"...\"})"
                    .to_owned(),
            );
        }
        for tag in self.alt.keys().filter(|tag| !is_language(tag)) {
            faults.push(format!(
                "alt.{tag}: not a valid BCP 47 tag (use e.g. \"en\" or \"de\")"
            ));
        }
        if let Some(r) = &self.rights {
            if r.holder.trim().is_empty() {
                faults.push("rights.holder: must not be blank".to_owned());
            }
            if r.license.trim().is_empty() {
                faults.push("rights.license: must not be blank (state an SPDX licence)".to_owned());
            }
            if r.territories.is_empty() || r.territories.iter().any(|t| t.trim().is_empty()) {
                faults.push(
                    "rights.territories: list at least one territory (e.g. [\"001\"])".to_owned(),
                );
            }
            if r.audience.trim().is_empty() {
                faults.push("rights.audience: must not be blank".to_owned());
            }
        }
        for (axis, dim) in [("width", self.width), ("height", self.height)] {
            if let Some(px) = dim
                && (px < 16 || !px.is_multiple_of(2))
            {
                faults.push(format!(
                    "{axis}: got {px}; must be an even pixel count >= 16 (e.g. 1280 or 1920)"
                ));
            }
        }
        if !FRAME_RATES.contains(&self.fps) {
            faults.push(format!("fps: got {}; use one of {FRAME_RATES:?}", self.fps));
        }
        if let Some(lufs) = self.loudness
            && (!lufs.is_finite() || !(-70.0..=-5.0).contains(&lufs))
        {
            faults.push("loudness: must be between -70 and -5 LUFS (e.g. -14)".to_owned());
        }

        let web = matches!(self.show, Show::Web(_));
        match &self.show {
            Show::Terminal(t) => {
                if t.columns == 0 || t.rows == 0 {
                    faults.push(
                        "show.terminal: columns and rows must be > 0 (e.g. columns: 64, rows: 16)"
                            .to_owned(),
                    );
                }
                if t.prompt.chars().any(char::is_control) {
                    faults.push(
                        "show.terminal.prompt: use plain characters without control codes"
                            .to_owned(),
                    );
                }
            }
            Show::Web(w) => {
                if w.width == 0 || w.height == 0 {
                    faults.push("show.web: width and height must be > 0".to_owned());
                }
                if let Err(r) = self.check_address(&w.address) {
                    faults.push(format!("show.web.address: {}", r.reason));
                }
            }
        }

        let mut seen_files = BTreeSet::new();
        for name in &self.files {
            if let Err(r) = check_rel_path(name) {
                faults.push(r.reason);
            }
            if !seen_files.insert(name.as_str()) {
                faults.push(format!("files: duplicate path {name:?}"));
            }
        }

        if !self.steps.iter().any(|s| !s.hidden) {
            faults.push("steps: include at least one non-hidden step".to_owned());
        }
        let mut ids = BTreeSet::new();
        for step in &self.steps {
            let id = &step.id;
            let named = !id.is_empty()
                && id
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c));
            if !named || !ids.insert(id.as_str()) {
                faults.push(format!(
                    "step id {id:?}: use unique letters, digits, '-' or '_'"
                ));
            }
            self.collect_step_faults(step, web, &mut faults);
        }

        for id in self.say.keys().filter(|id| !ids.contains(id.as_str())) {
            faults.push(format!("say.{id}: references unknown step id {id:?}"));
        }
        for (id, by) in &self.say {
            if by.is_empty() || by.values().any(|s| s.trim().is_empty()) {
                faults.push(format!("say.{id}: sentences must not be blank"));
            }
            for tag in by.keys().filter(|tag| !is_language(tag)) {
                faults.push(format!("say.{id}.{tag}: not a valid BCP 47 tag"));
            }
        }

        let mut sound_roles = BTreeSet::new();
        for s in &self.sound {
            if s.role.trim().is_empty() {
                faults.push("sound.role: must not be blank".to_owned());
            } else if !sound_roles.insert(s.role.as_str()) {
                faults.push(format!("sound.{}: duplicate role", s.role));
            }
            if s.at.is_empty() || s.at.iter().any(|t| !t.is_finite() || *t < 0.0) {
                faults.push(format!(
                    "sound.{}.at: provide non-negative timestamps in seconds",
                    s.role
                ));
            }
            if !s.from.is_finite() || s.from < 0.0 {
                faults.push(format!("sound.{}.from: must be >= 0", s.role));
            }
            if !s.fade_in.is_finite()
                || s.fade_in < 0.0
                || !s.fade_out.is_finite()
                || s.fade_out < 0.0
            {
                faults.push(format!("sound.{}: fadeIn and fadeOut must be >= 0", s.role));
            }
        }

        let visible_ids: BTreeSet<&str> = self
            .steps
            .iter()
            .filter(|s| !s.hidden)
            .map(|s| s.id.as_str())
            .collect();
        let clickable_ids: BTreeSet<&str> = self
            .steps
            .iter()
            .filter(|s| {
                !s.hidden
                    && if web {
                        matches!(s.action, Do::Click | Do::Type) && s.on.is_some()
                    } else {
                        matches!(s.action, Do::Type | Do::Press)
                    }
            })
            .map(|s| s.id.as_str())
            .collect();
        let mut part_roles = BTreeSet::new();
        let mut explicit_assets = BTreeSet::new();
        for part in &self.parts {
            let role_ok = !part.role.is_empty()
                && part
                    .role
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c));
            if !role_ok {
                faults.push(format!(
                    "parts.role {:?}: use non-empty letters, digits, '-' or '_'",
                    part.role
                ));
            } else if !part_roles.insert(part.role.as_str()) {
                faults.push(format!("parts.{}: duplicate part role", part.role));
            }
            if !CONTRACT_PART_KINDS.contains(&part.kind.as_str()) {
                faults.push(format!(
                    "parts.{}.kind: got {:?}; demo.film contracts only {:?}",
                    part.role, part.kind, CONTRACT_PART_KINDS
                ));
            }
            if let Some(asset) = &part.asset {
                if let Err(r) = check_rel_path(asset) {
                    faults.push(format!("parts.{}.asset: {}", part.role, r.reason));
                } else if !asset.starts_with("assets/parts/")
                    || asset.len() <= "assets/parts/".len()
                {
                    faults.push(format!(
                        "parts.{}.asset: {:?} must live under `assets/parts/` so scene files are never overwritten",
                        part.role, asset
                    ));
                } else if !explicit_assets.insert(asset.as_str()) {
                    faults.push(format!(
                        "parts.{}.asset: duplicate path {:?}",
                        part.role, asset
                    ));
                }
            }
            if let Some(step_id) = &part.on_click
                && !clickable_ids.contains(step_id.as_str())
            {
                faults.push(format!(
                    "parts.{}.onClick: {step_id:?} must name a visible clickable step",
                    part.role
                ));
            }
            if let Some(step_id) = &part.on_step
                && !visible_ids.contains(step_id.as_str())
            {
                faults.push(format!(
                    "parts.{}.onStep: {step_id:?} must name a visible step",
                    part.role
                ));
            }
            if let Some(at) = &part.at
                && (at.is_empty() || at.iter().any(|t| !t.is_finite() || *t < 0.0))
            {
                faults.push(format!(
                    "parts.{}.at: provide non-negative timestamps in seconds",
                    part.role
                ));
            }
            if !part.from.is_finite() || part.from < 0.0 {
                faults.push(format!("parts.{}.from: must be >= 0", part.role));
            }
            if !part.fade_in.is_finite()
                || part.fade_in < 0.0
                || !part.fade_out.is_finite()
                || part.fade_out < 0.0
            {
                faults.push(format!(
                    "parts.{}: fadeIn and fadeOut must be >= 0",
                    part.role
                ));
            }
            if !part.gain.is_finite() {
                faults.push(format!("parts.{}.gain: must be finite", part.role));
            }
        }
        // Check explicit `assets/parts/<role>.<ext>` collisions with implicit visual parts.
        for part in &self.parts {
            if let Some(asset) = &part.asset
                && let Some(stem) = asset
                    .strip_prefix("assets/parts/")
                    .and_then(|rest| rest.split('.').next())
            {
                let collides = self.parts.iter().any(|other| {
                    other.role != part.role
                        && other.asset.is_none()
                        && is_visual_part_kind(&other.kind)
                        && other.role == stem
                });
                if collides {
                    faults.push(format!(
                        "parts.{}.asset: {:?} collides with default asset path for visual part {:?}",
                        part.role, asset, stem
                    ));
                }
            }
        }
        // Validate markDeps cross-phase constraints and cycles across all parts before ordering any part.
        let by_role: BTreeMap<&str, &PartSpec> =
            self.parts.iter().map(|p| (p.role.as_str(), p)).collect();
        for part in &self.parts {
            if part.kind == "text.script" {
                for md in &part.mark_deps {
                    if let Some(dep) = md.part.as_deref()
                        && let Some(target) = by_role.get(dep)
                        && target.kind != "text.script"
                    {
                        faults.push(format!(
                            "parts.{}.markDeps: text.script cannot depend on phase-2 part {:?}",
                            part.role, dep
                        ));
                    }
                }
            }
        }
        let mut done_roles = BTreeSet::new();
        let mut pending: Vec<&PartSpec> = self.parts.iter().collect();
        while !pending.is_empty() {
            let mut next = Vec::new();
            let before_len = pending.len();
            for p in pending {
                let met = p.mark_deps.iter().all(|md| {
                    md.part
                        .as_deref()
                        .is_none_or(|d| !by_role.contains_key(d) || done_roles.contains(d))
                });
                if met {
                    done_roles.insert(p.role.as_str());
                } else {
                    next.push(p);
                }
            }
            if next.len() == before_len {
                faults.push("parts.markDeps: cycle between contracted parts".to_owned());
                break;
            }
            pending = next;
        }

        if faults.is_empty() {
            Ok(())
        } else {
            Err(Refusal::invalid(faults.join("; ")))
        }
    }

    fn collect_step_faults(&self, step: &Step, web: bool, faults: &mut Vec<String>) {
        let id = &step.id;
        let text = step.text.as_deref();
        match step.action {
            Do::Type => {
                push_fault(
                    faults,
                    id,
                    text.is_some_and(|t| !t.is_empty() && !t.chars().any(char::is_control)),
                    "type needs `text` without control characters",
                );
                push_fault(
                    faults,
                    id,
                    web == step.on.is_some(),
                    "type takes `on` in a web page only",
                );
            }
            Do::Wait => push_fault(
                faults,
                id,
                text.is_some_and(|t| !t.is_empty()),
                "wait needs `text`",
            ),
            Do::Click => push_fault(
                faults,
                id,
                web && step.on.is_some(),
                "click needs a web page and `on`",
            ),
            Do::Press => push_fault(
                faults,
                id,
                !step.keys.is_empty() && step.keys.iter().all(|k| key_bytes(k).is_some()),
                "press needs known `keys` (e.g. Enter, Tab, Escape, Ctrl+C)",
            ),
            Do::Open => {
                push_fault(faults, id, web, "open needs a web page");
                if let Err(r) = self.check_address(step.address.as_deref().unwrap_or_default()) {
                    faults.push(format!("step {id}: {}", r.reason));
                }
            }
        }
        push_fault(
            faults,
            id,
            step.on.as_deref().is_none_or(|t| thing(t).is_some()),
            "`on` must be `role \"name\"` (e.g. `button \"Save\"`)",
        );
        push_fault(
            faults,
            id,
            !(web && matches!(step.expect, Some(Expect::Exit { .. }))),
            "a web page has no exit code",
        );
        push_fault(
            faults,
            id,
            step.hold.is_none_or(|h| h.is_finite() && h >= 0.0),
            "hold must be non-negative seconds",
        );
    }

    pub fn check_address(&self, address: &str) -> Result<()> {
        let path = address.split(['?', '#']).next().unwrap_or_default();
        check_rel_path(path)?;
        if !self.files.is_empty() && !self.files.iter().any(|f| f == path) {
            return Err(Refusal::invalid(format!(
                "address {address:?}: must be one of `files`"
            )));
        }
        Ok(())
    }
}

fn push_fault(faults: &mut Vec<String>, id: &str, ok: bool, what: &str) {
    if !ok {
        faults.push(format!("step {id}: {what}"));
    }
}

/// The bytes a key sends to a terminal.
pub fn key_bytes(key: &str) -> Option<Vec<u8>> {
    let fixed: &[u8] = match key {
        "Enter" => b"\r",
        "Tab" => b"\t",
        "Escape" => b"\x1b",
        "Backspace" => b"\x7f",
        "Space" => b" ",
        "Up" => b"\x1b[A",
        "Down" => b"\x1b[B",
        "Right" => b"\x1b[C",
        "Left" => b"\x1b[D",
        _ => {
            if let Some(letter) = key.strip_prefix("Ctrl+") {
                let [c @ b'A'..=b'Z'] = letter.as_bytes() else {
                    return None;
                };
                return Some(vec![c - b'A' + 1]);
            }
            let mut chars = key.chars();
            let one = chars.next().filter(|c| !c.is_control())?;
            return chars.next().is_none().then(|| one.to_string().into_bytes());
        }
    };
    Some(fixed.to_vec())
}
