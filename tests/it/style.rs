//! Full `cds` description tests across all 9 categories (`brand`, `ui`, `journey`, `outline`,
//! `motion`, `sound`, `page`, `tone`, `look`):
//! - verifies every followed field in `uses.toml` changes parameters, timing, dimensions, or language
//! - verifies unfollowed fields are never dropped silently (`notFollowed`)
//! - verifies the person's verbatim `words` win over derived `cds` entry fields

use std::collections::BTreeMap;

use cgs::descriptions::{EntryView, Uses};
use cgs::noun::{Order, OrderId, PersonNote, PersonNoteKind};
use cgs::store::{OrderState, Store};
use cgsu::brief::Brief;
use cgsu::generator::USES_TOML;
use cgsu::style::ResolvedDemoStyle;
use cgsu::timing;
use serde_json::{Map, Value, json};

use crate::common::{StaticDoor, World, brief, entry_from_toml, entry_view_from_toml};

fn make_full_entries(overrides: &[(&str, &str, Value)]) -> BTreeMap<String, EntryView> {
    let mut map = BTreeMap::new();
    let specs: [(&str, &str, &str); 9] = [
        (
            "brand",
            "cdsb",
            r##"
contract = 1
about = "House brand"
[fields]
character = ["clear", "calm"]
signature = "Amber accent"
never = ["neon"]
accent = "#e8a317"
ground = "#d9d5cc"
ink = "#1c1b19"
palette = ["#111111", "#222222"]
polarity = "light"
display-face = ["DejaVu Sans"]
body-face = ["DejaVu Sans"]
mono-face = ["DejaVu Sans Mono"]
display-name = "House"
short-name = "HS"
"##,
        ),
        (
            "look",
            "cdsl",
            r##"
contract = 1
about = "Slate look"
[fields]
brand = "house"
character = ["crisp"]
signature = "Soft radius"
never = ["glare"]
polarity = "light"
ground = "#f5f5f4"
surface = "#e7e5e4"
surface-alt = "#1c1917"
ink = "#1c1917"
ink-muted = "#57534e"
accent = "#2563eb"
border = "#d6d3d1"
palette = ["#2563eb", "#059669"]
info = "#0284c7"
success = "#15803d"
warning = "#b45309"
danger = "#b91c1c"
contrast-min = 4.5
display-face = ["DejaVu Sans"]
body-face = ["DejaVu Sans"]
mono-face = ["DejaVu Sans Mono"]
type-base = 16.0
type-ratio = 1.25
type-steps = [14.0, 18.0, 24.0]
weight-display = 700.0
weight-body = 400.0
line-height = 1.3
line-height-display = 1.15
tracking-display = 0.01
radius = 8.0
border-width = 1.5
border-style = "solid"
pattern = "none"
elevation = "soft-shadow"
shadow = "0 8px 20px rgba(0,0,0,0.2)"
space-base = 8.0
space-steps = [1.0, 2.0, 3.0]
"##,
        ),
        (
            "ui",
            "cdsu",
            r#"
contract = 1
about = "UI style"
[fields]
character = ["direct"]
signature = "Outline ring"
never = ["jitter"]
density = "comfortable"
input-mode = "pointer-and-keyboard"
shortcut-hints = ["inline"]
focus-indicator = "outline-ring"
appearance = "fixed"
target-size = 24.0
reduced-motion = "essential-only"
"#,
        ),
        (
            "journey",
            "cdsj",
            r#"
contract = 1
about = "Demo journey"
[fields]
character = ["guided"]
signature = "Step count"
never = ["dead-end"]
actor = "Developer"
trigger = "Install CLI"
goal = "First run passes"
scope = "flow"
progress-cue = "count"
time-budget = 2.0
"#,
        ),
        (
            "outline",
            "cdso",
            r#"
contract = 1
about = "Short outline"
[fields]
character = ["focused"]
signature = "Two beat"
never = ["ramble"]
aim = "instruct"
progression = "chronological"
flow = "linear"
unit = "seconds"
size = [2.0, 20.0]
"#,
        ),
        (
            "motion",
            "cdsm",
            r#"
contract = 1
about = "Measured motion"
[fields]
character = ["steady"]
signature = "Arc pointer"
never = ["strobing"]
move-duration = [250.0, 900.0]
motion-pace = "measured"
time-scale = "real-time"
easing = "ease-in-out"
stillness = "brief"
cadence = "ones"
weight = "balanced"
reveal = ["fade"]
path = ["arc"]
overshoot = "none"
anticipation = "none"
squash-stretch = "none"
stagger = 40.0
loop = "once"
secondary-motion = ["none"]
shot-duration = [1.5, 5.0]
cut-rhythm = "continuous"
transition = "cut"
audio-sync = "hard-sync"
camera-move = ["pan", "zoom"]
camera-pace = "measured"
steadiness = "rigid"
"#,
        ),
        (
            "sound",
            "cdsz",
            r#"
contract = 1
about = "Balanced sound"
[fields]
loudness = -14.0
stereo-width = "wide"
attack = "immediate"
release = "ring-out"
dynamics = "controlled"
tempo = 100.0
"#,
        ),
        (
            "page",
            "cdsp",
            r#"
contract = 1
about = "Screen page"
[fields]
orientation = "landscape"
text-alignment = "centre"
"#,
        ),
        (
            "tone",
            "cdst",
            r#"
contract = 1
about = "Plain tone"
[fields]
character = ["terse"]
signature = "Short imperative"
never = ["hype"]
language-tag = "en"
sentence-length = 12.0
contractions = "allowed"
exclamation-marks = "never"
emoji = "never"
heading-case = "sentence"
"#,
        ),
    ];
    for (cat, piece, toml_text) in specs {
        let mut ev = entry_view_from_toml(piece, cat, "full", toml_text);
        for (o_cat, o_field, o_val) in overrides {
            if *o_cat == cat {
                if let Some(f) = ev.fields.iter_mut().find(|f| f.id == *o_field) {
                    f.value = Some(o_val.clone());
                } else {
                    ev.fields.push(cgs::door::ResolvedField {
                        id: (*o_field).to_owned(),
                        value: Some(o_val.clone()),
                        unit: None,
                        category: None,
                        level: "override".to_owned(),
                        about: "override".to_owned(),
                        value_about: None,
                        example: None,
                    });
                }
            }
        }
        map.insert(cat.to_owned(), ev);
    }
    map
}

