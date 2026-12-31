//! Contracted parts (`text.script`, `audio.voiceover`, `graphic.markup`, `sound.effect`),
//! `step`/`click` marks, rough whole, and single-part exchange keeping sibling parts untouched.

use std::sync::atomic::{AtomicU32, Ordering};

use cgs::noun::{MarkKind, MarkPosition, Order, OrderId};
use cgs::store::{OrderState, Store};
use serde_json::json;

use crate::common::{DummyPart, World, bwrap_sandbox, demo, dir};

#[test]
fn all_four_contract_part_kinds_marks_and_single_part_exchange_work() {
    let world = World::new("parts-contract");
    let parts_root = dir("parts-store");

    // Custom stateful SFX generator that emits distinct freq when revised.
    struct VersionedSfx(AtomicU32);
    impl cgs::kit::Generator for VersionedSfx {
        fn declaration(&self) -> cgs::noun::Declaration {
            DummyPart {
                kind: "sound.effect",
                letter: "z",
            }
            .declaration()
        }
        fn corrects_itself(&self) -> bool {
            false
        }
        fn checks(&self) -> Vec<Box<dyn cgs::kit::Check>> {
            Vec::new()
        }
        fn assemble(&self, make: &cgs::kit::Make<'_>) -> cgsu::Result<cgs::kit::Made> {
            let n = self.0.fetch_add(1, Ordering::Relaxed);
            let mut made = DummyPart {
                kind: "sound.effect",
                letter: "z",
            }
            .assemble(make)?;
            let d = dir("sfx-take");
            let p = d.join("take.wav");
            crate::common::ffmpeg(&[
                "-f",
                "lavfi",
                "-i",
                &format!(
                    "sine=frequency={}:sample_rate=48000:duration=0.6",
                    440 + n * 220
                ),
                "-c:a",
                "pcm_s16le",
                "-fflags",
                "+bitexact",
                p.to_str().unwrap(),
            ]);
            made.outputs[0].bytes = std::fs::read(&p).unwrap();
            made.marks[0].words = Some(format!("sfx-take-{n}"));
            Ok(made)
        }
    }

    let parts = cgs::parts::LocalParts::new()
        .register(
            "cgst",
            parts_root.join("t"),
            DummyPart {
                kind: "text.script",
                letter: "t",
            },
        )
        .register(
            "cgsa",
            parts_root.join("a"),
            DummyPart {
                kind: "audio.voiceover",
                letter: "a",
            },
        )
        .register(
            "cgsg",
            parts_root.join("g"),
            DummyPart {
                kind: "graphic.markup",
                letter: "g",
            },
        )
        .register(
            "cgsz",
            parts_root.join("z"),
            VersionedSfx(AtomicU32::new(0)),
        );

    let first_ord: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": "demo.film",
        "work": "notes-demo",
        "rough": true,
        "language": "en",
        "brief": {
            "title": "Notes full composite",
            "alt": { "en": "Rough web demo composing all four contract part kinds." },
            "width": 1280,
            "height": 720,
            "fps": 30,
            "show": { "web": { "address": "notes.html", "width": 960, "height": 540 } },
            "steps": [
                { "id": "save", "do": "click", "on": "button \"Save\"", "expect": "rough save" }
            ],
            "parts": [
                {
                    "role": "script",
                    "kind": "text.script",
                    "needsMarks": [{ "id": "line", "kind": "time" }],
                    "brief": { "steps": ["save"], "line": "Click Save to store the note." }
                },
                {
                    "role": "voice",
                    "kind": "audio.voiceover",
                    "onStep": "save",
                    "needsMarks": [{ "id": "line", "kind": "time" }],
                    "markDeps": [{ "part": "script", "mark": "line" }],
                    "brief": { "text": "Click Save to store the note." }
                },
                {
                    "role": "callout",
                    "kind": "graphic.markup",
                    "needsMarks": [{ "id": "done", "kind": "place" }],
                    "brief": { "title": "Save button" }
                },
                {
                    "role": "chime",
                    "kind": "sound.effect",
                    "onClick": "save",
                    "needsMarks": [{ "id": "hit", "kind": "time" }],
                    "brief": { "title": "Click chime" }
                }
            ],
            "rights": {
                "holder": "House",
                "license": "CC-BY-4.0",
                "territories": ["001"],
                "audience": "general"
            }
        },
        "requestedAt": "2026-12-29T02:00:00.000Z[UTC]"
    }))
    .unwrap();

    let demo = demo();
    let first = world.run_with_parts(&demo, &parts, &first_ord).unwrap();
    assert_eq!(first.state, OrderState::Made);
    assert!(first.rough);

    // Rough work: `current` exists, `latest` does NOT point at rough.
    let work_dir = world.store.store_root().unwrap().join("works/notes-demo");
    assert!(work_dir.join("current").exists());
    assert!(!work_dir.join("latest").exists());

    let v1 = first.creations[0];
    let chain1 = world
        .store
        .chain_of(v1.creation, v1.version)
        .unwrap()
        .unwrap();
    let marks1 = &chain1.marks.as_ref().unwrap().items;
    assert!(
        marks1
            .iter()
            .any(|m| m.id == "step" && m.kind == MarkKind::Time),
        "missing step mark: {marks1:?}"
    );
    assert!(
        marks1
            .iter()
            .any(|m| m.id == "click" && m.kind == MarkKind::Time),
        "missing click mark: {marks1:?}"
    );
    assert!(
        marks1
            .iter()
            .any(|m| m.id == "step:save" && m.kind == MarkKind::Time),
        "missing step:save mark: {marks1:?}"
    );
    assert!(
        marks1.iter().any(|m| m.id == "click:save"
            && m.kind == MarkKind::Time
            && matches!(m.position, MarkPosition::Number(_))),
        "missing click:save mark: {marks1:?}"
    );
    assert_eq!(chain1.works_used.len(), 4);

    // Revise ONLY `chime` (`part: "chime"`): `script`, `voice`, and `callout` stay byte-for-byte
    // at their v1 versions while the whole gets v2!
    let revise_ord: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": "demo.film",
        "revises": { "creation": v1.creation, "version": v1.version },
        "part": "chime",
        "words": "Make the chime brighter",
        "rough": true,
        "language": "en",
        "brief": first_ord.brief,
        "requestedAt": "2026-12-29T02:01:00.000Z[UTC]"
    }))
    .unwrap();

    let second = world.run_with_parts(&demo, &parts, &revise_ord).unwrap();
    assert_eq!(second.state, OrderState::Made);
    let v2 = second.creations[0];
    assert_ne!(v2.version, v1.version);

    let chain2 = world
        .store
        .chain_of(v2.creation, v2.version)
        .unwrap()
        .unwrap();
    for kept_role in ["script", "voice", "callout"] {
        let w1 = chain1
            .works_used
            .iter()
            .find(|w| w.role.as_deref() == Some(kept_role))
            .unwrap();
        let w2 = chain2
            .works_used
            .iter()
            .find(|w| w.role.as_deref() == Some(kept_role))
            .unwrap();
        assert_eq!(
            (w1.creation_id, w1.version_id),
            (w2.creation_id, w2.version_id),
            "part {kept_role} should stay untouched on single-part revision"
        );
    }
    let c1 = chain1
        .works_used
        .iter()
        .find(|w| w.role.as_deref() == Some("chime"))
        .unwrap();
    let c2 = chain2
        .works_used
        .iter()
        .find(|w| w.role.as_deref() == Some("chime"))
        .unwrap();
    assert_ne!(
        c1.version_id, c2.version_id,
        "exchanged part chime must produce a new version"
    );

    // 1. Verify graphic.markup asset, text.script lines, and sound.effect onClick-minus-hit cue.
    let recipe1 = chain1.to_recipe();
    let made1 = &recipe1.rounds[0].made;
    let demo_notes = &made1.settings["demo"];
    assert_eq!(
        demo_notes["sentences"],
        json!(["Click Save to store the note."])
    );
    let callout_design = &made1.settings["design"]["parts"]["callout"];
    assert_eq!(callout_design["asset"], json!("assets/parts/callout.svg"));
    assert_eq!(
        callout_design["marks"][0]["position"],
        json!([10, 10, 100, 60])
    );

    let click_at_s = match marks1
        .iter()
        .find(|m| m.id == "click:save")
        .unwrap()
        .position
    {
        MarkPosition::Number(ms) => ms as f64 / 1000.0,
        _ => panic!("expected numeric click mark"),
    };
    let cue_hit_ms = match marks1
        .iter()
        .find(|m| m.id == "cue:chime:hit")
        .expect("missing cue:chime:hit mark")
        .position
    {
        MarkPosition::Number(ms) => ms,
        _ => panic!("expected numeric cue:chime:hit mark"),
    };
    assert!(
        (cue_hit_ms as f64 - click_at_s * 1000.0).abs() <= 10.0,
        "cue:chime:hit mark ({cue_hit_ms}ms) must align with click:save ({}ms)",
        click_at_s * 1000.0
    );
    let sound_cues = made1.settings["soundCues"].as_array().unwrap();
    let chime_cue = sound_cues
        .iter()
        .find(|c| c["role"] == "chime")
        .expect("chime cue");
    let chime_at = chime_cue["atS"][0].as_f64().unwrap();
    assert!(
        (chime_at - (click_at_s - 0.1).max(0.0)).abs() < 0.005,
        "sound.effect hit offset 0.1s should advance cue before click {click_at_s}s, got {chime_at}s"
    );

    // 2. Verify scene.js mounts graphic.markup into #world over the window using Node DOM check.
    let scene_dir = dir("scene-dom-part");
    let b1 = cgsu::brief::Brief::from_map(
        &serde_json::from_value(serde_json::to_value(&first_ord.brief).unwrap()).unwrap(),
    )
    .unwrap();
    let s1 = cgsu::timing::rough_session(&b1);
    let st1 = cgsu::style::ResolvedDemoStyle::neutral(true);
    let p1 =
        cgsu::timing::plan_with_style(&b1, &s1, Some("en"), &Default::default(), &st1).unwrap();
    let visual = std::collections::BTreeMap::from([(
        "assets/parts/callout.svg".to_owned(),
        b"<svg xmlns='http://www.w3.org/2000/svg'/>".to_vec(),
    )]);
    let design = crate::common::with_fonts(&serde_json::json!({
        "contract": 1,
        "query": { "kind": "demo.film" },
        "layers": [],
        "pieces": [],
        "entries": {}
    }));
    let fonts = cgs::faces::Fonts::new(&design, &Default::default()).unwrap();
    cgsu::scene::materialize(
        &scene_dir,
        &b1,
        &p1,
        &s1,
        &made1.settings["design"],
        &visual,
        &fonts,
    )
    .unwrap();
    assert!(scene_dir.join("assets/parts/callout.svg").is_file());
    // The design's faces are files of the scene, declared under their family names.
    let css = std::fs::read_to_string(scene_dir.join("faces.css")).unwrap();
    assert!(css.contains("font-family:\"Noto Sans Mono\""), "{css}");
    for face in fonts.all().iter().flat_map(|font| &font.faces) {
        assert!(scene_dir.join("design-fonts").join(&face.file).is_file());
        assert!(css.contains(&face.file), "{css}");
    }
    let index = std::fs::read_to_string(scene_dir.join("index.html")).unwrap();
    assert!(index.contains("href=\"faces.css\""), "{index}");
    let dom_probe = std::process::Command::new(cgsu::cage::find("node").unwrap())
        .arg("-e")
        .arg(
            r#"
const fs = require('fs'), vm = require('vm'), path = require('path');
const mkEl = (id) => ({
  id, style: { _props: {}, setProperty(k,v){this._props[k]=v;} },
  dataset: {}, children: [], firstElementChild: null,
  appendChild(c){this.children.push(c); return c;}
});
const els = new Map();
for (const id of ['film','area','world','window','bar','name','progress','term','page','ring','pointer','band','progress-bar','say','keys','cut']) {
  els.set(id, mkEl(id));
}
els.get('progress-bar').firstElementChild = mkEl('pb-fill');
els.get('cut').children = [mkEl('c1')];
const g = {
  document: {
    documentElement: mkEl('html'), body: mkEl('body'),
    getElementById: (id) => els.get(id),
    createElement: (tag) => mkEl(tag),
  },
};
g.window = g;
const d = process.argv[1];
for (const f of ['words.js', 'design.js', 'scene.js']) {
  vm.runInNewContext(fs.readFileSync(path.join(d, f), 'utf8'), g);
}
const vp = els.get('world').children.filter(c => c.className === 'visual-part');
console.log(JSON.stringify(vp.map(c => ({ src: c.src, role: c.dataset.role, left: c.style.left, top: c.style.top, width: c.style.width, height: c.style.height }))));
"#,
        )
        .arg(&scene_dir)
        .output()
        .unwrap();
    assert!(
        dom_probe.status.success(),
        "{}",
        String::from_utf8_lossy(&dom_probe.stderr)
    );
    let mounted: serde_json::Value = serde_json::from_slice(&dom_probe.stdout).unwrap();
    // The part was drawn on a picture of the window, so it lies over the window.
    let window = p1.window.as_ref().unwrap();
    let px = |v: f64| format!("{}px", v.round());
    assert_eq!(
        mounted,
        json!([{
            "src": "assets/parts/callout.svg",
            "role": "callout",
            "left": px(window.x + window.pad),
            "top": px(window.y + window.title + window.pad),
            "width": px(window.w - 2.0 * window.pad),
            "height": px(window.h - window.title - 2.0 * window.pad),
        }])
    );

    // 3. Parent rough=true cannot be cleared by part spec rough=false.
    let child_not_rough: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": "demo.film",
        "rough": true,
        "language": "en",
        "brief": {
            "title": "Inherited rough flag",
            "alt": { "en": "Parent rough beats child rough=false." },
            "width": 1280,
            "height": 720,
            "fps": 30,
            "show": { "web": { "address": "notes.html", "width": 960, "height": 540 } },
            "steps": [{ "id": "save", "do": "click", "on": "button \"Save\"", "expect": "rough save" }],
            "say": { "save": { "en": "Save note." } },
            "parts": [{ "role": "chime", "kind": "sound.effect", "onClick": "save", "rough": false, "brief": { "title": "Chime" } }]
        },
        "requestedAt": "2026-12-29T02:02:00.000Z[UTC]"
    }))
    .unwrap();
    let res_rough = world
        .run_with_parts(&demo, &parts, &child_not_rough)
        .unwrap();
    let chime_work = world
        .store
        .chain_of(
            res_rough.creations[0].creation,
            res_rough.creations[0].version,
        )
        .unwrap()
        .unwrap()
        .works_used
        .into_iter()
        .find(|w| w.role.as_deref() == Some("chime"))
        .unwrap();
    let chime_info = cgs::store::FsStore::new(parts_root.join("z"))
        .info(
            chime_work.creation_id,
            cgs::store::VersionQuery::Version(chime_work.version_id),
        )
        .unwrap();
    assert!(
        chime_info.rough,
        "parent rough must propagate over child rough=false"
    );

    // 4. Preconditions (withheld recording or unavailable engine) fail BEFORE contracting any paid part!
    struct CountingPart {
        kind: &'static str,
        letter: &'static str,
        calls: std::sync::Arc<AtomicU32>,
    }
    impl cgs::kit::Generator for CountingPart {
        fn declaration(&self) -> cgs::noun::Declaration {
            DummyPart {
                kind: self.kind,
                letter: self.letter,
            }
            .declaration()
        }
        fn corrects_itself(&self) -> bool {
            false
        }
        fn checks(&self) -> Vec<Box<dyn cgs::kit::Check>> {
            Vec::new()
        }
        fn assemble(&self, make: &cgs::kit::Make<'_>) -> cgsu::Result<cgs::kit::Made> {
            self.calls.fetch_add(1, Ordering::Relaxed);
            DummyPart {
                kind: self.kind,
                letter: self.letter,
            }
            .assemble(make)
        }
    }
    let part_calls = std::sync::Arc::new(AtomicU32::new(0));
    let guarded_parts = cgs::parts::LocalParts::new()
        .register(
            "cgst",
            parts_root.join("cgst-count"),
            CountingPart {
                kind: "text.script",
                letter: "t",
                calls: part_calls.clone(),
            },
        )
        .register(
            "cgsa",
            parts_root.join("cgsa-count"),
            CountingPart {
                kind: "audio.voiceover",
                letter: "a",
                calls: part_calls.clone(),
            },
        )
        .register(
            "cgsg",
            parts_root.join("cgsg-count"),
            CountingPart {
                kind: "graphic.markup",
                letter: "g",
                calls: part_calls.clone(),
            },
        )
        .register(
            "cgsz",
            parts_root.join("cgsz-count"),
            CountingPart {
                kind: "sound.effect",
                letter: "z",
                calls: part_calls.clone(),
            },
        );

    let withheld_or_missing_engine: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": "demo.film",
        "rough": true,
        "language": "en",
        "brief": {
            "title": "No engine must not call parts",
            "alt": { "en": "No parts run without engine." },
            "width": 640,
            "height": 360,
            "fps": 30,
            "show": { "terminal": { "columns": 40, "rows": 10, "prompt": "$ " } },
            "steps": [{ "id": "hi", "do": "type", "text": "echo ok", "expect": "ok" }],
            "parts": [
                { "role": "script", "kind": "text.script", "brief": { "steps": ["hi"] } },
                { "role": "voice", "kind": "audio.voiceover", "onStep": "hi", "brief": { "text": "Hi." } }
            ]
        },
        "requestedAt": "2026-12-29T02:03:00.000Z[UTC]"
    }))
    .unwrap();
    assert!(
        world
            .run_with_tools_and_parts(
                &demo,
                &cgs::tools::LocalTools::new(),
                &guarded_parts,
                &withheld_or_missing_engine
            )
            .is_err()
    );
    assert_eq!(
        part_calls.load(Ordering::Relaxed),
        0,
        "missing engine must bill zero parts"
    );

    // Bad expectation on live brief withholds before Phase 1/Phase 2 parts run.
    let mut bad_expect: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": "demo.film",
        "language": "en",
        "inputs": [world.greet()],
        "brief": {
            "title": "Expect failure before parts",
            "alt": { "en": "No parts run when expect fails." },
            "width": 640,
            "height": 360,
            "fps": 30,
            "files": ["bin/greet"],
            "show": { "terminal": { "columns": 40, "rows": 10, "prompt": "$ " } },
            "steps": [{ "id": "hi", "do": "type", "text": "greet hello Ada", "expect": "NEVER_MATCH" }],
            "parts": [
                { "role": "script", "kind": "text.script", "brief": { "steps": ["hi"] } },
                { "role": "voice", "kind": "audio.voiceover", "onStep": "hi", "brief": { "text": "Hi." } }
            ]
        },
        "requestedAt": "2026-12-29T02:04:00.000Z[UTC]"
    }))
    .unwrap();
    bad_expect.inputs = serde_json::from_value(json!([world.greet()])).unwrap();
    let bad_out = world
        .run_with_parts(&demo, &guarded_parts, &bad_expect)
        .unwrap();
    assert_eq!(bad_out.state, OrderState::Abandoned);
    assert_eq!(
        part_calls.load(Ordering::Relaxed),
        0,
        "expect failure must withhold before calling parts"
    );

    // 5. Reject onClick on hidden or non-click steps and Phase 1 -> Phase 2 dependency.
    assert!(
        cgsu::brief::Brief::from_map(&crate::common::brief(json!({
            "files": [],
            "steps": [
                { "id": "hide", "do": "type", "text": "echo hi", "hidden": true },
                { "id": "show", "do": "type", "text": "echo ok", "expect": "ok" }
            ],
            "parts": [{ "role": "chime", "kind": "sound.effect", "onClick": "hide", "brief": {} }]
        })))
        .is_err()
    );
    assert!(
        cgsu::brief::Brief::from_map(&crate::common::brief(json!({
            "files": [],
            "steps": [{ "id": "w", "do": "wait", "text": "ready" }],
            "parts": [{ "role": "chime", "kind": "sound.effect", "onClick": "w", "brief": {} }]
        })))
        .is_err()
    );

    let cross_phase: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": "demo.film",
        "rough": true,
        "language": "en",
        "brief": {
            "title": "Cross phase dep",
            "alt": { "en": "Reject text.script depending on phase-2 sound.effect." },
            "width": 640,
            "height": 360,
            "fps": 30,
            "show": { "terminal": { "columns": 40, "rows": 10, "prompt": "$ " } },
            "steps": [{ "id": "hi", "do": "type", "text": "echo ok", "expect": "ok" }],
            "parts": [
                { "role": "chime", "kind": "sound.effect", "onStep": "hi", "brief": {} },
                { "role": "script", "kind": "text.script", "markDeps": [{ "part": "chime", "mark": "hit" }], "brief": { "steps": ["hi"] } }
            ]
        },
        "requestedAt": "2026-12-29T02:05:00.000Z[UTC]"
    }))
    .unwrap();
    let cross_err = world
        .run_with_parts(&demo, &parts, &cross_phase)
        .expect_err("text.script depending on phase-2 part must fail explicitly");
    assert!(
        cross_err.reason.contains("phase-2"),
        "expected phase-2 refusal, got: {}",
        cross_err.reason
    );

    // 6. Reject out-of-range sound cue timestamps (`at >= seconds`) rather than silently dropping them.
    let cue_wav_dir = dir("oob-wav");
    let cue_wav = cue_wav_dir.join("oob.wav");
    crate::common::ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=440:sample_rate=48000:duration=0.4",
        "-c:a",
        "pcm_s16le",
        cue_wav.to_str().unwrap(),
    ]);
    let oob = cgsu::sound::prepare_cues_in(
        &[(
            cgsu::brief::SoundEntry {
                role: "fx".to_owned(),
                at: vec![2.5],
                gain: 0.0,
                fade_in: 0.0,
                fade_out: 0.0,
                from: 0.0,
            },
            cue_wav.clone(),
        )],
        2.0,
        -14.0,
        &cgsu::style::ResolvedDemoStyle::neutral(false),
        bwrap_sandbox(),
    )
    .expect_err("cue timestamp at >= seconds must refuse explicitly");
    assert!(
        oob.reason.contains("outside film duration"),
        "{}",
        oob.reason
    );

    // 7. Reserved scene path overwrite, negative part.from, web Press+onClick, and Phase-2 markDeps cycle refuse before billing paid parts.
    assert!(
        cgsu::brief::Brief::from_map(&crate::common::brief(json!({
            "files": [],
            "steps": [{ "id": "show", "do": "type", "text": "echo ok", "expect": "ok" }],
            "parts": [{ "role": "callout", "kind": "graphic.markup", "asset": "scene.js", "brief": {} }]
        })))
        .is_err()
    );
    assert!(
        cgsu::brief::Brief::from_map(&crate::common::brief(json!({
            "files": [],
            "steps": [{ "id": "show", "do": "type", "text": "echo ok", "expect": "ok" }],
            "parts": [{ "role": "sfx", "kind": "sound.effect", "from": -1.0, "brief": {} }]
        })))
        .is_err()
    );
    assert!(
        cgsu::brief::Brief::from_map(&crate::common::brief(json!({
            "files": [],
            "show": { "web": { "address": "notes.html", "width": 960, "height": 540 } },
            "steps": [{ "id": "send", "do": "press", "keys": ["Enter"] }],
            "parts": [{ "role": "sfx", "kind": "sound.effect", "onClick": "send", "brief": {} }]
        })))
        .is_err()
    );
    assert!(
        cgsu::brief::Brief::from_map(&crate::common::brief(json!({
            "files": [],
            "steps": [{ "id": "show", "do": "type", "text": "echo ok", "expect": "ok" }],
            "parts": [
                { "role": "a", "kind": "sound.effect", "markDeps": [{ "part": "b", "mark": "hit" }], "brief": {} },
                { "role": "b", "kind": "graphic.markup", "markDeps": [{ "part": "a", "mark": "done" }], "brief": {} }
            ]
        })))
        .is_err()
    );

    // 8. Two same-language voiceovers placed at distinct timestamps merge chronologically instead of dropping the second.
    let part_calls2 = std::sync::Arc::new(AtomicU32::new(0));
    let merged_world = World::new("voice-merge");
    struct MultiVoice;
    impl cgs::kit::Generator for MultiVoice {
        fn declaration(&self) -> cgs::noun::Declaration {
            DummyPart {
                kind: "audio.voiceover",
                letter: "a",
            }
            .declaration()
        }
        fn corrects_itself(&self) -> bool {
            false
        }
        fn checks(&self) -> Vec<Box<dyn cgs::kit::Check>> {
            Vec::new()
        }
        fn assemble(&self, make: &cgs::kit::Make<'_>) -> cgsu::Result<cgs::kit::Made> {
            let mut made = DummyPart {
                kind: "audio.voiceover",
                letter: "a",
            }
            .assemble(make)?;
            let line = make.order.brief["line"].as_str().unwrap_or("Voice");
            made.captions = vec![cgs::kit::MadeCaption {
                language: "en".to_owned(),
                bytes: format!("WEBVTT\n\n00:00.050 --> 00:00.350\n{line}\n").into_bytes(),
            }];
            Ok(made)
        }
    }
    let multi_parts = cgs::parts::LocalParts::new()
        .register(
            "cgst",
            parts_root.join("cgst-multi"),
            DummyPart {
                kind: "text.script",
                letter: "t",
            },
        )
        .register("cgsa", parts_root.join("cgsa-multi"), MultiVoice)
        .register(
            "cgsg",
            parts_root.join("cgsg-multi"),
            DummyPart {
                kind: "graphic.markup",
                letter: "g",
            },
        )
        .register(
            "cgsz",
            parts_root.join("cgsz-multi"),
            DummyPart {
                kind: "sound.effect",
                letter: "z",
            },
        );
    let dual_voice_ord: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": "demo.film",
        "rough": true,
        "language": "en",
        "brief": {
            "title": "Dual voice merge",
            "alt": { "en": "Two English voiceovers merged by placement." },
            "width": 640,
            "height": 360,
            "fps": 30,
            "show": { "terminal": { "columns": 40, "rows": 10, "prompt": "$ " } },
            "steps": [{ "id": "hi", "do": "type", "text": "echo hi", "expect": "hi" }],
            "parts": [
                { "role": "v1", "kind": "audio.voiceover", "at": [0.2], "brief": { "line": "First line" } },
                { "role": "v2", "kind": "audio.voiceover", "at": [1.5], "brief": { "line": "Second line" } }
            ]
        },
        "requestedAt": "2026-12-29T02:06:00.000Z[UTC]"
    }))
    .unwrap();
    let mv_out = merged_world
        .run_with_parts(&demo, &multi_parts, &dual_voice_ord)
        .unwrap();
    assert_eq!(mv_out.state, OrderState::Made);
    let mv_info = merged_world
        .store
        .info(
            mv_out.creations[0].creation,
            cgs::store::VersionQuery::Latest,
        )
        .unwrap();
    let vtt = String::from_utf8(
        merged_world
            .store
            .read_blob(&mv_info.captions[0].descriptor.digest, 0, None)
            .unwrap(),
    )
    .unwrap();
    assert!(
        vtt.contains("First line") && vtt.contains("Second line"),
        "{vtt}"
    );
    assert!(
        vtt.contains("00:00:01.550 -->"),
        "expected shifted v2 cue in {vtt}"
    );

    // 9. Hidden terminal setup step feeds avt::Terminal screen state before visible steps.
    let b_hidden = cgsu::brief::Brief::from_map(&crate::common::brief(json!({
        "files": [],
        "steps": [
            { "id": "setup", "do": "type", "text": "echo prep", "hidden": true },
            { "id": "show", "do": "type", "text": "echo done", "expect": "done" }
        ],
        "say": {}
    })))
    .unwrap();
    let s_hidden = cgsu::session::Session {
        recording: cgsu::session::Recording::Terminal {
            start: "$ ".to_owned(),
            steps: vec![
                cgsu::session::TerminalStep {
                    id: "setup".to_owned(),
                    typed: vec![],
                    output: vec![(0, "PREP_LINE\r\n$ ".to_owned())],
                    exit: Some(0),
                },
                cgsu::session::TerminalStep {
                    id: "show".to_owned(),
                    typed: vec!["d".to_owned(), "o".to_owned()],
                    output: vec![(0, "\r\ndone\r\n$ ".to_owned())],
                    exit: Some(0),
                },
            ],
        },
    };
    let p_hidden = cgsu::timing::plan_with_style(
        &b_hidden,
        &s_hidden,
        None,
        &Default::default(),
        &cgsu::style::ResolvedDemoStyle::neutral(true),
    )
    .unwrap();
    let first_text: String = p_hidden.screens[0]
        .v
        .rows
        .iter()
        .flat_map(|r| r.iter().map(|c| c.t.as_str()))
        .collect();
    assert!(
        first_text.contains("PREP_LINE"),
        "hidden step output must update initial terminal screen state: {first_text:?}"
    );
    let _ = part_calls2;
}

