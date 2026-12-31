//! Kitchen integration tests: `tools/` catalog conformance, `cgsu-hyperframes` CLI (`facts`
//! & `build`), and dispatching an invented second tool (`reelcraft`) with `order.tool` and
//! `order.tools` candidate comparison while `src/` knows zero tool names.

use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use cgs::cal::convention::agent::{Context, IdempotencyKey};
use cgs::cal::convention::envelope::{Actor, Cause};
use cgs::cal::convention::external::External;
use cgs::descriptions::Uses;
use cgs::kit::{Check, Env, Generator, Made, Make};
use cgs::noun::{Declaration, Order, OrderId};
use cgs::operation::{self, Chooser, PickDecision, PickRequest};
use cgs::sink::MemorySink;
use cgs::store::{FsStore, OrderState, Store};
use cgs::tools::{LocalTools, ToolBuilt, ToolCatalog, ToolFacts, ToolSpec};
use cgsu::generator::{Demo, MISTAKES_MD, TOOL_HYPERFRAMES_TOML, TOOLS_DEFAULT_TOML, USES_TOML};
use cgsu::render::{RenderPlan, RenderResult};
use serde_json::{Map, json};

use crate::common::{StaticDoor, brief, default_parts, demo, dir, test_film_cadence};

const REELCRAFT_TOML: &str = r#"
contract = 1
name = "reelcraft"
version = "0.2.0"
license = "MIT"
state = "ready"
needs = ["node"]
kinds = ["demo.film"]

[uses.further]

[uses.less_far]
"#;

