//! Stand-in engine, stand-in contract parts (`text.script`, `audio.voiceover`,
//! `graphic.markup`, `sound.effect`), input file maker, and test `World`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

use cgs::cal::convention::agent::{Context, IdempotencyKey};
use cgs::cal::convention::envelope::{Actor, Cause};
use cgs::cal::convention::external::External;
use cgs::descriptions::EntryView;
use cgs::door::{Bundle, Door, EntryState, FileDoor, Query, ResolvedField};
use cgs::kit::{self, Check, Env, Generator, Made, MadeCaption, MadeOutput, Make, Outcome};
use cgs::noun::{
    By, Declaration, Determinism, Digest, KindDecl, Mark, MarkDecl, MarkKind, MarkPosition, Order,
    OrderId, Pixels, Rights, Styles,
};
use cgs::parts::{LocalParts, Parts};
use cgs::reason::ReasonCode;
use cgs::sink::MemorySink;
use cgs::store::{FsStore, Store, VersionQuery};
use cgs::tools::{LocalTools, ToolBuilt, ToolFacts};
use cgsu::Result;
use cgsu::cage::RecordingCage;
use cgsu::generator::Demo;
use cgsu::render::{Problem, RenderPlan, RenderResult};
use serde_json::{Map, Value, json};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Fault {
    #[default]
    None,
    PageProblem,
    WrongSize,
    Short,
    Empty,
    CannotDraw,
}

pub fn ffmpeg(args: &[&str]) {
    let status = Command::new("ffmpeg")
        .args(["-hide_banner", "-nostdin", "-y", "-v", "error"])
        .args(args)
        .status()
        .expect("ffmpeg runs");
    assert!(status.success(), "ffmpeg {args:?}");
}

/// Probes once whether this machine allows `bwrap` user namespaces.
pub fn bwrap_cage() -> std::result::Result<(), &'static str> {
    static RESULT: OnceLock<std::result::Result<(), String>> = OnceLock::new();
    RESULT
        .get_or_init(|| {
            let true_bin = cgsu::cage::helper("true").map_err(|r| r.reason)?;
            let work = cgs::process::TempDir::outside_home("bwrap-probe").map_err(|r| r.reason)?;
            cgsu::cage::Cage::new(work.path(), true)
                .checked(
                    &true_bin.to_string_lossy(),
                    &[],
                    std::time::Duration::from_secs(10),
                )
                .map(|_| ())
                .map_err(|r| r.reason)
        })
        .as_ref()
        .map(|_| ())
        .map_err(String::as_str)
}

/// Probes once whether this machine allows `unshare` + `csandbox` for [`RecordingCage`].
pub fn recording_cage_probe() -> std::result::Result<(), &'static str> {
    static RESULT: OnceLock<std::result::Result<(), String>> = OnceLock::new();
    RESULT
        .get_or_init(|| {
            let work = cgs::process::TempDir::outside_home("rec-probe").map_err(|r| r.reason)?;
            cgsu::cage::prepare(work.path(), &[]).map_err(|r| r.reason)?;
            let cage = RecordingCage::new(true, None);
            let mut cmd = cage
                .command(work.path(), None, None, &[], &["true"])
                .map_err(|r| r.reason)?;
            cgs::process::checked(&mut cmd, std::time::Duration::from_secs(10))
                .map(|_| ())
                .map_err(|r| r.reason)
        })
        .as_ref()
        .map(|_| ())
        .map_err(String::as_str)
}

pub fn bwrap_sandbox() -> bool {
    bwrap_cage().is_ok()
}

pub fn recording_cage() -> RecordingCage {
    let runtime = std::env::var_os("CGSU_ENGINE")
        .or_else(|| std::env::var_os("CGSM_ENGINE"))
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    RecordingCage::new(recording_cage_probe().is_ok(), runtime)
}

pub fn demo() -> Demo {
    Demo::new(recording_cage()).with_sandbox(bwrap_sandbox())
}