#[test]
fn every_followed_field_in_uses_toml_changes_parameters_or_plan() {
    let uses = Uses::from_toml(USES_TOML).unwrap();
    let base_entries = make_full_entries(&[]);
    let base_style = ResolvedDemoStyle::resolve(&base_entries, &[], false).unwrap();
    let base_design = base_style.design_json();
    let base_brief = Brief::from_map(&brief(json!({
        "width": null,
        "height": null,
        "show": { "web": { "address": "notes.html", "width": 960, "height": 540 } },
        "files": ["notes.html"],
        "steps": [
            { "id": "hello", "do": "click", "on": "button \"Save\"", "expect": "Saved" },
            { "id": "send", "do": "press", "keys": ["Enter"] }
        ],
        "say": {
            "hello": { "en": "Hello world.", "de": "Hallo Welt." },
            "send": { "en": "Send now.", "de": "Jetzt senden." }
        }
    })))
    .unwrap();
    let base_sess = timing::rough_session(&base_brief);
    let base_plan =
        timing::plan_with_style(&base_brief, &base_sess, None, &BTreeMap::new(), &base_style)
            .unwrap();

    // Verify all 9 categories from uses.toml are resolved.
    for cat in uses.category.keys() {
        assert!(
            base_style.used_fields.contains_key(cat),
            "expected category {cat} in used_fields"
        );
    }

    // One changed value per non-ref followed field across all 9 categories.
    let mutations: Vec<(&str, &str, Value)> = vec![
        // brand
        ("brand", "accent", json!("#dc2626")),
        ("brand", "ground", json!("#ffffff")),
        ("brand", "ink", json!("#000000")),
        ("brand", "palette", json!(["#000000"])),
        ("brand", "polarity", json!("dark")),
        ("brand", "display-face", json!(["Inter"])),
        ("brand", "body-face", json!(["Inter"])),
        ("brand", "mono-face", json!(["JetBrains Mono"])),
        ("brand", "display-name", json!("Acme")),
        ("brand", "short-name", json!("AC")),
        // look
        ("look", "polarity", json!("dark")),
        ("look", "ground", json!("#09090b")),
        ("look", "surface", json!("#18181b")),
        ("look", "surface-alt", json!("#27272a")),
        ("look", "ink", json!("#fafafa")),
        ("look", "ink-muted", json!("#a1a1aa")),
        ("look", "accent", json!("#10b981")),
        ("look", "border", json!("#3f3f46")),
        ("look", "palette", json!(["#10b981"])),
        ("look", "display-face", json!(["Roboto"])),
        ("look", "body-face", json!(["Roboto"])),
        ("look", "mono-face", json!(["Fira Code"])),
        ("look", "type-base", json!(18.0)),
        ("look", "type-ratio", json!(1.5)),
        ("look", "weight-display", json!(800.0)),
        ("look", "weight-body", json!(500.0)),
        ("look", "line-height", json!(1.5)),
        ("look", "line-height-display", json!(1.4)),
        ("look", "tracking-display", json!(0.04)),
        ("look", "radius", json!(0.0)),
        ("look", "border-width", json!(3.0)),
        ("look", "border-style", json!("dashed")),
        ("look", "elevation", json!("hard-shadow")),
        ("look", "shadow", json!("4px 4px 0 #000")),
        ("look", "space-base", json!(12.0)),
        // ui
        ("ui", "density", json!("spacious")),
        ("ui", "input-mode", json!("keyboard-only")),
        ("ui", "shortcut-hints", json!([])),
        ("ui", "focus-indicator", json!("border-highlight")),
        ("ui", "target-size", json!(44.0)),
        ("ui", "reduced-motion", json!("none")),
        // journey
        ("journey", "progress-cue", json!("bar")),
        // outline
        ("outline", "unit", json!("words")), // tests not_followed!
        ("outline", "size", json!([3.0, 12.0])),
        // motion
        ("motion", "move-duration", json!([100.0, 300.0])),
        ("motion", "motion-pace", json!("brisk")),
        ("motion", "time-scale", json!("slow-motion")),
        ("motion", "easing", json!("linear")),
        ("motion", "stillness", json!("dominant")),
        ("motion", "cadence", json!("fours")),
        ("motion", "path", json!(["linear"])),
        ("motion", "cut-rhythm", json!("rhythmic")),
        ("motion", "audio-sync", json!("beat-locked")),
        ("motion", "camera-move", json!(["static"])),
        ("motion", "camera-pace", json!("whip")),
        // sound
        ("sound", "loudness", json!(-18.0)),
        ("sound", "stereo-width", json!("mono")),
        ("sound", "attack", json!("swell")),
        ("sound", "release", json!("fade-out")),
        ("sound", "tempo", json!(120.0)),
        // page
        ("page", "orientation", json!("portrait")),
        ("page", "text-alignment", json!("left")),
        // tone
        ("tone", "never", json!(["slang"])),
        ("tone", "language-tag", json!("de")),
        ("tone", "exclamation-marks", json!("free")),
        ("tone", "emoji", json!("rare")),
    ];

    let sample_wav_dir = crate::common::dir("style-wav");
    let sample_wav = sample_wav_dir.join("tick.wav");
    crate::common::ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=440:sample_rate=48000:duration=0.4",
        "-c:a",
        "pcm_s16le",
        sample_wav.to_str().unwrap(),
    ]);
    let sound_entries = vec![(
        cgsu::brief::SoundEntry {
            role: "fx".to_owned(),
            at: vec![0.37],
            gain: 0.0,
            fade_in: 0.0,
            fade_out: 0.0,
            from: 0.0,
        },
        sample_wav,
    )];
    let sandbox = crate::common::bwrap_sandbox();
    let base_cues = cgsu::sound::prepare_cues_in(
        &sound_entries,
        base_plan.seconds,
        base_style.sound.loudness_lufs.unwrap_or(-14.0),
        &base_style,
        sandbox,
    )
    .unwrap();
    let mut base_style_sync = base_style.clone();
    base_style_sync.motion.audio_sync = "beat-locked".to_owned();
    let base_cues_sync = cgsu::sound::prepare_cues_in(
        &sound_entries,
        base_plan.seconds,
        base_style_sync.sound.loudness_lufs.unwrap_or(-14.0),
        &base_style_sync,
        sandbox,
    )
    .unwrap();

    let node = cgsu::cage::find("node").unwrap();
    let eval_dom = |name: &str, style: &ResolvedDemoStyle, plan: &timing::Plan| -> Value {
        let d = crate::common::dir(name);
        cgsu::scene::materialize(
            &d,
            &base_brief,
            plan,
            &base_sess,
            &style.design_json(),
            &BTreeMap::new(),
            &cgs::faces::Fonts::default(),
        )
        .unwrap();
        let out = std::process::Command::new(&node)
            .arg("-e")
            .arg(
                r#"
const fs = require('fs'), vm = require('vm'), path = require('path');
const mk = (id) => ({
  id, textContent: '', innerHTML: '',
  style: { _p: {}, setProperty(k,v){this._p[k]=v;} },
  dataset: {}, children: [], firstElementChild: null,
  appendChild(c){this.children.push(c); return c;}
});
const els = new Map();
for (const id of ['film','area','world','window','bar','name','progress','term','page','ring','pointer','band','progress-bar','say','keys','cut']) {
  els.set(id, mk(id));
}
els.get('progress-bar').firstElementChild = mk('pb-fill');
els.get('cut').children = [mk('c1')];
const g = { document: { documentElement: mk('html'), body: mk('body'), getElementById: (id) => els.get(id), createElement: (t) => mk(t) } };
g.window = g;
const d = process.argv[1];
for (const f of ['words.js', 'design.js', 'scene.js']) vm.runInNewContext(fs.readFileSync(path.join(d, f), 'utf8'), g);
const snap = {};
for (const [k, el] of els) {
  snap[k] = {
    css: el.style._p,
    style: { ...el.style, _p: undefined },
    text: el.textContent,
    pb: el.firstElementChild ? el.firstElementChild.style : null,
    cutC: el.children.length ? el.children[0].style : null,
  };
}
const pts = [0.25];
if (g.WORDS.plan.pointer.length) pts.push(g.WORDS.plan.pointer[0].from + (g.WORDS.plan.pointer[0].to - g.WORDS.plan.pointer[0].from) * 0.25);
if (g.WORDS.plan.clicks.length) pts.push(g.WORDS.plan.clicks[0].at + 0.05);
if (g.WORDS.plan.keys.length) pts.push((g.WORDS.plan.keys[0].from + g.WORDS.plan.keys[0].to) / 2);
snap.seeked = pts.map((t) => {
  g.window.film.seek(t);
  return {
    pointerVis: els.get('pointer').style.visibility,
    pointerTr: els.get('pointer').style.transform,
    keysVis: els.get('keys').style.visibility,
    ringVis: els.get('ring').style.visibility,
    world: els.get('world').style.transform,
    pbW: els.get('progress-bar').firstElementChild.style.width,
  };
});
console.log(JSON.stringify(snap));
"#,
            )
            .arg(&d)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let base_dom = eval_dom("dom-base", &base_style, &base_plan);
    let _ = base_design;

    // Also keep a brand-only baseline (without `look` or `short-name` shadowing `brand` fallbacks).
    let mut brand_base_entries = BTreeMap::new();
    brand_base_entries.insert(
        "brand".to_owned(),
        entry_view_from_toml(
            "cdsb",
            "brand",
            "base",
            "contract = 1\nabout = \"b\"\n[fields]\naccent = \"#e8a317\"\nground = \"#d9d5cc\"\nink = \"#1c1b19\"\npalette = [\"#111111\"]\npolarity = \"light\"\ndisplay-face = [\"DejaVu Sans\"]\nbody-face = [\"DejaVu Sans\"]\nmono-face = [\"DejaVu Sans Mono\"]\ndisplay-name = \"House\"\n",
        ),
    );
    let brand_base_style = ResolvedDemoStyle::resolve(&brand_base_entries, &[], false).unwrap();
    let brand_base_plan = timing::plan_with_style(
        &base_brief,
        &base_sess,
        None,
        &BTreeMap::new(),
        &brand_base_style,
    )
    .unwrap();
    let brand_base_dom = eval_dom("dom-brand-base", &brand_base_style, &brand_base_plan);

    // Confirm we cover every non-ref field in uses.toml AND prove real downstream effect (DOM, plan, soundCues, or check).
    let mut covered = std::collections::BTreeSet::new();
    for (cat, field, val) in &mutations {
        covered.insert((*cat, *field));
        if *cat == "brand" && *field != "short-name" {
            let mut b_mut = brand_base_entries.clone();
            let ev = b_mut.get_mut("brand").unwrap();
            if let Some(f) = ev.fields.iter_mut().find(|f| f.id == *field) {
                f.value = Some(val.clone());
            }
            let st = ResolvedDemoStyle::resolve(&b_mut, &[], false).unwrap();
            let pl = timing::plan_with_style(&base_brief, &base_sess, None, &BTreeMap::new(), &st)
                .unwrap();
            let dm = eval_dom(&format!("dom-brand-{field}"), &st, &pl);
            assert_ne!(
                dm, brand_base_dom,
                "mutating fallback brand.{field} to {val} had no DOM effect"
            );
            continue;
        }
        let mutated_entries = make_full_entries(&[(cat, field, val.clone())]);
        let style = ResolvedDemoStyle::resolve(&mutated_entries, &[], false).unwrap();
        if (*cat, *field) == ("outline", "unit") {
            assert!(
                !style.not_followed.is_empty(),
                "outline.unit = words should report not_followed"
            );
            continue;
        }
        let plan = timing::plan_with_style(&base_brief, &base_sess, None, &BTreeMap::new(), &style)
            .unwrap();
        let dom = eval_dom(&format!("dom-{cat}-{field}"), &style, &plan);
        let mut cue_baseline = &base_cues;
        let cues = if (*cat, *field) == ("sound", "tempo") {
            cue_baseline = &base_cues_sync;
            let mut s = style.clone();
            s.motion.audio_sync = "beat-locked".to_owned();
            cgsu::sound::prepare_cues_in(
                &sound_entries,
                plan.seconds,
                s.sound.loudness_lufs.unwrap_or(-14.0),
                &s,
                sandbox,
            )
            .unwrap()
        } else {
            cgsu::sound::prepare_cues_in(
                &sound_entries,
                plan.seconds,
                style.sound.loudness_lufs.unwrap_or(-14.0),
                &style,
                sandbox,
            )
            .unwrap()
        };
        let dom_or_plan_or_cues = dom != base_dom || plan != base_plan || cues != *cue_baseline;
        let check_effect = match (*cat, *field) {
            ("ui", "target-size") => {
                let mut probe_notes = cgsu::checks::Notes {
                    target_sizes: vec![cgsu::timing::TargetSize {
                        step: "hello".to_owned(),
                        min_px: 30.0,
                    }],
                    ..Default::default()
                };
                probe_notes.seconds = plan.seconds;
                let mut base_made = cgs::kit::Made {
                    outputs: Vec::new(),
                    alt: BTreeMap::new(),
                    captions: Vec::new(),
                    language: Some("en".to_owned()),
                    rights: base_brief.effective_rights(),
                    people: Vec::new(),
                    settings: serde_json::Map::from_iter([(
                        cgsu::checks::NOTES.to_owned(),
                        json!(probe_notes),
                    )]),
                    prompt: None,
                    seed: None,
                    by: cgs::noun::By::CODE,
                    used_fields: style.used_fields.clone(),
                    not_followed: Vec::new(),
                    adjustments: Vec::new(),
                    check_results: Vec::new(),
                    marks: Vec::new(),
                };
                let strict = cgsu::checks::evaluate_check_in(
                    "u.target_size",
                    &base_made,
                    &brief(json!({})),
                    &mutated_entries,
                    &[],
                    false,
                    sandbox,
                );
                let base_verdict = {
                    base_made.used_fields = base_style.used_fields.clone();
                    cgsu::checks::evaluate_check_in(
                        "u.target_size",
                        &base_made,
                        &brief(json!({})),
                        &base_entries,
                        &[],
                        false,
                        sandbox,
                    )
                };
                matches!(base_verdict, cgs::kit::Finding::Pass)
                    && matches!(strict, cgs::kit::Finding::Faults(_))
            }
            ("outline", "size") => {
                let probe_notes = cgsu::checks::Notes {
                    seconds: 15.0,
                    ..Default::default()
                };
                let made = cgs::kit::Made {
                    outputs: Vec::new(),
                    alt: BTreeMap::new(),
                    captions: Vec::new(),
                    language: Some("en".to_owned()),
                    rights: base_brief.effective_rights(),
                    people: Vec::new(),
                    settings: serde_json::Map::from_iter([(
                        cgsu::checks::NOTES.to_owned(),
                        json!(probe_notes),
                    )]),
                    prompt: None,
                    seed: None,
                    by: cgs::noun::By::CODE,
                    used_fields: style.used_fields.clone(),
                    not_followed: Vec::new(),
                    adjustments: Vec::new(),
                    check_results: Vec::new(),
                    marks: Vec::new(),
                };
                let f_mut = cgsu::checks::evaluate_check_in(
                    "u.outline_size",
                    &made,
                    &brief(json!({})),
                    &mutated_entries,
                    &[],
                    false,
                    sandbox,
                );
                let f_base = cgsu::checks::evaluate_check_in(
                    "u.outline_size",
                    &made,
                    &brief(json!({})),
                    &base_entries,
                    &[],
                    false,
                    sandbox,
                );
                matches!(f_base, cgs::kit::Finding::Pass)
                    && !matches!(f_mut, cgs::kit::Finding::Pass)
            }
            ("motion", "cadence") => {
                style.motion.cadence_step_frames != base_style.motion.cadence_step_frames
            }
            ("motion", "cut-rhythm") => style.motion.cut_rhythm != base_style.motion.cut_rhythm,
            ("tone", "never") => matches!(
                style.tone.never.as_ref().and_then(|s| s.as_value()),
                Some(terms) if terms != base_style.tone.never.as_ref().and_then(|s| s.as_value()).unwrap_or(&Vec::new())
            ),
            ("tone", "exclamation-marks") => !matches!(
                cgs_tone::check(
                    "cdsq.tone.exclamation-marks",
                    &style.tone,
                    "Hello!",
                    &Default::default()
                ),
                cgs_tone::CheckOutcome::Fail(_)
            ),
            ("tone", "emoji") => !matches!(
                cgs_tone::check(
                    "cdsq.tone.emoji",
                    &style.tone,
                    "Time \u{231A}",
                    &Default::default()
                ),
                cgs_tone::CheckOutcome::Fail(_)
            ),
            _ => false,
        };
        assert!(
            dom_or_plan_or_cues || check_effect,
            "mutating {cat}.{field} to {val} had no concrete downstream effect"
        );
    }

    for (cat, fields) in &uses.category {
        for field in fields.keys() {
            if matches!(
                (cat.as_str(), field.as_str()),
                ("look", "brand") | ("ui", "look") | ("ui", "motion") | ("page", "look")
            ) {
                continue;
            }
            assert!(
                covered.contains(&(cat.as_str(), field.as_str())),
                "uses.toml field {cat}.{field} was not tested for sensitivity"
            );
        }
    }

    // Verify `ui.look` and `ui.motion` reference resolution + inherited ref override + negation + brand precedence.
    let mut ref_only = BTreeMap::new();
    let mut ui_ev = entry_view_from_toml(
        "cdsu",
        "ui",
        "with-refs",
        "contract = 1\nabout = \"ui\"\n[fields]\nlook = \"dark\"\nmotion = \"twos\"\n",
    );
    ui_ev.references.insert(
        "look/dark".to_owned(),
        entry_view_from_toml(
            "cdsl",
            "look",
            "dark",
            "contract = 1\nabout = \"dark\"\n[fields]\npolarity = \"dark\"\n",
        ),
    );
    ui_ev.references.insert(
        "motion/twos".to_owned(),
        entry_view_from_toml(
            "cdsm",
            "motion",
            "twos",
            "contract = 1\nabout = \"twos\"\n[fields]\ncadence = \"twos\"\n",
        ),
    );
    ref_only.insert("ui".to_owned(), ui_ev);
    let ref_style = ResolvedDemoStyle::resolve(&ref_only, &[], false).unwrap();
    assert_eq!(ref_style.look.polarity, "dark");
    assert_eq!(ref_style.motion.cadence_step_frames, 2);
    assert_eq!(ref_style.ui.look_ref.as_deref(), Some("dark"));
    assert_eq!(ref_style.ui.motion_ref.as_deref(), Some("twos"));

    // Negation handling and dedup on person words overriding inherited `ui.look` (declared only under `ui`, not top-level `look`).
    let neg_note = PersonNote {
        text: "Do not use dark mode; use light mode instead, light mode please.".to_owned(),
        kind: PersonNoteKind::Order,
        at: cgs::cal::time::Instant::from_unix_ms(0).unwrap(),
        by: None,
        decision: None,
        chosen: None,
    };
    let neg_style = ResolvedDemoStyle::resolve(&ref_only, &[neg_note], false).unwrap();
    assert_eq!(neg_style.look.polarity, "light");
    assert_eq!(neg_style.words_overrides, vec!["look.polarity: light mode"]);
    assert!(
        neg_style.not_followed.is_empty(),
        "inherited look not in top-level entries must not emit undeclared look in not_followed: {:?}",
        neg_style.not_followed
    );

    // Dedup when top-level `look` IS declared in order entries and repeated in `words`:
    let mut top_look_only = BTreeMap::new();
    top_look_only.insert(
        "look".to_owned(),
        entry_view_from_toml(
            "cdsl",
            "look",
            "dark",
            "contract = 1\nabout = \"dark\"\n[fields]\npolarity = \"dark\"\n",
        ),
    );
    let dedup_note = PersonNote {
        text: "Do not use dark mode; use light mode instead, light mode please.".to_owned(),
        kind: PersonNoteKind::Order,
        at: cgs::cal::time::Instant::from_unix_ms(0).unwrap(),
        by: None,
        decision: None,
        chosen: None,
    };
    let dedup_style = ResolvedDemoStyle::resolve(&top_look_only, &[dedup_note], false).unwrap();
    let pol_nfs: Vec<_> = dedup_style
        .not_followed
        .iter()
        .filter(|n| n.category == "look" && n.field == "polarity")
        .collect();
    assert_eq!(
        pol_nfs.len(),
        1,
        "expected deduplicated not_followed: {pol_nfs:?}"
    );

    // Verify `look.brand` reference resolution when top-level `brand` is absent.
    let mut look_ref_only = BTreeMap::new();
    let mut look_ev = entry_view_from_toml(
        "cdsl",
        "look",
        "with-brand-ref",
        "contract = 1\nabout = \"l\"\n[fields]\nbrand = \"custom\"\n",
    );
    look_ev.references.insert(
        "brand/custom".to_owned(),
        entry_view_from_toml(
            "cdsb",
            "brand",
            "custom",
            "contract = 1\nabout = \"b\"\n[fields]\naccent = \"#dc2626\"\nshort-name = \"CU\"\n",
        ),
    );
    look_ref_only.insert("look".to_owned(), look_ev);
    let look_brand_style = ResolvedDemoStyle::resolve(&look_ref_only, &[], false).unwrap();
    assert_eq!(look_brand_style.look.accent, "#dc2626");
    assert_eq!(look_brand_style.brand.short_name.as_deref(), Some("CU"));
    assert!(
        look_brand_style
            .used_fields
            .get("look")
            .is_some_and(|fs| fs.iter().any(|f| f == "brand"))
    );

    // `brand` polarity defaults must never clobber explicit `brand.ground` / `brand.ink`.
    let mut brand_only = BTreeMap::new();
    brand_only.insert(
        "brand".to_owned(),
        entry_view_from_toml(
            "cdsb",
            "brand",
            "custom",
            "contract = 1\nabout = \"b\"\n[fields]\nground = \"#123456\"\nink = \"#fedcba\"\npolarity = \"dark\"\n",
        ),
    );
    let b_style = ResolvedDemoStyle::resolve(&brand_only, &[], false).unwrap();
    assert_eq!(b_style.look.polarity, "dark");
    assert_eq!(b_style.look.ground, "#123456");
    assert_eq!(b_style.look.ink, "#fedcba");

    // Unsupported enums, unresolved refs, out-of-range numerics, and invalid tone tags are rejected via notFollowed.
    let bad_easing = make_full_entries(&[("motion", "easing", json!("spring"))]);
    let e_style = ResolvedDemoStyle::resolve(&bad_easing, &[], false).unwrap();
    assert!(
        e_style
            .not_followed
            .iter()
            .any(|n| n.category == "motion" && n.field == "easing"),
        "expected rejected spring easing in not_followed: {:?}",
        e_style.not_followed
    );

    let unsupported = make_full_entries(&[
        ("look", "elevation", json!("tonal")),
        ("look", "weight-body", json!(2000.0)),
        ("motion", "path", json!(["orbital"])),
        ("motion", "camera-move", json!(["orbit"])),
        ("sound", "release", json!("loop")),
        ("tone", "language-tag", json!("not a valid tag")),
    ]);
    let u_style = ResolvedDemoStyle::resolve(&unsupported, &[], false).unwrap();
    for expected in [
        ("look", "elevation"),
        ("look", "weight-body"),
        ("motion", "path"),
        ("motion", "camera-move"),
        ("sound", "release"),
        ("tone", "language-tag"),
    ] {
        assert!(
            u_style
                .not_followed
                .iter()
                .any(|n| n.category == expected.0 && n.field == expected.1),
            "missing rejected {expected:?} in not_followed: {:?}",
            u_style.not_followed
        );
    }

    let mut dangling_refs = BTreeMap::new();
    dangling_refs.insert(
        "look".to_owned(),
        entry_view_from_toml(
            "cdsl",
            "look",
            "dangling",
            "contract = 1\nabout = \"l\"\n[fields]\nbrand = \"missing-brand\"\n",
        ),
    );
    dangling_refs.insert(
        "ui".to_owned(),
        entry_view_from_toml(
            "cdsu",
            "ui",
            "dangling",
            "contract = 1\nabout = \"u\"\n[fields]\nmotion = \"missing-motion\"\n",
        ),
    );
    let d_style = ResolvedDemoStyle::resolve(&dangling_refs, &[], false).unwrap();
    assert!(
        d_style
            .not_followed
            .iter()
            .any(|n| n.category == "look" && n.field == "brand")
    );
    assert!(
        d_style
            .not_followed
            .iter()
            .any(|n| n.category == "ui" && n.field == "motion")
    );
}

