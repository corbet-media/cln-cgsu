//! Brief all-faults-at-once validation, committed schema currency, and skill example runs.

use cgsu::brief::{self, Brief};
use serde_json::{Value, json};

use crate::common::{World, brief, order, repository};

#[test]
fn brief_collects_all_faults_at_once() {
    let bad = brief(json!({
        "title": "   ",
        "alt": { "bad_tag": "" },
        "width": 101,
        "fps": 29,
        "files": ["../escape"],
        "steps": [{ "id": "bad!", "do": "click", "on": "invalid" }],
        "say": { "missing_step": { "bad_lang": "" } },
        "parts": [{ "role": "x", "kind": "image.picture", "onClick": "nope" }]
    }));
    let err = Brief::from_map(&bad).expect_err("must refuse invalid brief");
    let msg = err.reason;
    for expected in [
        "title:",
        "alt:",
        "alt.bad_tag:",
        "width:",
        "fps:",
        "..",
        "step id",
        "click needs a web page",
        "say.missing_step:",
        "parts.x.kind:",
        "parts.x.onClick:",
    ] {
        assert!(msg.contains(expected), "missing {expected:?} in: {msg}");
    }
}

#[test]
fn skill_is_short_and_examples_validate_and_run_rough() {
    let skill_path = repository("skill/README.md");
    let skill = std::fs::read_to_string(&skill_path).unwrap();
    assert!(
        skill.lines().count() <= 140,
        "skill/README.md should be <= 2 pages (got {} lines)",
        skill.lines().count()
    );

    let mut examples: Vec<Value> = Vec::new();
    let mut lines = skill.lines();
    while let Some(line) = lines.next() {
        if line.trim() == "```json" {
            let mut body = String::new();
            for inner in lines.by_ref() {
                if inner.trim() == "```" {
                    break;
                }
                body.push_str(inner);
                body.push('\n');
            }
            let val: Value = serde_json::from_str(&body).unwrap();
            examples.push(val);
        }
    }
    assert_eq!(examples.len(), 2, "expected terminal and web examples");

    let schema = jsonschema::validator_for(&brief::brief_schema()).unwrap();
    let world = World::new("skill-examples");
    for (i, mut val) in examples.into_iter().enumerate() {
        assert!(schema.is_valid(&val), "example {i} failed schema");
        let obj = val.as_object_mut().unwrap();
        // Run with `files: []` in rough mode to prove examples assemble cleanly.
        obj.insert("files".to_owned(), json!([]));
        let mut ord = order(obj.clone(), json!([]));
        ord.rough = true;
        let out = world.run(&ord).unwrap();
        assert_eq!(out.state, cgs::store::OrderState::Made);
    }
}