pub fn test_film_cadence(
    out: &Path,
    width: u32,
    height: u32,
    fps: u32,
    seconds: f64,
    empty: bool,
    cadence_step: u32,
) {
    let source = format!(
        "testsrc2=size={}x{}:rate={}:duration={seconds}",
        width, height, fps
    );
    let mut filters = Vec::new();
    if cadence_step > 1 {
        filters.push(format!("fps={fps}/{cadence_step},fps={fps}"));
    }
    if empty {
        filters.push("drawbox=c=red:t=fill:enable='between(t,0.2,1.0)'".to_owned());
    }
    filters.push(
        "setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709,format=yuv420p"
            .to_owned(),
    );
    let filter = filters.join(",");
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        &source,
        "-vf",
        &filter,
        "-c:v",
        "libx264",
        "-preset",
        "ultrafast",
        "-color_primaries",
        "bt709",
        "-color_trc",
        "bt709",
        "-colorspace",
        "bt709",
        "-threads",
        "1",
        "-fflags",
        "+bitexact",
        "-flags:v",
        "+bitexact",
        out.to_str().unwrap(),
    ]);
}

pub fn stand_in_tools(fault: Fault) -> LocalTools {
    LocalTools::new().register(
        "hyperframes",
        Ok(ToolFacts {
            name: "hyperframes".to_owned(),
            version: "1".to_owned(),
            extra: Map::from_iter([
                ("browser".to_owned(), json!("none")),
                ("raster".to_owned(), json!("cpu")),
                ("sandbox".to_owned(), json!("none")),
                ("workers".to_owned(), json!(1)),
            ]),
        }),
        move |plan_val: &Value, work_dir: &Path| {
            if fault == Fault::CannotDraw {
                return Err(cgsu::Refusal::unavailable("the stand-in cannot draw"));
            }
            let plan: RenderPlan = serde_json::from_value(plan_val.clone()).unwrap();
            let out_dir = work_dir.join("out");
            std::fs::create_dir_all(&out_dir).unwrap();
            let page = if fault == Fault::PageProblem {
                vec![Problem {
                    area: "contrast".to_owned(),
                    code: "contrast_low".to_owned(),
                    message: "hard to read".to_owned(),
                    selector: Some("#say".to_owned()),
                    second: Some(0.5),
                }]
            } else {
                Vec::new()
            };
            if !plan.stills_at.is_empty() {
                let mut stills = Vec::with_capacity(plan.stills_at.len());
                for t in &plan.stills_at {
                    let name = format!("at-{t}s.png");
                    let path = out_dir.join(&name);
                    let source = format!("testsrc2=size={}x{}", plan.width, plan.height);
                    ffmpeg(&[
                        "-f",
                        "lavfi",
                        "-i",
                        &source,
                        "-frames:v",
                        "1",
                        path.to_str().unwrap(),
                    ]);
                    stills.push(name);
                }
                let result = RenderResult {
                    page,
                    film: None,
                    stills,
                    workers: Some(1),
                };
                return Ok(ToolBuilt {
                    result: serde_json::to_value(&result).unwrap(),
                    out_dir,
                });
            }
            let mut seconds = plan.span.map_or(plan.seconds, |(from, to)| to - from);
            if fault == Fault::Short {
                seconds /= 2.0;
            }
            let width = if fault == Fault::WrongSize {
                plan.width / 2
            } else {
                plan.width
            };
            test_film_cadence(
                &out_dir.join("silent.mp4"),
                width,
                plan.height,
                plan.fps,
                seconds,
                fault == Fault::Empty,
                plan.cadence_step,
            );
            let result = RenderResult {
                page,
                film: Some("silent.mp4".to_owned()),
                stills: Vec::new(),
                workers: Some(1),
            };
            Ok(ToolBuilt {
                result: serde_json::to_value(&result).unwrap(),
                out_dir,
            })
        },
    )
}

struct Files;

impl Generator for Files {
    fn declaration(&self) -> Declaration {
        Declaration {
            contract: cgs::CONTRACT,
            letter: "f".to_owned(),
            version: "0.1.0".to_owned(),
            kinds: vec![KindDecl {
                kind: "data.file".to_owned(),
                brief: json!({ "type": "object" }),
                styles: Styles::none(),
                presets: BTreeMap::new(),
                determinism: Determinism::Repeatable,
                needs: Vec::new(),
                marks: Vec::new(),
                rough: false,
            }],
            checks: Vec::new(),
        }
    }

    fn corrects_itself(&self) -> bool {
        false
    }