#[test]
fn tools_catalog_conforms_and_demo_exposes_tools() {
    let demo = demo();
    let decl = demo.declaration();
    let catalog = demo
        .tools()
        .expect("tools() parses")
        .expect("Demo declares tools catalog");
    assert!(catalog.tools.contains_key("hyperframes"));

    let findings = ToolCatalog::validate_dir(Path::new("tools"), Some(&decl));
    assert!(findings.is_empty(), "tools/ findings: {findings:#?}");

    // `cgsu-hyperframes facts` answers ToolFacts matching tools/hyperframes/tool.toml name.
    let home = dir("tools-hf-home");
    let pkg = home.join("engine/node_modules/hyperframes");
    let browser = home.join("browser/chrome-headless-shell/linux-150.0/linux64");
    std::fs::create_dir_all(&pkg).unwrap();
    std::fs::create_dir_all(&browser).unwrap();
    std::fs::write(pkg.join("package.json"), r#"{"version":"0.10.78"}"#).unwrap();
    std::fs::write(browser.join("chrome-headless-shell"), b"stub").unwrap();

    let spec = ToolSpec::from_toml(TOOL_HYPERFRAMES_TOML, Some("hyperframes")).unwrap();
    let facts_out = Command::new(env!("CARGO_BIN_EXE_cgsu-hyperframes"))
        .env("CGSU_ENGINE", &home)
        .arg("facts")
        .output()
        .unwrap();
    assert!(facts_out.status.success());
    let facts: ToolFacts = serde_json::from_slice(&facts_out.stdout).unwrap();
    assert_eq!(facts.name, spec.name);
    assert!(!facts.version.trim().is_empty());
}

#[test]
fn demo_dispatches_named_tool_and_invented_second_tool_cleanly() {
    struct MultiToolDemo(Demo);
    impl Generator for MultiToolDemo {
        fn takes_files(&self) -> bool {
            true
        }
        fn declaration(&self) -> Declaration {
            self.0.declaration()
        }
        fn corrects_itself(&self) -> bool {
            false
        }
        fn uses(&self) -> cgs::Result<Option<Uses>> {
            Uses::from_toml(USES_TOML).map(Some)
        }
        fn tools(&self) -> cgs::Result<Option<ToolCatalog>> {
            ToolCatalog::from_texts(
                TOOLS_DEFAULT_TOML,
                &[
                    ("hyperframes", TOOL_HYPERFRAMES_TOML),
                    ("reelcraft", REELCRAFT_TOML),
                ],
            )
            .map(Some)
        }
        fn mistakes(&self) -> cgs::Result<Option<String>> {
            Ok(Some(MISTAKES_MD.to_owned()))
        }
        fn checks(&self) -> Vec<Box<dyn Check>> {
            self.0.checks()
        }
        fn assemble(&self, make: &Make<'_>) -> cgs::Result<Made> {
            self.0.assemble(make)
        }
    }

    let hf_calls = Arc::new(AtomicU32::new(0));
    let rc_calls = Arc::new(AtomicU32::new(0));
    let hf_c = hf_calls.clone();
    let rc_c = rc_calls.clone();

    let make_render = |calls: Arc<AtomicU32>, out_tag: &'static str| {
        move |plan_val: &serde_json::Value, work_dir: &Path| -> cgs::Result<ToolBuilt> {
            calls.fetch_add(1, Ordering::SeqCst);
            let plan: RenderPlan = serde_json::from_value(plan_val.clone()).unwrap();
            let out_dir = work_dir.join(out_tag);
            std::fs::create_dir_all(&out_dir).unwrap();
            test_film_cadence(
                &out_dir.join("silent.mp4"),
                plan.width,
                plan.height,
                plan.fps,
                plan.seconds,
                false,
                plan.cadence_step,
            );
            let result = RenderResult {
                page: Vec::new(),
                film: Some("silent.mp4".to_owned()),
                stills: Vec::new(),
                workers: Some(1),
            };
            Ok(ToolBuilt {
                result: serde_json::to_value(&result).unwrap(),
                out_dir,
            })
        }
    };

    let port = LocalTools::new()
        .register(
            "hyperframes",
            Ok(ToolFacts {
                name: "hyperframes".to_owned(),
                version: "0.1.0".to_owned(),
                extra: Map::new(),
            }),
            make_render(hf_c, "out-hf"),
        )
        .register(
            "reelcraft",
            Ok(ToolFacts {
                name: "reelcraft".to_owned(),
                version: "0.2.0".to_owned(),
                extra: Map::new(),
            }),
            make_render(rc_c, "out-rc"),
        );

    let base = dir("kitchen-multi-tool");
    let store = FsStore::new(base.join("store"));
    let sink = MemorySink::default();
    let door = StaticDoor(json!({
        "contract": 1,
        "query": { "kind": "demo.film" },
        "loading": { "piece": "cdsa", "commit": "1111111111111111111111111111111111111111" },
        "layers": [],
        "pieces": [],
        "rules": {},
        "provenance": {},
        "entries": {}
    }));
    let parts = default_parts(&base);
    let multi = MultiToolDemo(demo());

    // 1. Explicit `order.tool = "reelcraft"` dispatches directly to the invented second tool.
    let single_ord: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": "demo.film",
        "rough": true,
        "tool": "reelcraft",
        "brief": brief(json!({ "files": [] })),
        "requestedAt": "2027-01-04T09:00:00.000Z[Europe/Zurich]"
    }))
    .unwrap();
    let ctx1 = Context {
        actor: Actor::rule("cgs.u.test"),
        cause: Cause::Outside(External::new("test", "tool", "single").unwrap()),
        run: None,
        key: IdempotencyKey::new("test/single-tool").unwrap(),
    };
    let mut env1 = Env::new(&store, &sink, &door, ctx1);
    env1.parts = Some(&parts);
    env1.tools = Some(&port);
    let single_out = cgs::kit::run(&multi, &single_ord, &env1).unwrap();
    assert_eq!(single_out.state, OrderState::Made);
    assert_eq!(rc_calls.load(Ordering::SeqCst), 1);
    assert_eq!(hf_calls.load(Ordering::SeqCst), 0);
    let chain = store
        .chain_of(
            single_out.creations[0].creation,
            single_out.creations[0].version,
        )
        .unwrap()
        .unwrap();
    assert_eq!(
        chain.tool.as_ref().map(|t| t.name.as_str()),
        Some("reelcraft")
    );
    assert_eq!(
        chain.tool.as_ref().map(|t| t.version.as_str()),
        Some("0.2.0")
    );

    // 2. Comparing `tools: ["hyperframes", "reelcraft"]` produces two selectable candidates.
    let cmp_ord: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": "demo.film",
        "rough": true,
        "work": "compare-u-tools",
        "candidates": 2,
        "tools": ["hyperframes", "reelcraft"],
        "pick": "person",
        "brief": brief(json!({ "files": [] })),
        "requestedAt": "2027-01-04T09:01:00.000Z[Europe/Zurich]"
    }))
    .unwrap();
    let ctx2 = Context {
        actor: Actor::rule("cgs.u.test"),
        cause: Cause::Outside(External::new("test", "tools", "compare").unwrap()),
        run: None,
        key: IdempotencyKey::new("test/compare-tools").unwrap(),
    };
    let mut env2 = Env::new(&store, &sink, &door, ctx2);
    env2.parts = Some(&parts);
    env2.tools = Some(&port);
    let cmp_out = cgs::kit::run(&multi, &cmp_ord, &env2).unwrap();
    assert_eq!(
        cmp_out.state,
        OrderState::NeedsChoice,
        "{:?}",
        cmp_out.reasons
    );
    assert_eq!(hf_calls.load(Ordering::SeqCst), 1);
    assert_eq!(rc_calls.load(Ordering::SeqCst), 2);

    let offered = operation::offer(&store, "compare-u-tools").unwrap();
    assert_eq!(
        offered.candidates.len(),
        2,
        "expected 2 candidate tools offered"
    );
    let picked = operation::pick(
        &store,
        &sink,
        &Context {
            actor: Actor::rule("cgs.u.test"),
            cause: Cause::Outside(External::new("test", "pick", "compare-u-tools").unwrap()),
            run: None,
            key: IdempotencyKey::new("test/pick/compare-u-tools").unwrap(),
        },
        &PickRequest {
            target: "compare-u-tools".to_owned(),
            decision: PickDecision::Choose("b".to_owned()),
            note: Some("prefer reelcraft".to_owned()),
            chooser: Chooser::Person("ada".to_owned()),
        },
    )
    .unwrap();
    assert_eq!(picked.state, OrderState::Made);
    assert!(matches!(
        picked.tool.as_ref().map(|t| t.name.as_str()),
        Some("hyperframes" | "reelcraft")
    ));
}

