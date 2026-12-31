//! Conformance tests for `orders/` and the `cgsu` CLI binary:
//! - `orders/` contains 8..=12 ordinary `demo.film` orders
//! - every order validates against `schema/demo.film.brief.json` and runs to `OrderState::Made`
//!   with stand-in engine and contract parts
//! - `cgsu schema --check`, `cgsu declaration`, and `cgsu run` without `CGSU_ENGINE` / `CGSM_ENGINE`
//!   refuses cleanly with `unavailable`

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;

use cgs::door::{Bundle, Door, FileDoor, Query};
use cgs::kit::Generator;
use cgs::noun::{Declaration, Determinism, KindDecl, Order, OrderId, Styles};
use cgs::store::{OrderState, Store};
use cgs::tools::ToolCatalog;
use cgsu::brief;
use serde_json::{Map, Value, json};

use crate::common::{World, demo, dir, entry_from_toml, repository};

struct OrdersDoor(Value);

impl OrdersDoor {
    fn new() -> Self {
        Self(json!({
            "contract": 1,
            "query": { "kind": "demo.film" },
            "loading": { "piece": "cdsa", "commit": "1111111111111111111111111111111111111111" },
            "layers": [{ "kind": "own", "source": "cdsu", "commit": "2222222222222222222222222222222222222222" }],
            "pieces": [{ "piece": "cdsu", "commit": "2222222222222222222222222222222222222222" }],
            "rules": {},
            "provenance": {},
            "entries": {}
        }))
    }
}

impl Door for OrdersDoor {
    fn as_sync(&self) -> Option<&(dyn Door + Send + Sync)> {
        Some(self)
    }

    fn bundle(&self, query: &Query) -> cgsu::Result<Bundle> {
        let mut entries = Map::new();
        for (cat, expr) in &query.entries {
            let e = match (cat.as_str(), expr.as_str()) {
                ("brand", name) => entry_from_toml(
                    "cdsb",
                    "brand",
                    name,
                    "contract = 1\nabout = \"b\"\n[fields]\ndisplay-name = \"House\"\n",
                ),
                ("look", "light-paper") => entry_from_toml(
                    "cdsl",
                    "look",
                    "light-paper",
                    "contract = 1\nabout = \"l\"\n[fields]\npolarity = \"light\"\n",
                ),
                ("look", name) => entry_from_toml(
                    "cdsl",
                    "look",
                    name,
                    "contract = 1\nabout = \"l\"\n[fields]\npolarity = \"dark\"\n",
                ),
                ("ui", "full-motion") => entry_from_toml(
                    "cdsu",
                    "ui",
                    "full-motion",
                    "contract = 1\nabout = \"u\"\n[fields]\nreduced-motion = \"none\"\n",
                ),
                ("ui", name) => entry_from_toml(
                    "cdsu",
                    "ui",
                    name,
                    "contract = 1\nabout = \"u\"\n[fields]\ninput-mode = \"keyboard-only\"\n",
                ),
                ("motion", "ones-fluid") => entry_from_toml(
                    "cdsm",
                    "motion",
                    "ones-fluid",
                    "contract = 1\nabout = \"m\"\n[fields]\ncadence = \"ones\"\n",
                ),
                ("motion", name) => entry_from_toml(
                    "cdsm",
                    "motion",
                    name,
                    "contract = 1\nabout = \"m\"\n[fields]\ncadence = \"twos\"\n",
                ),
                ("page", name) => entry_from_toml(
                    "cdsp",
                    "page",
                    name,
                    "contract = 1\nabout = \"p\"\n[fields]\norientation = \"landscape\"\n",
                ),
                ("journey", name) => entry_from_toml(
                    "cdsj",
                    "journey",
                    name,
                    "contract = 1\nabout = \"j\"\n[fields]\nprogress-cue = \"steps\"\n",
                ),
                ("outline", name) => entry_from_toml(
                    "cdso",
                    "outline",
                    name,
                    "contract = 1\nabout = \"o\"\n[fields]\nunit = \"seconds\"\nsize = [2.0, 20.0]\n",
                ),
                ("tone", name) => entry_from_toml(
                    "cdst",
                    "tone",
                    name,
                    "contract = 1\nabout = \"t\"\n[fields]\nlanguage-tag = \"en\"\nexclamation-marks = \"never\"\n",
                ),
                ("sound", "loud-master") => entry_from_toml(
                    "cdsz",
                    "sound",
                    "loud-master",
                    "contract = 1\nabout = \"s\"\n[fields]\nloudness = -9.0\n",
                ),
                ("sound", name) => entry_from_toml(
                    "cdsz",
                    "sound",
                    name,
                    "contract = 1\nabout = \"s\"\n[fields]\nloudness = -14.0\n",
                ),
                (c, n) => entry_from_toml("cdsu", c, n, "contract = 1\nabout = \"x\"\n[fields]\n"),
            };
            entries.insert(cat.clone(), e);
        }
        let mut val = self.0.clone();
        val["entries"] = Value::Object(entries);
        Bundle::from_value(val)
    }
}

