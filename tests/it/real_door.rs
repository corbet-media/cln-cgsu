//! Real `cds door --kind demo.film --pieces ...` test through `cgs::door::CommandDoor`.
//! Skips cleanly with a message when `CDS_DOOR_BIN` / `CDS_PIECES_DIR` are unset (as in CI).

use std::path::PathBuf;
use std::process::Command;

use cgs::cal::convention::agent::{Context, IdempotencyKey};
use cgs::cal::convention::envelope::{Actor, Cause};
use cgs::cal::convention::external::External;
use cgs::door::{Bundle, CommandDoor};
use cgs::kit::{self, Env};
use cgs::noun::{Order, OrderId};
use cgs::sink::MemorySink;
use cgs::store::{FsStore, OrderState};
use serde_json::json;

use crate::common::{Fault, default_parts, demo, dir, stand_in_tools};

#[test]
fn real_cds_door_serves_demo_film_and_runs_order() {
    let Some(door_bin) = std::env::var_os("CDS_DOOR_BIN") else {
        eprintln!(
            "skipping real_cds_door_serves_demo_film_and_runs_order: CDS_DOOR_BIN is not set"
        );
        return;
    };
    let Some(pieces_dir) = std::env::var_os("CDS_PIECES_DIR") else {
        eprintln!(
            "skipping real_cds_door_serves_demo_film_and_runs_order: CDS_PIECES_DIR is not set"
        );
        return;
    };
    let door_path = PathBuf::from(door_bin);
    let pieces_path = PathBuf::from(pieces_dir);
    if !door_path.is_file() || !pieces_path.is_dir() {
        eprintln!(
            "skipping real_cds_door_serves_demo_film_and_runs_order: {} or {} missing",
            door_path.display(),
            pieces_path.display()
        );
        return;
    }

    let out = Command::new(&door_path)
        .args(["door", "--kind", "demo.film", "--pieces"])
        .arg(&pieces_path)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "cds door --kind demo.film failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let bundle = Bundle::from_json(&out.stdout)
        .unwrap_or_else(|e| panic!("invalid bundle from cds door for demo.film: {e}"));
    assert_eq!(bundle.value()["query"]["kind"].as_str(), Some("demo.film"));

    let root = dir("real-cds-door");
    let store = FsStore::new(root.join("store"));
    let sink = MemorySink::default();
    let door = CommandDoor::new(&door_path).with_pieces(&pieces_path);
    let parts = default_parts(&root.join("parts"));

    let ord: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": "demo.film",
        "rough": true,
        "language": "en",
        "brief": {
            "title": "Real CDS door demo",
            "alt": { "en": "Rough terminal demo run through the real cds CommandDoor." },
            "width": 640,
            "height": 360,
            "fps": 30,
            "show": { "terminal": { "columns": 48, "rows": 12, "prompt": "$ " } },
            "steps": [
                { "id": "hello", "do": "type", "text": "echo hi", "expect": "hi" }
            ],
            "say": { "hello": { "en": "Print a greeting." } },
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

    let mut env = Env::new(
        &store,
        &sink,
        &door,
        Context {
            actor: Actor::rule("cgs.u.test"),
            cause: Cause::Outside(External::new("test", "cds-door", "demo").unwrap()),
            run: None,
            key: IdempotencyKey::new("real-cds/demo").unwrap(),
        },
    );
    env.parts = Some(&parts);
    let tools = stand_in_tools(Fault::None);
    env.tools = Some(&tools);

    let demo = demo();
    let outcome = kit::run(&demo, &ord, &env).unwrap();
    assert_eq!(outcome.state, OrderState::Made);

    // Second order exercising real `cds` entries (`motion` + `sound`) and real `cdsq` checks!
    fn copy_piece_dir(src: &std::path::Path, dst: &std::path::Path) {
        std::fs::create_dir_all(dst).unwrap();
        for item in std::fs::read_dir(src).unwrap() {
            let item = item.unwrap();
            let name = item.file_name();
            if name == ".git" || name == "target" {
                continue;
            }
            let sp = item.path();
            let dp = dst.join(&name);
            let ft = item.file_type().unwrap();
            if ft.is_dir() {
                copy_piece_dir(&sp, &dp);
            } else if ft.is_file() {
                std::fs::copy(&sp, &dp).unwrap();
            }
        }
    }
    let temp_pieces = root.join("pieces");
    for entry in std::fs::read_dir(&pieces_path).unwrap() {
        let entry = entry.unwrap();
        if !entry.file_type().unwrap().is_dir() {
            continue;
        }
        let name = entry.file_name();
        if name == "cds" {
            continue;
        }
        copy_piece_dir(&entry.path(), &temp_pieces.join(&name));
    }
    std::fs::create_dir_all(temp_pieces.join("cdsm/entries/real-twos")).unwrap();
    std::fs::write(
        temp_pieces.join("cdsm/entries/real-twos/entry.toml"),
        "contract = 1\nabout = \"Stepped motion\"\n[fields]\ncharacter = [\"steady\"]\ncadence = \"twos\"\n",
    )
    .unwrap();
    std::fs::create_dir_all(temp_pieces.join("cdsz/entries/real-sound")).unwrap();
    std::fs::write(
        temp_pieces.join("cdsz/entries/real-sound/entry.toml"),
        "contract = 1\nabout = \"Loudness\"\n[fields]\ncharacter = [\"clear\"]\nloudness = -14.0\n",
    )
    .unwrap();
    for entry in std::fs::read_dir(&temp_pieces).unwrap() {
        let dir_path = entry.unwrap().path();
        let ok = Command::new("git")
            .args(["init", "-q"])
            .current_dir(&dir_path)
            .status()
            .unwrap()
            .success()
            && Command::new("git")
                .args(["add", "-A"])
                .current_dir(&dir_path)
                .status()
                .unwrap()
                .success()
            && Command::new("git")
                .args([
                    "-c",
                    "user.name=test",
                    "-c",
                    "user.email=test@example.org",
                    "-c",
                    "commit.gpgsign=false",
                    "commit",
                    "-q",
                    "-m",
                    "init",
                ])
                .current_dir(&dir_path)
                .status()
                .unwrap()
                .success();
        assert!(ok, "git init/commit failed in {}", dir_path.display());
    }
    let entry_door = CommandDoor::new(&door_path).with_pieces(&temp_pieces);
    let ord_with_entries: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": "demo.film",
        "rough": true,
        "language": "en",
        "entries": {
            "motion": "real-twos",
            "sound": "real-sound"
        },
        "brief": {
            "title": "Real CDS entries and cdsq",
            "alt": { "en": "Rough terminal demo resolving real cds entries and cdsq checks." },
            "width": 640,
            "height": 360,
            "fps": 30,
            "show": { "terminal": { "columns": 48, "rows": 12, "prompt": "$ " } },
            "steps": [
                { "id": "hello", "do": "type", "text": "echo hi", "expect": "hi" }
            ],
            "say": { "hello": { "en": "Print a greeting." } },
            "rights": {
                "holder": "House",
                "license": "CC-BY-4.0",
                "territories": ["001"],
                "audience": "general"
            }
        },
        "requestedAt": "2026-12-29T02:01:00.000Z[UTC]"
    }))
    .unwrap();
    let mut env2 = Env::new(
        &store,
        &sink,
        &entry_door,
        Context {
            actor: Actor::rule("cgs.u.test"),
            cause: Cause::Outside(External::new("test", "cds-door", "entries").unwrap()),
            run: None,
            key: IdempotencyKey::new("real-cds/entries").unwrap(),
        },
    );
    env2.parts = Some(&parts);
    env2.tools = Some(&tools);
    env2.cdsq = Some(pieces_path.join("cdsq"));
    let out2 = kit::run(&demo, &ord_with_entries, &env2).unwrap();
    assert_eq!(out2.state, OrderState::Made);
}