    fn assemble(&self, make: &Make<'_>) -> Result<Made> {
        let text = make.order.brief["text"].as_str().unwrap();
        Ok(Made {
            outputs: vec![MadeOutput {
                role: "data".to_owned(),
                bytes: text.as_bytes().to_vec(),
                media_type: "text/plain".to_owned(),
                pixels: None,
                duration_ms: None,
            }],
            alt: BTreeMap::new(),
            captions: Vec::new(),
            language: None,
            rights: Rights {
                holder: "The test".to_owned(),
                license: "LicenseRef-Test".to_owned(),
                territories: vec!["001".to_owned()],
                audience: "general".to_owned(),
                third_party: Vec::new(),
            },
            people: Vec::new(),
            settings: Map::new(),
            prompt: None,
            seed: None,
            by: By::CODE,
            used_fields: BTreeMap::new(),
            not_followed: Vec::new(),
            adjustments: Vec::new(),
            check_results: Vec::new(),
            marks: Vec::new(),
        })
    }

    fn checks(&self) -> Vec<Box<dyn Check>> {
        Vec::new()
    }
}

pub struct DummyPart {
    pub kind: &'static str,
    pub letter: &'static str,
}

impl Generator for DummyPart {
    fn declaration(&self) -> Declaration {
        let marks = match self.kind {
            "text.script" => vec![MarkDecl::new("line", MarkKind::Time)],
            "audio.voiceover" => vec![MarkDecl::new("line", MarkKind::Time)],
            "graphic.markup" => vec![MarkDecl::new("done", MarkKind::Place)],
            "sound.effect" => vec![MarkDecl::new("hit", MarkKind::Time)],
            _ => Vec::new(),
        };
        Declaration {
            contract: cgs::CONTRACT,
            letter: self.letter.to_owned(),
            version: "0.1.0".to_owned(),
            kinds: vec![KindDecl {
                kind: self.kind.to_owned(),
                brief: json!({ "type": "object" }),
                styles: Styles::none(),
                presets: BTreeMap::new(),
                determinism: Determinism::Repeatable,
                needs: Vec::new(),
                marks,
                rough: true,
            }],
            checks: Vec::new(),
        }
    }

    fn corrects_itself(&self) -> bool {
        false
    }

    fn checks(&self) -> Vec<Box<dyn Check>> {
        Vec::new()
    }