#[test]
fn voiceover_captions_win_over_say_in_same_language() {
    let world = World::new("voice-captions-win");
    let parts_root = dir("voice-captions-parts");

    struct CaptionVoice;
    impl cgs::kit::Generator for CaptionVoice {
        fn declaration(&self) -> cgs::noun::Declaration {
            DummyPart {
                kind: "audio.voiceover",
                letter: "a",
            }
            .declaration()
        }
        fn corrects_itself(&self) -> bool {
            false
        }
        fn checks(&self) -> Vec<Box<dyn cgs::kit::Check>> {
            Vec::new()
        }
        fn assemble(&self, make: &cgs::kit::Make<'_>) -> cgsu::Result<cgs::kit::Made> {
            let mut made = DummyPart {
                kind: "audio.voiceover",
                letter: "a",
            }
            .assemble(make)?;
            made.captions = vec![cgs::kit::MadeCaption {
                language: "en".to_owned(),
                bytes: b"WEBVTT\n\n00:00:00.000 --> 00:00:01.000\nSpoken voiceover line.\n"
                    .to_vec(),
            }];
            Ok(made)
        }
    }

    let parts = cgs::parts::LocalParts::new()
        .register(
            "cgst",
            parts_root.join("t"),
            DummyPart {
                kind: "text.script",
                letter: "t",
            },
        )
        .register("cgsa", parts_root.join("a"), CaptionVoice)
        .register(
            "cgsg",
            parts_root.join("g"),
            DummyPart {
                kind: "graphic.markup",
                letter: "g",
            },
        )
        .register(
            "cgsz",
            parts_root.join("z"),
            DummyPart {
                kind: "sound.effect",
                letter: "z",
            },
        );

    let ord: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": "demo.film",
        "rough": true,
        "language": "en",
        "brief": {
            "title": "Voice caption priority",
            "alt": { "en": "Voiceover caption takes priority over say." },
            "width": 640,
            "height": 360,
            "fps": 30,
            "show": { "terminal": { "columns": 40, "rows": 10, "prompt": "$ " } },
            "steps": [{ "id": "build", "do": "type", "text": "echo ok", "expect": "ok" }],
            "say": { "build": { "en": "Say fallback line." } },
            "parts": [
                { "role": "voice", "kind": "audio.voiceover", "onStep": "build", "brief": { "text": "Spoken." } }
            ],
            "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
        },
        "requestedAt": "2026-12-29T02:00:00.000Z[UTC]"
    }))
    .unwrap();

    let out = world.run_with_parts(&demo(), &parts, &ord).unwrap();
    assert_eq!(out.state, OrderState::Made);
    let at = out.creations[0];
    let info = world
        .store
        .info(at.creation, cgs::store::VersionQuery::Version(at.version))
        .unwrap();
    let en_cap = info
        .captions
        .iter()
        .find(|c| c.language == "en")
        .expect("en caption present");
    let vtt = String::from_utf8_lossy(
        &world
            .store
            .read_blob(&en_cap.descriptor.digest, 0, None)
            .unwrap(),
    )
    .into_owned();
    assert!(
        vtt.contains("Spoken voiceover line."),
        "expected voiceover captions to win over say captions, got: {vtt}"
    );
    assert!(
        !vtt.contains("Say fallback line."),
        "say caption should not shadow voiceover caption: {vtt}"
    );
}