#[test]
fn hyperframes_facts_and_symlink_guards() {
    use std::os::unix::fs::PermissionsExt as _;
    use std::os::unix::fs::symlink;

    let work = dir("hf-guards");
    let hf_bin = env!("CARGO_BIN_EXE_cgsu-hyperframes");

    // 1. Mismatched name in delegated engine `facts` must refuse as unavailable, not rewrite.
    let bad_name = work.join("bad-name.sh");
    std::fs::write(
        &bad_name,
        "#!/bin/sh\nprintf '{\"name\":\"reelcraft\",\"version\":\"1.0.0\"}\\n'\n",
    )
    .unwrap();
    let mut perms = std::fs::metadata(&bad_name).unwrap().permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(&bad_name, perms).unwrap();
    let out_name = std::process::Command::new(hf_bin)
        .env("CGSU_ENGINE", &bad_name)
        .arg("facts")
        .output()
        .unwrap();
    assert!(
        !out_name.status.success(),
        "expected refusal on mismatched delegated name, got: {}",
        String::from_utf8_lossy(&out_name.stdout)
    );

    // 2. Blank version in delegated engine `facts` must refuse as unavailable, not fabricate.
    let blank_ver = work.join("blank-ver.sh");
    std::fs::write(
        &blank_ver,
        "#!/bin/sh\nprintf '{\"name\":\"hyperframes\",\"version\":\"   \"}\\n'\n",
    )
    .unwrap();
    let mut perms2 = std::fs::metadata(&blank_ver).unwrap().permissions();
    perms2.set_mode(0o755);
    std::fs::set_permissions(&blank_ver, perms2).unwrap();
    let out_ver = std::process::Command::new(hf_bin)
        .env("CGSU_ENGINE", &blank_ver)
        .arg("facts")
        .output()
        .unwrap();
    assert!(
        !out_ver.status.success(),
        "expected refusal on blank delegated version, got: {}",
        String::from_utf8_lossy(&out_ver.stdout)
    );

    // 3. tool.toml needs must list executables, not package name "ffmpeg-headless"
    let catalog = ToolCatalog::from_texts(
        TOOLS_DEFAULT_TOML,
        &[("hyperframes", TOOL_HYPERFRAMES_TOML)],
    )
    .unwrap();
    let hf_spec = catalog.tools.get("hyperframes").unwrap();
    assert!(
        !hf_spec.needs.iter().any(|n| n == "ffmpeg-headless"),
        "tool.toml needs must be executables on PATH, got {:?}",
        hf_spec.needs
    );
    assert!(hf_spec.needs.iter().any(|n| n == "node"));
    assert!(hf_spec.needs.iter().any(|n| n == "ffmpeg"));
    assert!(hf_spec.needs.iter().any(|n| n == "ffprobe"));

    // 4. Dir-engine symlink guards: symlink plan, symlink scene_dir, symlink result.json
    let home = work.join("engine-home");
    let pkg = home.join("engine/node_modules/hyperframes");
    let hf_mod = home.join("engine/node_modules/.bin");
    let browser = home.join("browser/chrome-headless-shell/linux-150.0/linux64");
    std::fs::create_dir_all(&pkg).unwrap();
    std::fs::create_dir_all(&hf_mod).unwrap();
    std::fs::create_dir_all(&browser).unwrap();
    std::fs::write(pkg.join("package.json"), r#"{"version":"0.10.78"}"#).unwrap();
    std::fs::write(hf_mod.join("hyperframes"), b"#!/bin/sh\nexit 0\n").unwrap();
    std::fs::write(browser.join("chrome-headless-shell"), b"stub").unwrap();

    let real_scene = work.join("real-scene");
    std::fs::create_dir_all(&real_scene).unwrap();
    std::fs::write(
        real_scene.join("index.html"),
        "<html><body><div id=\"film\"></div></body></html>",
    )
    .unwrap();
    let plan_file = work.join("plan.json");
    let out_dir = work.join("out");
    std::fs::create_dir_all(&out_dir).unwrap();
    let victim = work.join("victim.txt");
    std::fs::write(&victim, "KEEP_ME").unwrap();

    // 4a. Symlink at scene_dir
    let link_scene = work.join("link-scene");
    symlink(&real_scene, &link_scene).unwrap();
    std::fs::write(
        &plan_file,
        serde_json::to_vec(&json!({
            "sceneDir": link_scene,
            "width": 320,
            "height": 180,
            "fps": 30,
            "seconds": 1.0,
            "cadenceStep": 1,
            "quality": "draft",
            "stillsAt": []
        }))
        .unwrap(),
    )
    .unwrap();
    let res_scene = std::process::Command::new(hf_bin)
        .env("CGSU_ENGINE", &home)
        .env("CGSU_SANDBOX", "none")
        .args([
            "build",
            "--plan",
            plan_file.to_str().unwrap(),
            "--out",
            out_dir.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        !res_scene.status.success(),
        "cgsu-hyperframes must refuse symlink sceneDir"
    );

    // 4b. Symlink at plan_path
    let link_plan = work.join("link-plan.json");
    symlink(&plan_file, &link_plan).unwrap();
    let res_plan = std::process::Command::new(hf_bin)
        .env("CGSU_ENGINE", &home)
        .env("CGSU_SANDBOX", "none")
        .args([
            "build",
            "--plan",
            link_plan.to_str().unwrap(),
            "--out",
            out_dir.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        !res_plan.status.success(),
        "cgsu-hyperframes must refuse symlink plan path"
    );

    // 4c. cage::copy_out refuses symlink destination without truncating target
    let src_dir = work.join("src-copy");
    std::fs::create_dir_all(&src_dir).unwrap();
    std::fs::write(src_dir.join("silent.mp4"), b"OVERWRITE").unwrap();
    let link_dst = out_dir.join("silent.mp4");
    symlink(&victim, &link_dst).unwrap();
    let err_copy = cgsu::cage::copy_out(&src_dir, Path::new("silent.mp4"), &link_dst).unwrap_err();
    assert!(!err_copy.reason.is_empty());
    assert_eq!(std::fs::read_to_string(&victim).unwrap(), "KEEP_ME");

    // 4d. Delegated executable engine must still refuse symlink plan and symlink out_dir upfront.
    let del_engine = work.join("del-engine.sh");
    let del_marker = work.join("del-ran");
    std::fs::write(
        &del_engine,
        format!("#!/bin/sh\ntouch '{}'\n", del_marker.display()),
    )
    .unwrap();
    let mut del_perms = std::fs::metadata(&del_engine).unwrap().permissions();
    del_perms.set_mode(0o755);
    std::fs::set_permissions(&del_engine, del_perms).unwrap();
    let link_out = work.join("link-out");
    let real_out = work.join("real-out");
    std::fs::create_dir_all(&real_out).unwrap();
    symlink(&real_out, &link_out).unwrap();
    let del_plan_res = std::process::Command::new(hf_bin)
        .env("CGSU_ENGINE", &del_engine)
        .args([
            "build",
            "--plan",
            link_plan.to_str().unwrap(),
            "--out",
            out_dir.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        !del_plan_res.status.success(),
        "delegated engine must refuse symlink --plan"
    );
    let del_out_res = std::process::Command::new(hf_bin)
        .env("CGSU_ENGINE", &del_engine)
        .args([
            "build",
            "--plan",
            plan_file.to_str().unwrap(),
            "--out",
            link_out.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        !del_out_res.status.success(),
        "delegated engine must refuse symlink --out"
    );
    assert!(
        !del_marker.exists(),
        "delegated executable must not even start when --plan or --out is a symlink"
    );
}

#[test]
fn hyperframes_keeps_parent_process_group_on_delegate() {
    use std::os::unix::fs::PermissionsExt as _;
    use std::os::unix::process::CommandExt as _;

    let work = dir("hf-pgid");
    let pid_file = work.join("child.pid");
    let del = work.join("delegate.sh");
    // Delegated binary records its PGID (via `/proc/self/stat`) and sleeps 30s.
    std::fs::write(
        &del,
        format!(
            "#!/bin/sh\ncut -d' ' -f5 /proc/self/stat > '{}'\nexec sleep 30\n",
            pid_file.display()
        ),
    )
    .unwrap();
    let mut perms = std::fs::metadata(&del).unwrap().permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(&del, perms).unwrap();

    let hf_bin = env!("CARGO_BIN_EXE_cgsu-hyperframes");
    let mut cmd = Command::new(hf_bin);
    cmd.env("CGSU_ENGINE", &del).arg("facts").process_group(0);
    let mut child = cmd.spawn().unwrap();
    let parent_pgid = child.id().to_string();

    for _ in 0..50 {
        if let Ok(s) = std::fs::read_to_string(&pid_file)
            && !s.trim().is_empty()
        {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let child_pgid = std::fs::read_to_string(&pid_file).unwrap_or_default();
    if let Some(pgid) = i32::try_from(child.id())
        .ok()
        .and_then(rustix::process::Pid::from_raw)
    {
        let _ = rustix::process::kill_process_group(pgid, rustix::process::Signal::KILL);
    }
    let _ = child.kill();
    let _ = child.wait();
    assert_eq!(
        child_pgid.trim(),
        parent_pgid,
        "delegated child must share cgsu-hyperframes process group so CliTools kill stops it"
    );
}

#[test]
fn commands_stills_nested_and_symlink_safe() {
    use std::os::unix::fs::symlink;

    let work = dir("cmd-stills");
    let bpath = work.join("brief.json");
    std::fs::write(
        &bpath,
        serde_json::to_vec(&brief(json!({
            "files": [],
            "steps": [{ "id": "hi", "do": "type", "text": "echo hi", "expect": "hi" }],
            "say": { "hi": { "en": "Say hi." } }
        })))
        .unwrap(),
    )
    .unwrap();
    let sess = cgsu::timing::rough_session(
        &cgsu::brief::Brief::from_map(&brief(json!({
            "files": [],
            "steps": [{ "id": "hi", "do": "type", "text": "echo hi", "expect": "hi" }],
            "say": { "hi": { "en": "Say hi." } }
        })))
        .unwrap(),
    );
    let spath = work.join("session.json");
    std::fs::write(&spath, sess.to_json().unwrap()).unwrap();

    struct NestedStillTool;
    impl cgs::tools::ToolsPort for NestedStillTool {
        fn facts_raw(&self, name: &str, _spec: Option<&ToolSpec>) -> cgsu::Result<ToolFacts> {
            Ok(ToolFacts {
                name: name.to_owned(),
                version: "0.1.0".to_owned(),
                extra: Map::new(),
            })
        }
        fn build_raw(
            &self,
            _name: &str,
            _spec: Option<&ToolSpec>,
            _plan: &serde_json::Value,
            out_dir: &Path,
            _stop: Option<&std::sync::atomic::AtomicBool>,
        ) -> cgsu::Result<ToolBuilt> {
            std::fs::create_dir_all(out_dir.join("frames")).unwrap();
            std::fs::write(out_dir.join("frames/at-0s.png"), b"PNG").unwrap();
            std::fs::write(
                out_dir.join("result.json"),
                serde_json::to_vec(&RenderResult {
                    page: Vec::new(),
                    film: None,
                    stills: vec!["frames/at-0s.png".to_owned()],
                    workers: None,
                })
                .unwrap(),
            )
            .unwrap();
            Ok(ToolBuilt {
                out_dir: out_dir.to_path_buf(),
                result: serde_json::to_value(RenderResult {
                    page: Vec::new(),
                    film: None,
                    stills: vec!["frames/at-0s.png".to_owned()],
                    workers: None,
                })
                .unwrap(),
            })
        }
    }

    let out_nested = work.join("out-nested");
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let code = cgsu::commands::main_with_tools(
        &demo(),
        &NestedStillTool,
        &[
            "stills".to_owned(),
            bpath.to_string_lossy().into_owned(),
            "--session".to_owned(),
            spath.to_string_lossy().into_owned(),
            "--at".to_owned(),
            "0".to_owned(),
            "--out".to_owned(),
            out_nested.to_string_lossy().into_owned(),
        ],
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(
        code,
        0,
        "nested relative still path must succeed: {}",
        String::from_utf8_lossy(&stderr)
    );
    assert_eq!(
        std::fs::read(out_nested.join("frames/at-0s.png")).unwrap(),
        b"PNG"
    );

    // Symlink target under --out must be refused without overwriting outside file.
    let victim = work.join("victim.png");
    std::fs::write(&victim, b"SAFE").unwrap();
    let out_link = work.join("out-link");
    std::fs::create_dir_all(out_link.join("frames")).unwrap();
    symlink(&victim, out_link.join("frames/at-0s.png")).unwrap();
    let code_link = cgsu::commands::main_with_tools(
        &demo(),
        &NestedStillTool,
        &[
            "stills".to_owned(),
            bpath.to_string_lossy().into_owned(),
            "--session".to_owned(),
            spath.to_string_lossy().into_owned(),
            "--at".to_owned(),
            "0".to_owned(),
            "--out".to_owned(),
            out_link.to_string_lossy().into_owned(),
        ],
        &mut Vec::new(),
        &mut Vec::new(),
    );
    assert_ne!(code_link, 0, "stills must refuse symlink destination");
    assert_eq!(std::fs::read(&victim).unwrap(), b"SAFE");
}
