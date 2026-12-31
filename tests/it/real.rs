//! Real engine (`CGSU_ENGINE` / `CGSM_ENGINE`) checks via `cgsu-hyperframes`; skipped with a
//! clear message when unset.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::Command;

use cgsu::brief::Brief;
use cgsu::generator::record;
use cgsu::render::{RenderPlan, RenderQuality, RenderResult};
use cgsu::session::{Recording, Session};
use cgsu::style::ResolvedDemoStyle;
use cgsu::{judge, scene, timing};
use serde_json::{Map, Value, json};

use crate::common::{brief, dir, program, repository};

fn engine_home() -> Option<PathBuf> {
    let home = std::env::var_os("CGSU_ENGINE")
        .or_else(|| std::env::var_os("CGSM_ENGINE"))
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    if home.is_none() {
        eprintln!("NOT RUN: CGSU_ENGINE / CGSM_ENGINE is not set");
    }
    home
}

fn drawn(home: &PathBuf, brief: &Brief, session: &Session, name: &str) {
    assert!(judge::judge(brief, session).unwrap().ok());
    let style = ResolvedDemoStyle::neutral(false);
    let plan = timing::plan_with_style(brief, session, None, &BTreeMap::new(), &style).unwrap();
    let out = dir(name);
    let folder = out.join("scene");
    scene::materialize(
        &folder,
        brief,
        &plan,
        session,
        &style.design_json(),
        &BTreeMap::new(),
        &cgs::faces::Fonts::default(),
    )
    .unwrap();
    let render_plan = RenderPlan {
        scene_dir: folder,
        width: plan.width,
        height: plan.height,
        fps: brief.fps,
        seconds: plan.seconds,
        cadence_step: style.motion.cadence_step_frames,
        quality: RenderQuality::Draft,
        span: None,
        stills_at: vec![plan.poster],
    };
    let plan_path = out.join("plan.json");
    let build_out = out.join("build-out");
    std::fs::write(&plan_path, serde_json::to_vec(&render_plan).unwrap()).unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_cgsu-hyperframes"));
    cmd.env("CGSU_ENGINE", home)
        .args(["build", "--plan"])
        .arg(&plan_path)
        .arg("--out")
        .arg(&build_out);
    if !crate::common::bwrap_sandbox() {
        cmd.env("CGSU_SANDBOX", "none");
    }
    let output = cmd.output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let result: RenderResult =
        serde_json::from_slice(&std::fs::read(build_out.join("result.json")).unwrap()).unwrap();
    assert!(result.page.is_empty(), "{:?}", result.page);
    assert!(build_out.join(&result.stills[0]).is_file());
}

#[test]
fn a_terminal_demo_passes_the_engines_check() {
    let Some(home) = engine_home() else { return };
    let brief = Brief::from_map(&brief(json!({}))).unwrap();
    let session = record(
        &crate::common::recording_cage(),
        &brief,
        &[program("bin/greet")],
    )
    .unwrap();
    drawn(&home, &brief, &session, "terminal");
}

fn page() -> Map<String, Value> {
    brief(json!({
        "show": { "web": { "address": "notes.html", "width": 960, "height": 540 } },
        "files": ["notes.html"],
        "steps": [
            { "id": "write", "do": "type", "on": "textbox \"Title\"", "text": "Water the plants" },
            { "id": "save", "do": "click", "on": "button \"Save\"", "expect": "Saved" }
        ],
        "say": { "write": { "en": "Write a note." }, "save": { "en": "Save it." } }
    }))
}

#[test]
fn a_web_demo_is_recorded_and_passes_the_engines_check() {
    let Some(home) = engine_home() else { return };
    let brief = Brief::from_map(&page()).unwrap();
    let bytes = std::fs::read(repository("tests/pages/notes.html")).unwrap();
    let files = [("notes.html".to_owned(), bytes)];
    let session = record(&crate::common::recording_cage(), &brief, &files).unwrap();
    let Recording::Web { steps } = &session.recording else {
        panic!("a web session");
    };
    assert_eq!(steps[0].typed.len(), "Water the plants".len());
    assert!(steps[1].target.is_some() && steps[1].look.is_some());
    drawn(&home, &brief, &session, "web");

    let mut changed = brief.clone();
    changed.steps[1].on = Some("button \"Send\"".to_owned());
    let session = record(&crate::common::recording_cage(), &changed, &files).unwrap();
    let judged = judge::judge(&changed, &session).unwrap();
    assert_eq!(judged.expect.len(), 1, "{:?}", judged.expect);
    assert!(
        judged.expect[0].note.contains("no button \"Send\""),
        "{:?}",
        judged.expect
    );
}