#[test]
fn orders_validate_and_run_through_standin() {
    let orders_dir = repository("orders");
    let mut files: Vec<_> = std::fs::read_dir(&orders_dir)
        .expect("orders/ directory must exist")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|ext| ext == "json"))
        .collect();
    files.sort();
    assert!(
        (8..=12).contains(&files.len()),
        "expected 8..=12 orders in orders/, found {}",
        files.len()
    );

    let schema = jsonschema::validator_for(&brief::brief_schema()).unwrap();
    let mut seen_ids: BTreeSet<OrderId> = BTreeSet::new();
    let entries_door = OrdersDoor::new();
    let empty_door = FileDoor::new(repository("tests/it/fixtures/bundle.json"));
    let tool_findings =
        ToolCatalog::validate_dir(&repository("tools"), Some(&demo().declaration()));
    assert!(
        tool_findings.is_empty(),
        "tools/ validation findings: {tool_findings:?}"
    );

    let run_order_dir =
        |label: &str, list: &[std::path::PathBuf], seen_ids: &mut BTreeSet<OrderId>| {
            for path in list {
                let name = path.file_stem().unwrap().to_string_lossy().into_owned();
                let bytes = std::fs::read(path).unwrap();
                let value: Value = serde_json::from_slice(&bytes)
                    .unwrap_or_else(|e| panic!("{}: invalid json: {e}", path.display()));
                let brief_val = value.get("brief").expect("order brief");
                if let Err(err) = schema.validate(brief_val) {
                    panic!("{}: brief fails schema: {err}", path.display());
                }
                let ord: Order = serde_json::from_value(value)
                    .unwrap_or_else(|e| panic!("{}: invalid cgs Order: {e}", path.display()));
                assert!(
                    seen_ids.insert(ord.order),
                    "{}: duplicate order id",
                    path.display()
                );
                assert_eq!(ord.kind, "demo.film");

                let world = World::new(&format!("{label}-{name}"));
                let door: &dyn cgs::door::Door = if ord.entries.is_empty() {
                    &empty_door
                } else {
                    &entries_door
                };
                let outcome = world
                    .run_with_door_and_generator(&demo(), door, &ord)
                    .unwrap_or_else(|e| panic!("{}: kit refused: {e}", path.display()));
                assert_eq!(
                    outcome.state,
                    OrderState::Made,
                    "{}: {:?}",
                    path.display(),
                    world.store.rounds(ord.order)
                );
                let created = outcome.creations[0];
                let info = world
                    .store
                    .info(
                        created.creation,
                        cgs::store::VersionQuery::Version(created.version),
                    )
                    .unwrap();
                let roles: Vec<&str> = info.outputs.iter().map(|o| o.role.as_str()).collect();
                assert_eq!(roles, ["film", "poster"], "{}", path.display());
            }
        };

    run_order_dir("ord", &files, &mut seen_ids);

    let line_orders_dir = repository("line/orders");
    let mut line_files: Vec<_> = std::fs::read_dir(&line_orders_dir)
        .expect("line/orders/ directory must exist")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|ext| ext == "json"))
        .collect();
    line_files.sort();
    assert!(!line_files.is_empty(), "line/orders/ must not be empty");
    run_order_dir("line", &line_files, &mut seen_ids);
}