/// Draws on the picture it is given, as `cgsg` does: the marked picture, and what was drawn alone.
struct Marker;

impl cgs::kit::Generator for Marker {
    fn declaration(&self) -> cgs::noun::Declaration {
        DummyPart {
            kind: "graphic.markup",
            letter: "g",
        }
        .declaration()
    }
    fn corrects_itself(&self) -> bool {
        false
    }
    fn checks(&self) -> Vec<Box<dyn cgs::kit::Check>> {
        Vec::new()
    }
    fn assemble(&self, make: &cgs::kit::Make<'_>) -> cgsu::Result<cgs::kit::Made> {
        let mut made = DummyPart {
            kind: "graphic.markup",
            letter: "g",
        }
        .assemble(make)?;
        let given = &make.inputs["picture"][0];
        assert_eq!(given.descriptor.media_type, "image/png");
        for role in ["png", "layer"] {
            made.outputs.push(cgs::kit::MadeOutput {
                role: role.to_owned(),
                bytes: given.bytes.clone(),
                media_type: "image/png".to_owned(),
                pixels: Some(png_size(&given.bytes)),
                duration_ms: None,
            });
        }
        Ok(made)
    }
}

/// Width and height as the first block of a PNG states them.
fn png_size(png: &[u8]) -> cgs::noun::Pixels {
    let at = |i: usize| u32::from_be_bytes(png[i..i + 4].try_into().unwrap());
    cgs::noun::Pixels {
        width: at(16),
        height: at(20),
    }
}