#[test]
fn unfollowed_fields_are_reported_and_person_words_win_in_full_run() {
    let world = World::new("full-cds");
    let mut entries = Map::new();
    entries.insert(
        "brand".to_owned(),
        entry_from_toml(
            "cdsb",
            "brand",
            "house",
            "contract = 1\nabout = \"b\"\n[fields]\naccent = \"#0072b2\"\nmin-size-mm = 10.0\n",
        ),
    );
    entries.insert(
        "ui".to_owned(),
        entry_from_toml(
            "cdsu",
            "ui",
            "app",
            "contract = 1\nabout = \"u\"\n[fields]\nnavigation = \"sidebar\"\ndensity = \"compact\"\n",
        ),
    );
    entries.insert(
        "page".to_owned(),
        entry_from_toml(
            "cdsp",
            "page",
            "screen",
            "contract = 1\nabout = \"p\"\n[fields]\norientation = \"portrait\"\nbleed = 3.0\n",
        ),
    );
    entries.insert(
        "motion".to_owned(),
        entry_from_toml(
            "cdsm",
            "motion",
            "ones",
            "contract = 1\nabout = \"m\"\n[fields]\ncadence = \"ones\"\ninterruptibility = \"retargeting\"\n",
        ),
    );
    entries.insert(
        "look".to_owned(),
        entry_from_toml(
            "cdsl",
            "look",
            "light",
            "contract = 1\nabout = \"l\"\n[fields]\npolarity = \"light\"\n",
        ),
    );
    let door = StaticDoor(json!({
        "contract": 1,
        "query": { "kind": "demo.film" },
        "loading": { "piece": "cdsa", "commit": "1111111111111111111111111111111111111111" },
        "layers": [{ "kind": "own", "source": "cdsu", "commit": "2222222222222222222222222222222222222222" }],
        "pieces": [{ "piece": "cdsu", "commit": "2222222222222222222222222222222222222222" }],
        "rules": {},
        "provenance": {},
        "entries": entries
    }));

    let ord: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": "demo.film",
        "rough": true,
        "words": "Use dark mode and cadence twos.",
        "entries": {
            "brand": "house",
            "ui": "app",
            "page": "screen",
            "motion": "ones",
            "look": "light"
        },
        "brief": {
            "title": "Portrait words override",
            "alt": { "en": "Portrait rough demo." },
            "fps": 24,
            "show": { "terminal": { "columns": 40, "rows": 10, "prompt": "$ " } },
            "steps": [{ "id": "hi", "do": "type", "text": "echo hi", "expect": "hi" }],
            "say": { "hi": { "en": "Hi." } }
        },
        "requestedAt": "2026-12-29T02:00:00.000Z[UTC]"
    }))
    .unwrap();

    let outcome = world.run_with_door(&door, &ord).unwrap();
    assert_eq!(outcome.state, OrderState::Made);

    // Unfollowed fields across brand, ui, page, motion AND person-word overrides must appear!
    let nf: Vec<(String, String)> = outcome
        .not_followed
        .iter()
        .map(|n| (n.category.clone(), n.field.clone()))
        .collect();
    for expected in [
        ("brand", "min-size-mm"),
        ("ui", "navigation"),
        ("page", "bleed"),
        ("motion", "interruptibility"),
        ("motion", "cadence"),
        ("look", "polarity"),
    ] {
        assert!(
            nf.iter().any(|(c, f)| c == expected.0 && f == expected.1),
            "missing {expected:?} in notFollowed: {nf:?}"
        );
    }

    // Verify portrait orientation + person words override applied in creation info & chain.
    let info = world
        .store
        .info(
            outcome.creations[0].creation,
            cgs::store::VersionQuery::Latest,
        )
        .unwrap();
    let film_out = info.outputs.iter().find(|o| o.role == "film").unwrap();
    assert_eq!(film_out.pixels.unwrap().width, 1080);
    assert_eq!(film_out.pixels.unwrap().height, 1920);

    // Unit check for PersonNote winning directly in style resolver.
    let map = make_full_entries(&[]);
    let note = PersonNote {
        text: "Switch to dark polarity, on twos, -16 LUFS, reduced motion".to_owned(),
        kind: PersonNoteKind::Order,
        at: cgs::cal::time::Instant::from_unix_ms(0).unwrap(),
        by: None,
        decision: None,
        chosen: None,
    };
    let resolved = ResolvedDemoStyle::resolve(&map, &[note], false).unwrap();
    assert_eq!(resolved.look.polarity, "dark");
    assert_eq!(resolved.motion.cadence_step_frames, 2);
    assert_eq!(resolved.sound.loudness_lufs, Some(-16.0));
    assert_eq!(resolved.ui.reduced_motion, "opacity-only");
}

