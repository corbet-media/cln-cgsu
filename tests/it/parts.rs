//! Unit and cage tests: brief validation, privacy scan, caged terminal recording, timing,
//! and schema currency.

use cgsu::brief::Brief;
use cgsu::cage::RecordingCage;
use cgsu::generator::record;
use cgsu::judge::{judge, private};
use cgsu::session::{Recording, Session};
use cgsu::{Refusal, timing};
use serde_json::{Value, json};

use crate::common::{brief, program, repository};

fn parsed(over: Value) -> Result<Brief, Refusal> {
    Brief::from_map(&brief(over))
}

fn recorded(over: Value) -> (Brief, Session) {
    let brief = parsed(over).unwrap();
    let session = record(
        &crate::common::recording_cage(),
        &brief,
        &[program("bin/greet")],
    )
    .unwrap();
    (brief, session)
}

fn said(session: &Session) -> String {
    let Recording::Terminal { steps, .. } = &session.recording else {
        panic!("a terminal session");
    };
    steps
        .iter()
        .flat_map(|s| s.output.iter().map(|(_, t)| t.as_str()))
        .collect()
}

#[test]
fn a_brief_that_cannot_be_played_is_refused() {
    let step = |s: Value| json!({ "steps": [s], "say": {} });
    for wrong in [
        step(json!({ "id": "a", "do": "click", "on": "button \"Save\"" })),
        step(json!({ "id": "a", "do": "press", "keys": ["Hyper"] })),
        step(json!({ "id": "a", "do": "type", "text": "a\nb" })),
        step(json!({ "id": "a", "do": "type", "text": "a", "hidden": true })),
        json!({ "say": { "gone": { "en": "No such step." } } }),
        json!({ "say": { "hello": { "not_a_tag": "Hello." } } }),
        json!({ "alt": { "not_a_tag": "A film." } }),
        json!({ "rights": { "holder": "", "license": "MIT", "territories": ["001"], "audience": "general" } }),
        json!({ "files": ["../outside"] }),
        json!({ "show": { "web": { "address": "gone.html", "width": 800, "height": 600 } } }),
    ] {
        assert!(parsed(wrong.clone()).is_err(), "{wrong}");
    }
}

#[test]
fn private_things_are_told_apart_from_examples() {
    for found in [
        "token ghp_abcdefghijklmnop1234",
        "-----BEGIN OPENSSH PRIVATE KEY-----", // push-guard: allow a header alone, no key
        "AbCdEf1234AbCdEf1234AbCdEf1234AbCd",
        "ada@northline-post.net",
        "/home/ada/notes",
        "C:\\Users\\ada",
    ] {
        assert!(private(found).is_some(), "{found}");
    }
    for fine in [
        "ada@example.org and bob@mail.example",
        "/tmp/demo/notes.txt",
        "commit 3f8c1d0a9b7e6f5d4c3b2a190807060504030201",
        "npm i @northline/store",
        "sk-1",
    ] {
        assert_eq!(private(fine), None, "{fine}");
    }
}

#[test]
fn the_program_runs_in_an_empty_home_without_network_and_environment() {
    if let Err(why) = crate::common::recording_cage_probe() {
        println!("NOT RUN: {why}");
        return;
    }
    let step = |id: &str, text: &str| json!({ "id": id, "do": "type", "text": text });
    let brief = parsed(json!({
        "show": { "terminal": { "columns": 120, "rows": 30, "prompt": "$ " } },
        "steps": [step("where", "greet where"), step("net", "greet net")],
        "say": {}
    }))
    .unwrap();
    let session = record(
        &RecordingCage::new(true, None),
        &brief,
        &[program("bin/greet")],
    )
    .unwrap();
    let text = said(&session);
    assert!(text.contains("home=/tmp/demo"), "{text}");
    assert!(text.contains("offline"), "{text}");
    assert!(
        !text.contains("CARGO"),
        "the environment was not cleared: {text}"
    );
    let who = std::env::var("USER").unwrap_or_default();
    assert!(who.is_empty() || !text.contains(&who), "{text}");
}