    fn assemble(&self, make: &Make<'_>) -> Result<Made> {
        let (outputs, captions, marks, alt) = match self.kind {
            "text.script" => {
                let step = make
                    .order
                    .brief
                    .get("steps")
                    .and_then(|v| v.as_array())
                    .and_then(|a| a.first())
                    .and_then(|s| s.as_str())
                    .unwrap_or("build");
                let line = make
                    .order
                    .brief
                    .get("line")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Run cargo check to verify compilation.");
                let payload = json!({ "lines": [{ "step": step, "text": line }] });
                (
                    vec![MadeOutput {
                        role: "script".to_owned(),
                        bytes: serde_json::to_vec(&payload).unwrap(),
                        media_type: "application/json".to_owned(),
                        pixels: None,
                        duration_ms: None,
                    }],
                    Vec::new(),
                    vec![Mark {
                        id: "line".to_owned(),
                        kind: MarkKind::Time,
                        position: MarkPosition::Number(0),
                        length: Some(1500),
                        words: Some(line.to_owned()),
                    }],
                    BTreeMap::new(),
                )
            }
            "graphic.markup" => (
                vec![MadeOutput {
                    role: "svg".to_owned(),
                    bytes: br##"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="80"><rect width="120" height="80" fill="none" stroke="#e8a317" stroke-width="4"/></svg>"##.to_vec(),
                    media_type: "image/svg+xml".to_owned(),
                    pixels: Some(Pixels { width: 120, height: 80 }),
                    duration_ms: None,
                }],
                Vec::new(),
                vec![Mark {
                    id: "done".to_owned(),
                    kind: MarkKind::Place,
                    position: MarkPosition::Coords(vec![10, 10, 100, 60]),
                    length: None,
                    words: None,
                }],
                BTreeMap::from([("en".to_owned(), "Markup callout".to_owned())]),
            ),
            "sound.effect" | "audio.voiceover" => {
                let role = if self.kind == "audio.voiceover" {
                    "audio"
                } else {
                    "wav"
                };
                let freq = make
                    .order
                    .brief
                    .get("freq")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(440);
                let d = dir("dummy-wav");
                let p = d.join("part.wav");
                ffmpeg(&[
                    "-f",
                    "lavfi",
                    "-i",
                    &format!("sine=frequency={freq}:sample_rate=48000:duration=0.6"),
                    "-c:a",
                    "pcm_s16le",
                    "-fflags",
                    "+bitexact",
                    p.to_str().unwrap(),
                ]);
                let captions = if self.kind == "audio.voiceover" {
                    vec![MadeCaption {
                        language: "en".to_owned(),
                        bytes: b"WEBVTT\n\n00:00.100 --> 00:00.600\nVoiceover caption\n".to_vec(),
                    }]
                } else {
                    Vec::new()
                };
                let mark_id = if self.kind == "audio.voiceover" {
                    "line"
                } else {
                    "hit"
                };
                (
                    vec![MadeOutput {
                        role: role.to_owned(),
                        bytes: std::fs::read(&p).unwrap(),
                        media_type: "audio/wav".to_owned(),
                        pixels: None,
                        duration_ms: Some(600),
                    }],
                    captions,
                    vec![Mark {
                        id: mark_id.to_owned(),
                        kind: MarkKind::Time,
                        position: MarkPosition::Number(100),
                        length: Some(500),
                        words: None,
                    }],
                    BTreeMap::new(),
                )
            }
            _ => unreachable!(),
        };
        Ok(Made {
            outputs,
            alt,
            captions,
            language: make.order.language.clone(),
            rights: Rights {
                holder: "House".to_owned(),
                license: "CC-BY-4.0".to_owned(),
                territories: vec!["001".to_owned()],
                audience: "general".to_owned(),
                third_party: Vec::new(),
            },
            people: Vec::new(),
            settings: Map::new(),
            prompt: None,
            seed: None,
            by: By::CODE,
            used_fields: BTreeMap::new(),
            not_followed: Vec::new(),
            adjustments: Vec::new(),
            check_results: Vec::new(),
            marks,
        })
    }
}

pub fn default_parts(root: &Path) -> LocalParts {
    LocalParts::new()
        .register(
            "cgst",
            root.join("p-t-script"),
            DummyPart {
                kind: "text.script",
                letter: "t",
            },
        )
        .register(
            "cgsa",
            root.join("p-a-voice"),
            DummyPart {
                kind: "audio.voiceover",
                letter: "a",
            },
        )
        .register(
            "cgsg",
            root.join("p-g-markup"),
            DummyPart {
                kind: "graphic.markup",
                letter: "g",
            },
        )
        .register(
            "cgsz",
            root.join("p-z-sfx"),
            DummyPart {
                kind: "sound.effect",
                letter: "z",
            },
        )
}

pub fn dir(name: &str) -> PathBuf {
    static N: AtomicU32 = AtomicU32::new(0);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "{name}-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

pub fn repository(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(path)
}

pub fn program(path: &str) -> (String, Vec<u8>) {
    let bytes = std::fs::read(repository("tests/programs").join(path)).unwrap();
    (path.to_owned(), bytes)
}

pub fn brief(over: Value) -> Map<String, Value> {
    let mut brief = json!({
        "title": "greet",
        "alt": { "en": "A test film." },
        "width": 640,
        "height": 360,
        "fps": 30,
        "show": { "terminal": { "columns": 40, "rows": 10, "prompt": "$ " } },
        "files": ["bin/greet"],
        "steps": [
            { "id": "hello", "do": "type", "text": "greet hello Ada", "expect": "Hello, Ada." }
        ],
        "say": { "hello": { "en": "It greets by name.", "de": "Es gruesst beim Namen." } }
    });
    let map = brief.as_object_mut().unwrap();
    for (key, value) in over.as_object().unwrap() {
        map.insert(key.clone(), value.clone());
    }
    map.clone()
}

pub fn order(brief: Map<String, Value>, inputs: Value) -> Order {
    serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": "demo.film",
        "brief": brief,
        "inputs": inputs,
        "requestedAt": "2027-01-04T09:00:00.000Z[Europe/Zurich]"
    }))
    .unwrap()
}