#[test]
fn a_callout_is_drawn_on_the_window_and_its_layer_lies_over_the_film() {
    let world = World::new("callout");
    let parts = cgs::parts::LocalParts::new().register("cgsg", dir("callout-parts"), Marker);
    let order: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": "demo.film",
        "rough": true,
        "language": "en",
        "brief": {
            "title": "Where to save",
            "alt": { "en": "A web page with its Save button pointed out." },
            "width": 1280,
            "height": 720,
            "fps": 30,
            "show": { "web": { "address": "notes.html", "width": 960, "height": 540 } },
            "steps": [
                { "id": "save", "do": "click", "on": "button \"Save\"", "expect": "rough save" }
            ],
            "parts": [
                { "role": "callout", "kind": "graphic.markup", "onStep": "save", "brief": { "title": "Save" } }
            ],
            "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
        },
        "requestedAt": "2026-12-29T02:00:00.000Z[UTC]"
    }))
    .unwrap();
    let out = world.run_with_parts(&demo(), &parts, &order).unwrap();
    assert_eq!(out.state, OrderState::Made, "{:?}", out.reasons);
    let at = out.creations[0];
    let chain = world
        .store
        .chain_of(at.creation, at.version)
        .unwrap()
        .unwrap();
    let part = &chain.to_recipe().rounds[0].made.settings["design"]["parts"]["callout"];
    let place: Vec<u64> = serde_json::from_value(part["place"].clone()).unwrap();
    assert_eq!(part["output"], "layer");
    assert_eq!(part["pixels"]["width"], place[2]);
    assert_eq!(part["pixels"]["height"], place[3]);
    assert!(part["to"].as_f64().unwrap() > part["from"].as_f64().unwrap());
}