#[test]
fn a_program_that_reads_is_answered_and_exit_codes_are_kept() {
    let (brief, session) = recorded(json!({
        "steps": [
            { "id": "ask", "do": "type", "text": "greet ask", "expect": "Name?" },
            { "id": "name", "do": "type", "text": "Ada", "expect": "Welcome, Ada." },
            { "id": "bad", "do": "type", "text": "greet nothing", "expect": { "exit": 3 } },
            { "id": "wrong", "do": "type", "text": "greet hello Bo", "expect": "Goodbye" }
        ],
        "say": {}
    }));
    let judged = judge(&brief, &session).unwrap();
    assert_eq!(judged.private, []);
    let failed: Vec<&str> = judged.expect.iter().map(|f| f.step.as_str()).collect();
    assert_eq!(failed, ["wrong"], "{:?}", judged.expect);
    assert!(
        judged.expect[0].note.contains("Hello, Bo."),
        "{:?}",
        judged.expect
    );
}

/// A machine's own start files may greet every shell with its disks and its load, and set a PATH of their own: both would be in
/// the recording. Some distributions only define functions there, so those are what this test can see on any machine.
#[test]
fn the_shell_of_a_recording_knows_nothing_of_the_machine() {
    let (brief, session) = recorded(json!({
        "steps": [
            { "id": "clean", "do": "type", "text": "f=$(declare -F; alias); echo \"<${#f}>\"", "expect": "<0>" }
        ],
        "say": {}
    }));
    let judged = judge(&brief, &session).unwrap();
    assert!(judged.expect.is_empty(), "{:?}", judged.expect);
}

#[test]
fn a_long_wait_is_shortened_and_marked_and_reading_has_its_time() {
    let (brief, session) = recorded(json!({
        "steps": [{ "id": "slow", "do": "type", "text": "greet slow", "expect": "ready" }],
        "say": { "slow": { "en": "one two three four five six seven eight nine ten" } }
    }));
    let plan = timing::plan(&brief, &session, None).unwrap();
    assert_eq!(plan.cuts.len(), 1, "{:?}", plan.cuts);
    assert!(
        plan.cuts[0].to - plan.cuts[0].from <= 1.21,
        "{:?}",
        plan.cuts
    );
    let sentence = &plan.sentences[0];
    assert!(sentence.to - sentence.from >= 3.5, "{sentence:?}");
    assert!(plan.seconds < 10.0, "{}", plan.seconds);
    let frames = plan.seconds * 30.0;
    assert!((frames - frames.round()).abs() < 1e-6);
}

#[test]
fn what_a_program_leaves_running_ends_with_the_recording() {
    recorded(json!({
        "steps": [{ "id": "stay", "do": "type", "text": "greet stay", "expect": "started" }],
        "say": {}
    }));
    let left = std::fs::read_dir("/proc")
        .unwrap()
        .flatten()
        .filter_map(|e| std::fs::read(e.path().join("cmdline")).ok())
        .any(|c| c == b"sleep\x003017\0");
    assert!(!left, "a process of the recording is still running");
}

#[test]
fn committed_schemas_are_current() {
    for (name, text) in cgsu::brief::schema_files() {
        let path = format!("schema/{name}");
        if std::env::var_os("CGSU_WRITE_SCHEMA").is_some() {
            std::fs::write(repository(&path), &text).unwrap();
        }
        let committed = std::fs::read_to_string(repository(&path)).unwrap_or_default();
        assert_eq!(committed, text, "{path} is stale");
    }
    let brief_schema = cgsu::brief::brief_schema();
    let brief_bytes = std::fs::read(repository("examples/todo/brief.json")).unwrap();
    let brief_val: Value = serde_json::from_slice(&brief_bytes).unwrap();
    assert!(jsonschema::is_valid(&brief_schema, &brief_val));
}