#[test]
fn kit_run_accepts_full_entries_and_clean_word_overrides() {
    let door_entries = |entries: Map<String, Value>| {
        StaticDoor(json!({
            "contract": 1,
            "query": { "kind": "demo.film" },
            "loading": { "piece": "cdsa", "commit": "1111111111111111111111111111111111111111" },
            "layers": [{ "kind": "own", "source": "cdsl", "commit": "2222222222222222222222222222222222222222" }],
            "pieces": [{ "piece": "cdsl", "commit": "2222222222222222222222222222222222222222" }],
            "rules": {},
            "provenance": {},
            "entries": entries
        }))
    };

    let ev_to_json = |ev: &cgs::descriptions::EntryView| -> Value {
        json!({
            "piece": ev.piece,
            "commit": ev.commit,
            "digest": ev.digest,
            "asked": ev.asked,
            "resolved": ev.resolved,
            "about": ev.about,
            "state": "draft",
            "fields": ev.fields.iter().map(|f| json!({
                "id": f.id,
                "value": f.value,
                "level": f.level,
                "about": f.about,
            })).collect::<Vec<_>>(),
            "words": [],
            "examples": [],
            "references": ev.references.iter().map(|(k, r)| (k.clone(), json!({
                "piece": r.piece,
                "commit": r.commit,
                "digest": r.digest,
                "asked": r.asked,
                "resolved": r.resolved,
                "about": r.about,
                "state": "draft",
                "fields": r.fields.iter().map(|f| json!({
                    "id": f.id,
                    "value": f.value,
                    "level": f.level,
                    "about": f.about,
                })).collect::<Vec<_>>(),
                "words": [],
                "examples": [],
            }))).collect::<Map<String, Value>>(),
        })
    };

    // 1. Full entry bundle (including unfollowed motion.character/signature/never) runs cleanly through kit::run.
    let world1 = World::new("full-kit");
    let full = make_full_entries(&[]);
    let mut full_json = Map::new();
    let mut ord_entries = Map::new();
    for (cat, ev) in &full {
        full_json.insert(cat.clone(), ev_to_json(ev));
        ord_entries.insert(cat.clone(), json!(ev.resolved));
    }
    let ord1: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": "demo.film",
        "rough": true,
        "language": "en",
        "entries": ord_entries,
        "brief": {
            "title": "Full bundle kit run",
            "alt": { "en": "Full bundle run." },
            "fps": 30,
            "show": { "terminal": { "columns": 40, "rows": 10, "prompt": "$ " } },
            "steps": [{ "id": "hi", "do": "type", "text": "echo hi", "expect": "hi" }],
            "say": { "hi": { "en": "Say hello cleanly." } }
        },
        "requestedAt": "2026-12-29T02:00:00.000Z[UTC]"
    }))
    .unwrap();
    let out1 = world1
        .run_with_door(&door_entries(full_json), &ord1)
        .unwrap();
    assert_eq!(out1.state, OrderState::Made);

    // 2. Overriding inherited `ui.look` without top-level `"look"` in order entries does NOT emit `not_followed` for `"look"`.
    let world2 = World::new("inherited-override-kit");
    let mut ui_ev = entry_view_from_toml(
        "cdsu",
        "ui",
        "with-refs",
        "contract = 1\nabout = \"ui\"\n[fields]\nlook = \"dark\"\n",
    );
    ui_ev.references.insert(
        "look/dark".to_owned(),
        entry_view_from_toml(
            "cdsl",
            "look",
            "dark",
            "contract = 1\nabout = \"dark\"\n[fields]\npolarity = \"dark\"\n",
        ),
    );
    let door2 = door_entries(Map::from_iter([("ui".to_owned(), ev_to_json(&ui_ev))]));
    let ord2: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": "demo.film",
        "rough": true,
        "words": "use light mode",
        "entries": { "ui": "with-refs" },
        "brief": {
            "title": "Inherited ref override",
            "alt": { "en": "Override inherited ui.look cleanly." },
            "fps": 30,
            "show": { "terminal": { "columns": 40, "rows": 10, "prompt": "$ " } },
            "steps": [{ "id": "hi", "do": "type", "text": "echo hi", "expect": "hi" }],
            "say": { "hi": { "en": "Hi." } }
        },
        "requestedAt": "2026-12-29T02:00:00.000Z[UTC]"
    }))
    .unwrap();
    let out2 = world2.run_with_door(&door2, &ord2).unwrap();
    assert_eq!(out2.state, OrderState::Made);

    // 3. `words: "dark mode"` overriding explicit `look` colours clears them from `used_fields["look"]` and records `not_followed`.
    let world3 = World::new("look-colour-override-kit");
    let look_ev = entry_view_from_toml(
        "cdsl",
        "look",
        "explicit-light",
        "contract = 1\nabout = \"l\"\n[fields]\npolarity = \"light\"\nground = \"#fafafa\"\nsurface = \"#f4f4f5\"\nsurface-alt = \"#18181b\"\nink = \"#09090b\"\nink-muted = \"#71717a\"\nborder = \"#d4d4d8\"\n",
    );
    let door3 = door_entries(Map::from_iter([("look".to_owned(), ev_to_json(&look_ev))]));
    let ord3: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": "demo.film",
        "rough": true,
        "words": "dark mode",
        "entries": { "look": "explicit-light" },
        "brief": {
            "title": "Explicit colour override",
            "alt": { "en": "Override explicit look colours via dark mode." },
            "fps": 30,
            "show": { "terminal": { "columns": 40, "rows": 10, "prompt": "$ " } },
            "steps": [{ "id": "hi", "do": "type", "text": "echo hi", "expect": "hi" }],
            "say": { "hi": { "en": "Hi." } }
        },
        "requestedAt": "2026-12-29T02:00:00.000Z[UTC]"
    }))
    .unwrap();
    let out3 = world3.run_with_door(&door3, &ord3).unwrap();
    assert_eq!(out3.state, OrderState::Made);
    let st3 = ResolvedDemoStyle::resolve(
        &BTreeMap::from([("look".to_owned(), look_ev)]),
        &[PersonNote {
            text: "dark mode".to_owned(),
            kind: PersonNoteKind::Order,
            at: cgs::cal::time::Instant::from_unix_ms(0).unwrap(),
            by: None,
            decision: None,
            chosen: None,
        }],
        true,
    )
    .unwrap();
    let used_look = st3.used_fields.get("look").cloned().unwrap_or_default();
    for overridden in [
        "polarity",
        "ground",
        "surface",
        "surface-alt",
        "ink",
        "ink-muted",
        "border",
    ] {
        assert!(
            !used_look.iter().any(|f| f == overridden),
            "{overridden} remained in used_fields[look]: {used_look:?}"
        );
        assert!(
            out3.not_followed
                .iter()
                .any(|nf| nf.category == "look" && nf.field == overridden),
            "missing {overridden} in not_followed: {:?}",
            out3.not_followed
        );
    }
}