pub struct World {
    pub store: FsStore,
    sink: MemorySink,
    door: FileDoor,
    parts_dir: PathBuf,
}

impl World {
    pub fn new(name: &str) -> World {
        World {
            store: FsStore::new(dir(name)),
            sink: MemorySink::default(),
            door: fixture_door(),
            parts_dir: dir(&format!("{name}-parts")),
        }
    }

    pub fn run_generator(&self, generator: &dyn Generator, order: &Order) -> Result<Outcome> {
        self.run_with_door_and_generator(generator, &self.door, order)
    }

    pub fn run_with_door(&self, door: &dyn Door, order: &Order) -> Result<Outcome> {
        self.run_with_door_and_generator(&demo(), door, order)
    }

    pub fn run_with_parts(
        &self,
        generator: &dyn Generator,
        parts: &dyn Parts,
        order: &Order,
    ) -> Result<Outcome> {
        let tools = stand_in_tools(Fault::None);
        self.run_with_tools_and_parts(generator, &tools, parts, order)
    }

    pub fn run_with_tools_and_parts(
        &self,
        generator: &dyn Generator,
        tools: &dyn cgs::tools::ToolsPort,
        parts: &dyn Parts,
        order: &Order,
    ) -> Result<Outcome> {
        let context = Context {
            actor: Actor::rule("cgs.u.test"),
            cause: Cause::Outside(External::new("test", "run", &order.order.to_string()).unwrap()),
            run: None,
            key: IdempotencyKey::new(&format!("test/{}", order.order)).unwrap(),
        };
        let mut env = Env::new(&self.store, &self.sink, &self.door, context);
        env.parts = Some(parts);
        env.tools = Some(tools);
        kit::run(generator, order, &env)
    }

    pub fn run_with_door_and_generator(
        &self,
        generator: &dyn Generator,
        door: &dyn Door,
        order: &Order,
    ) -> Result<Outcome> {
        self.run_with_door_tools_and_generator(generator, door, &stand_in_tools(Fault::None), order)
    }

    pub fn run_with_door_tools_and_generator(
        &self,
        generator: &dyn Generator,
        door: &dyn Door,
        tools: &dyn cgs::tools::ToolsPort,
        order: &Order,
    ) -> Result<Outcome> {
        let parts = default_parts(&self.parts_dir);
        let context = Context {
            actor: Actor::rule("cgs.u.test"),
            cause: Cause::Outside(External::new("test", "run", &order.order.to_string()).unwrap()),
            run: None,
            key: IdempotencyKey::new(&format!("test/{}", order.order)).unwrap(),
        };
        let mut env = Env::new(&self.store, &self.sink, door, context);
        env.parts = Some(&parts);
        env.tools = Some(tools);
        kit::run(generator, order, &env)
    }

    pub fn run_fault(&self, fault: Fault, order: &Order) -> Result<Outcome> {
        self.run_with_door_tools_and_generator(&demo(), &self.door, &stand_in_tools(fault), order)
    }

    pub fn run(&self, order: &Order) -> Result<Outcome> {
        self.run_fault(Fault::None, order)
    }

    pub fn input(&self, role: &str, text: &str) -> Value {
        let order: Order = serde_json::from_value(json!({
            "contract": 1,
            "order": OrderId::mint().unwrap(),
            "kind": "data.file",
            "brief": { "text": text },
            "requestedAt": "2027-01-04T09:00:00.000Z[Europe/Zurich]"
        }))
        .unwrap();
        let made = self.run_generator(&Files, &order).unwrap();
        let at = made.creations[0];
        json!({ "role": role, "creation": at.creation, "version": at.version })
    }

    pub fn greet(&self) -> Value {
        let (_, bytes) = program("bin/greet");
        self.input("file", std::str::from_utf8(&bytes).unwrap())
    }

    pub fn reasons(&self, order: &Order) -> Vec<(String, ReasonCode)> {
        let recipe = self.store.rounds(order.order).unwrap().unwrap();
        recipe.rounds[0]
            .verdict
            .reasons
            .iter()
            .map(|r| (r.check.clone(), r.code))
            .collect()
    }