#[test]
fn cli_declaration_schema_check_and_missing_engine_refusal() {
    let bin = env!("CARGO_BIN_EXE_cgsu");

    let schema_check = Command::new(bin)
        .args(["schema", "--check"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    assert!(
        schema_check.status.success(),
        "cgsu schema --check failed: {}",
        String::from_utf8_lossy(&schema_check.stderr)
    );

    let decl = Command::new(bin).arg("declaration").output().unwrap();
    assert!(decl.status.success());
    let decl_json: Value = serde_json::from_slice(&decl.stdout).unwrap();
    assert_eq!(decl_json["letter"], "u");
    assert_eq!(decl_json["kinds"][0]["kind"], "demo.film");
    assert_eq!(decl_json["kinds"][0]["rough"], true);

    let work = dir("missing-engine-cli");
    let dummy_bin = work.join("dummy-part");
    let kinds_decl: Vec<KindDecl> = brief::CONTRACT_PART_KINDS
        .iter()
        .map(|kind| KindDecl {
            kind: (*kind).to_owned(),
            brief: json!({ "type": "object" }),
            styles: Styles::none(),
            presets: BTreeMap::new(),
            determinism: Determinism::Repeatable,
            needs: Vec::new(),
            marks: Vec::new(),
            rough: true,
        })
        .collect();
    let decl_payload = serde_json::to_string(&Declaration {
        contract: cgs::CONTRACT,
        letter: "p".to_owned(),
        version: "0.1.0".to_owned(),
        kinds: kinds_decl,
        checks: Vec::new(),
    })
    .unwrap();
    std::fs::write(
        &dummy_bin,
        format!(
            "#!/bin/sh\ncase \"$1\" in\n  declaration) printf '%s\\n' '{}' ;;\n  *) exit 0 ;;\nesac\n",
            decl_payload.replace('\'', "'\\''")
        ),
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(&dummy_bin).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&dummy_bin, perms).unwrap();
    }
    let routes = work.join("routes.json");
    let part_store = work.join("part-store");
    std::fs::create_dir_all(&part_store).unwrap();
    let route_entries: Vec<Value> = brief::CONTRACT_PART_KINDS
        .iter()
        .map(|kind| json!({ "kind": kind, "program": dummy_bin, "store": part_store }))
        .collect();
    std::fs::write(&routes, serde_json::to_vec(&route_entries).unwrap()).unwrap();
    let store = work.join("store");
    let first_order =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("orders/01-rough-terminal-todo.json");
    let run = Command::new(bin)
        .env(
            "CGSU_TOOL_HYPERFRAMES",
            env!("CARGO_BIN_EXE_cgsu-hyperframes"),
        )
        .env_remove("CGSU_ENGINE")
        .env_remove("CGSM_ENGINE")
        .args([
            "run",
            "--order",
            first_order.to_str().unwrap(),
            "--store",
            store.to_str().unwrap(),
            "--door",
            repository("tests/it/fixtures/bundle.json")
                .to_str()
                .unwrap(),
            "--routes",
            routes.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(
        run.status.code(),
        Some(1),
        "expected exit 1 without CGSU_ENGINE, got {:?}\nstdout: {}\nstderr: {}",
        run.status.code(),
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    assert!(
        combined.contains("unavailable") && combined.contains("CGSU_ENGINE"),
        "expected unavailable mentioning CGSU_ENGINE, got:\n{combined}"
    );
}