#[test]
fn tone_example_language_tag_overridden_by_order_language() {
    let tone_ev = entry_view_from_toml(
        "cdst",
        "tone",
        "ex-lang",
        r#"
contract = 1
about = "Example-based language-tag"
[[examples]]
id = "sample-gb"
level = "normal"
like = true
note = "Use British English."
shows = ["language-tag"]
"#,
    );
    let door = StaticDoor(json!({
        "contract": 1,
        "query": { "kind": "demo.film" },
        "loading": { "piece": "cdst", "commit": "1111111111111111111111111111111111111111" },
        "layers": [{ "kind": "own", "source": "cdst", "commit": "2222222222222222222222222222222222222222" }],
        "pieces": [{ "piece": "cdst", "commit": "2222222222222222222222222222222222222222" }],
        "rules": {},
        "provenance": {},
        "entries": {
            "tone": {
                "piece": "cdst",
                "commit": "4444444444444444444444444444444444444444",
                "digest": "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                "asked": "ex-lang",
                "resolved": "ex-lang",
                "about": "Example-based language-tag",
                "state": "draft",
                "fields": [{
                    "id": "language-tag",
                    "level": "normal",
                    "about": "field language-tag",
                    "example": {
                        "id": "sample-gb",
                        "level": "normal",
                        "note": "Use British English."
                    }
                }],
                "words": [],
                "examples": [{
                    "id": "sample-gb",
                    "level": "normal",
                    "like": true,
                    "note": "Use British English.",
                    "shows": ["language-tag"]
                }],
                "references": {}
            }
        }
    }));
    let _ = tone_ev;
    let world = World::new("tone-ex-override");
    let ord: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": "demo.film",
        "rough": true,
        "language": "de",
        "entries": { "tone": "ex-lang" },
        "brief": {
            "title": "Sprachtest",
            "alt": { "de": "Deutscher Text." },
            "fps": 30,
            "show": { "terminal": { "columns": 40, "rows": 10, "prompt": "$ " } },
            "steps": [{ "id": "hi", "do": "type", "text": "echo Hallo", "expect": "Hallo" }],
            "say": { "hi": { "de": "Hallo sagen." } }
        },
        "requestedAt": "2026-12-29T02:00:00.000Z[UTC]"
    }))
    .unwrap();
    let out = world.run_with_door(&door, &ord).unwrap();
    assert_eq!(out.state, OrderState::Made);
    assert!(
        out.not_followed
            .iter()
            .any(|nf| nf.category == "tone" && nf.field == "language-tag"),
        "expected tone.language-tag example to be recorded in not_followed: {:?}",
        out.not_followed
    );
}