    pub fn outputs(&self, outcome: &Outcome) -> Vec<(String, Vec<u8>)> {
        let at = outcome.creations[0];
        let info = self
            .store
            .info(at.creation, VersionQuery::Version(at.version))
            .unwrap();
        info.outputs
            .iter()
            .map(|o| {
                let bytes = self.store.read_blob(&o.descriptor.digest, 0, None).unwrap();
                (o.role.clone(), bytes)
            })
            .collect()
    }
}

pub struct StaticDoor(pub Value);

impl Door for StaticDoor {
    fn as_sync(&self) -> Option<&(dyn Door + Send + Sync)> {
        Some(self)
    }

    fn bundle(&self, _query: &Query) -> Result<Bundle> {
        Ok(with_fonts(&self.0))
    }
}

/// The answer saved with the test fonts and their files, as `cds door --files` would give it.
fn saved_door_file(answer: &Value) -> PathBuf {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let next = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("door-{}-{next}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let saved = dir.join("door.json");
    cgs_testfonts::save(&saved, answer, &[]).unwrap();
    saved
}

/// The saved answer of `tests/it/fixtures/bundle.json` with the test fonts, as a path for a
/// program that is told `--door`.
pub fn fixture_door_file() -> PathBuf {
    let answer = std::fs::read_to_string(repository("tests/it/fixtures/bundle.json")).unwrap();
    saved_door_file(&serde_json::from_str(&answer).unwrap())
}

pub fn fixture_door() -> FileDoor {
    FileDoor::new(fixture_door_file())
}

pub fn with_fonts(answer: &Value) -> Bundle {
    let query = Query {
        kind: "demo.film".to_owned(),
        style: None,
        preset: None,
        client: None,
        campaign: None,
        entries: Default::default(),
        files: true,
    };
    FileDoor::new(saved_door_file(answer))
        .bundle(&query)
        .unwrap()
}

pub fn entry_from_toml(piece: &str, _category: &str, name: &str, toml_text: &str) -> Value {
    let table: toml::Table = toml_text.parse().unwrap();
    let about = table.get("about").and_then(|v| v.as_str()).unwrap_or(name);
    let fields_tbl = table
        .get("fields")
        .and_then(|v| v.as_table())
        .cloned()
        .unwrap_or_default();
    let mut fields = Vec::new();
    for (fid, val) in fields_tbl {
        let jval = serde_json::to_value(val).unwrap();
        fields.push(json!({
            "id": fid,
            "value": jval,
            "level": name,
            "about": format!("field {fid}")
        }));
    }
    let digest = Digest::of(toml_text.as_bytes());
    json!({
        "piece": piece,
        "commit": "4444444444444444444444444444444444444444",
        "digest": digest.as_str(),
        "asked": name,
        "resolved": name,
        "about": about,
        "state": "draft",
        "fields": fields,
        "words": [],
        "examples": []
    })
}

pub fn entry_view_from_toml(piece: &str, category: &str, name: &str, toml_text: &str) -> EntryView {
    let table: toml::Table = toml_text.parse().unwrap();
    let about = table
        .get("about")
        .and_then(|v| v.as_str())
        .unwrap_or(name)
        .to_owned();
    let fields_tbl = table
        .get("fields")
        .and_then(|v| v.as_table())
        .cloned()
        .unwrap_or_default();
    let fields = fields_tbl
        .into_iter()
        .map(|(fid, val)| ResolvedField {
            id: fid.clone(),
            value: Some(serde_json::to_value(val).unwrap()),
            unit: None,
            category: None,
            level: name.to_owned(),
            about: format!("field {fid}"),
            value_about: None,
            example: None,
        })
        .collect();
    EntryView {
        category: category.to_owned(),
        piece: piece.to_owned(),
        commit: "4444444444444444444444444444444444444444".to_owned(),
        digest: Digest::of(toml_text.as_bytes()).to_string(),
        asked: name.to_owned(),
        resolved: name.to_owned(),
        about,
        state: EntryState::Draft,
        fallbacks: Vec::new(),
        fields,
        parts: Vec::new(),
        words: Vec::new(),
        examples: Vec::new(),
        references: BTreeMap::new(),
    }
}
