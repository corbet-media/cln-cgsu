//! The command line: `record`, `stills`, `film`, plus `run` and `declaration` via `cgs::cli`.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use cgs::kit::Generator;
use cgs::tools::{CliTools, ToolSpec, ToolsPort};
use serde_json::{Map, Value, json};

use crate::brief::{Brief, Show};
use crate::cage::Files;
use crate::generator::{Demo, KIND, record};
use crate::judge::judge;
use crate::render::{RenderPlan, RenderQuality, RenderResult};
use crate::session::{Recording, Session, TerminalStep};
use crate::style::ResolvedDemoStyle;
use crate::{Refusal, Result, scene, timing};
use cgs::process::TempDir;

const USAGE: &str = "usage:
  record <brief.json> --out <dir>
  stills <brief.json> --at <s,s,…> --out <dir> [--session <file>] [--language <tag>]
  film <brief.json> --out <file> [--session <file>] [--language <tag>] [--from <s> --to <s>]
  schema (--check | --write | demo.film)
  run --order <file> --store <dir> --door <cds binary or bundle.json> […]
  declaration
  info | read | list | find | parts | note | offer | pick | plan | send | approve | manifest | reasons | propose | conform
";

const DONE: u8 = 0;
const FOUND: u8 = 1;
const WRONG: u8 = 2;

enum Stop {
    Usage(String),
    Refused(Refusal),
}

impl From<Refusal> for Stop {
    fn from(r: Refusal) -> Stop {
        Stop::Refused(r)
    }
}

struct Args<'a> {
    brief: &'a str,
    flags: BTreeMap<&'a str, &'a str>,
}

impl<'a> Args<'a> {
    fn parse(args: &'a [String], known: &[&str]) -> std::result::Result<Self, Stop> {
        let mut brief = None;
        let mut flags = BTreeMap::new();
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            let Some(name) = arg.strip_prefix("--") else {
                if brief.replace(arg.as_str()).is_some() {
                    return Err(Stop::Usage("one brief".to_owned()));
                }
                continue;
            };
            let value = args
                .next()
                .filter(|_| known.contains(&name))
                .ok_or_else(|| Stop::Usage(format!("unknown option or no value: {arg}")))?;
            if flags.insert(name, value.as_str()).is_some() {
                return Err(Stop::Usage(format!("{arg} twice")));
            }
        }
        Ok(Args {
            brief: brief.ok_or_else(|| Stop::Usage("name the brief".to_owned()))?,
            flags,
        })
    }

    fn need(&self, name: &str) -> std::result::Result<&'a str, Stop> {
        self.flags
            .get(name)
            .copied()
            .ok_or_else(|| Stop::Usage(format!("--{name} is required")))
    }

    fn second(text: &str) -> std::result::Result<f64, Stop> {
        text.trim()
            .parse::<f64>()
            .ok()
            .filter(|t| t.is_finite() && *t >= 0.0)
            .ok_or_else(|| Stop::Usage(format!("{text:?}: a second")))
    }
}

fn read(path: &Path) -> Result<Vec<u8>> {
    std::fs::read(path).map_err(|e| Refusal::not_found(format!("{}: {e}", path.display())))
}

fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    cgs::below::write_path(path, bytes)
}

pub fn load(path: &Path) -> Result<(Brief, Files)> {
    let map: Map<String, Value> = serde_json::from_slice(&read(path)?)
        .map_err(|e| Refusal::invalid(format!("{}: {e}", path.display())))?;
    let brief = Brief::from_map(&map)?;
    let beside = path.parent().unwrap_or(Path::new("."));
    let files = brief
        .files
        .iter()
        .map(|name| {
            Ok((
                name.clone(),
                crate::cage::read_below(beside, Path::new(name))?,
            ))
        })
        .collect::<Result<Vec<_>>>()?;
    Ok((brief, files))
}

fn print(out: &mut dyn Write, value: &Value) -> Result<()> {
    let text = serde_json::to_string_pretty(value)
        .map_err(|e| Refusal::unavailable(format!("cannot write as JSON: {e}")))?;
    writeln!(out, "{text}").map_err(|e| Refusal::unavailable(e.to_string()))
}

fn held(brief: &Brief, session: &Session) -> Result<()> {
    let judged = judge(brief, session)?;
    if judged.ok() {
        Ok(())
    } else {
        Err(Refusal::invalid(judged.lines().join("; ")))
    }
}

fn default_tool_spec(demo: &Demo) -> Result<ToolSpec> {
    let catalog = demo
        .tools()?
        .ok_or_else(|| Refusal::unavailable("demo generator has no tools catalog"))?;
    let name = catalog
        .defaults
        .as_ref()
        .and_then(|d| d.kind.get(KIND))
        .map(|k| k.tool.as_str())
        .ok_or_else(|| Refusal::unavailable(format!("no default tool configured for {KIND:?}")))?;
    catalog
        .tools
        .get(name)
        .cloned()
        .ok_or_else(|| Refusal::unavailable(format!("default tool {name:?} missing from tools/")))
}

fn session(
    demo: &Demo,
    tools: &dyn ToolsPort,
    args: &Args<'_>,
    brief: &Brief,
    files: &[(String, Vec<u8>)],
) -> Result<Session> {
    let session = match args.flags.get("session") {
        Some(path) => Session::from_json(&read(Path::new(path))?)?,
        None => {
            let web_runtime =
                if matches!(brief.show, Show::Web(_)) && demo.cage.web_runtime.is_none() {
                    let spec = default_tool_spec(demo)?;
                    let facts = tools.facts_raw(&spec.name, Some(&spec))?;
                    facts
                        .extra
                        .get("webRuntime")
                        .and_then(Value::as_str)
                        .map(PathBuf::from)
                } else {
                    None
                };
            let cage = demo.cage.clone().with_web_runtime(web_runtime);
            record(&cage, brief, files)?
        }
    };
    held(brief, &session)?;
    Ok(session)
}

fn asciicast(columns: u16, rows: u16, start: &str, steps: &[TerminalStep]) -> String {
    let mut out = format!(
        "{}\n",
        json!({ "version": 2, "width": columns, "height": rows })
    );
    let mut push = |at_ms: u64, text: &str| {
        if !text.is_empty() {
            let seconds = (at_ms as f64 * 1000.0).round() / 1_000_000.0;
            out.push_str(&format!("{}\n", json!([seconds, "o", text])));
        }
    };
    push(0, start);
    let mut clock_ms: u64 = 0;
    for step in steps {
        for echo in &step.typed {
            clock_ms += 65;
            push(clock_ms, echo);
        }
        let mut step_end = 0_u64;
        for (at, text) in &step.output {
            let at = u64::from(*at);
            push(clock_ms + at, text);
            step_end = step_end.max(at);
        }
        clock_ms += step_end + 150;
    }
    out
}

fn record_command(
    demo: &Demo,
    tools: &dyn ToolsPort,
    args: &[String],
    out: &mut dyn Write,
) -> std::result::Result<u8, Stop> {
    let args = Args::parse(args, &["out"])?;
    let to = PathBuf::from(args.need("out")?);
    let (brief, files) = load(Path::new(args.brief))?;
    let session = session(demo, tools, &args, &brief, &files)?;
    cgs::below::ensure_dir(&to)?;
    cgs::below::write_file(&to, "session.json", &session.to_json()?)?;
    match (&session.recording, &brief.show) {
        (Recording::Terminal { start, steps }, Show::Terminal(t)) => {
            let mut text = format!("{}\n", json!(start));
            for step in steps {
                text.push_str(&format!("{}\n", json!(step)));
            }
            write(&to.join("steps.jsonl"), text.as_bytes())?;
            write(
                &to.join("session.cast"),
                asciicast(t.columns, t.rows, start, steps).as_bytes(),
            )?;
        }
        (Recording::Web { steps }, Show::Web(_)) => {
            let mut text = String::new();
            for (i, step) in steps.iter().enumerate() {
                text.push_str(&format!(
                    "{}\n",
                    json!({
                        "id": step.id,
                        "target": step.target,
                        "look": step.look,
                        "typed": step.typed.len(),
                        "waited": step.waited,
                    })
                ));
                let decode = |b64: &str| {
                    BASE64
                        .decode(b64)
                        .map_err(|e| Refusal::invalid(format!("picture of {}: {e}", step.id)))
                };
                if !step.before.is_empty() {
                    write(
                        &to.join(format!("{:02}-{}-before.png", i + 1, step.id)),
                        &decode(&step.before)?,
                    )?;
                }
                if !step.after.is_empty() {
                    write(
                        &to.join(format!("{:02}-{}-after.png", i + 1, step.id)),
                        &decode(&step.after)?,
                    )?;
                }
            }
            write(&to.join("steps.jsonl"), text.as_bytes())?;
        }
        _ => {}
    }
    print(out, &json!({ "session": to.join("session.json") }))?;
    Ok(DONE)
}

struct Staged {
    scene_dir: PathBuf,
    width: u32,
    height: u32,
    fps: u32,
    seconds: f64,
    cadence_step: u32,
    _dir: TempDir,
}

fn stage(demo: &Demo, tools: &dyn ToolsPort, args: &Args<'_>) -> Result<Staged> {
    let (brief, files) = load(Path::new(args.brief))?;
    let language = args.flags.get("language").copied();
    let session = session(demo, tools, args, &brief, &files)?;
    let style = ResolvedDemoStyle::neutral(false);
    let plan = timing::plan_with_style(&brief, &session, language, &BTreeMap::new(), &style)?;
    let dir = TempDir::outside_home("demo")?;
    let scene_dir = dir.path().join("scene");
    scene::materialize(
        &scene_dir,
        &brief,
        &plan,
        &session,
        &style.design_json(),
        &BTreeMap::new(),
        // These commands read no design, so there is no face to hand on.
        &cgs::faces::Fonts::default(),
    )?;
    Ok(Staged {
        scene_dir,
        width: plan.width,
        height: plan.height,
        fps: brief.fps,
        seconds: plan.seconds,
        cadence_step: style.motion.cadence_step_frames,
        _dir: dir,
    })
}

fn stills(
    demo: &Demo,
    tools: &dyn ToolsPort,
    args: &[String],
    out: &mut dyn Write,
) -> std::result::Result<u8, Stop> {
    let args = Args::parse(args, &["at", "out", "session", "language"])?;
    let at = args
        .need("at")?
        .split(',')
        .map(Args::second)
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let to = PathBuf::from(args.need("out")?);
    let staged = stage(demo, tools, &args)?;
    if let Some(&bad) = at.iter().find(|&&t| t >= staged.seconds) {
        return Err(Refusal::invalid(format!(
            "second {bad} is outside the {} s film",
            staged.seconds
        ))
        .into());
    }
    let spec = default_tool_spec(demo)?;
    let work = TempDir::outside_home("stills")?;
    let plan = RenderPlan {
        scene_dir: staged.scene_dir.clone(),
        width: staged.width,
        height: staged.height,
        fps: staged.fps,
        seconds: staged.seconds,
        cadence_step: staged.cadence_step,
        quality: RenderQuality::Draft,
        span: None,
        stills_at: at,
    };
    let built = tools.build_raw(
        &spec.name,
        Some(&spec),
        &serde_json::to_value(&plan).map_err(|e| Refusal::unavailable(e.to_string()))?,
        work.path(),
        None,
    )?;
    let result: RenderResult = built.parse_result()?;
    cgs::below::ensure_dir(&to)?;
    let mut files = Vec::with_capacity(result.stills.len());
    for rel in &result.stills {
        cgs::below::write_file(&to, rel, &built.read_file(rel)?)?;
        files.push(to.join(rel));
    }
    print(out, &json!({ "stills": files, "seconds": staged.seconds }))?;
    Ok(DONE)
}

fn film(
    demo: &Demo,
    tools: &dyn ToolsPort,
    args: &[String],
    out: &mut dyn Write,
) -> std::result::Result<u8, Stop> {
    let args = Args::parse(args, &["out", "session", "language", "from", "to"])?;
    let to = PathBuf::from(args.need("out")?);
    let span = match (args.flags.get("from"), args.flags.get("to")) {
        (None, None) => None,
        (Some(from), Some(end)) => Some((Args::second(from)?, Args::second(end)?)),
        _ => return Err(Stop::Usage("--from and --to, both or neither".to_owned())),
    };
    let staged = stage(demo, tools, &args)?;
    if let Some((from, end)) = span
        && (from >= end || end > staged.seconds)
    {
        return Err(Refusal::invalid(format!(
            "span {from}..{end} is outside the {} s film",
            staged.seconds
        ))
        .into());
    }
    if let Some(parent) = to.parent().filter(|p| !p.as_os_str().is_empty()) {
        cgs::below::ensure_dir(parent)?;
    }
    let spec = default_tool_spec(demo)?;
    let work = TempDir::outside_home("film")?;
    let plan = RenderPlan {
        scene_dir: staged.scene_dir.clone(),
        width: staged.width,
        height: staged.height,
        fps: staged.fps,
        seconds: staged.seconds,
        cadence_step: staged.cadence_step,
        quality: RenderQuality::Draft,
        span,
        stills_at: Vec::new(),
    };
    let built = tools.build_raw(
        &spec.name,
        Some(&spec),
        &serde_json::to_value(&plan).map_err(|e| Refusal::unavailable(e.to_string()))?,
        work.path(),
        None,
    )?;
    let result: RenderResult = built.parse_result()?;
    let rel = result
        .film
        .as_deref()
        .ok_or_else(|| Refusal::unavailable("tool produced no film output"))?;
    write(&to, &built.read_file(rel)?)?;
    print(out, &json!({ "film": to, "seconds": staged.seconds }))?;
    Ok(DONE)
}

pub fn main_with_tools(
    demo: &Demo,
    tools: &dyn ToolsPort,
    args: &[String],
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    let result = match args.split_first() {
        Some((command, rest)) => match command.as_str() {
            "record" => record_command(demo, tools, rest, out),
            "stills" => stills(demo, tools, rest, out),
            "film" => film(demo, tools, rest, out),
            c if cgs::cli::is_generator_command(c) => {
                return cgs::cli::run_generator(demo, args, out, err);
            }
            _ => Err(Stop::Usage(format!("unknown command {command:?}"))),
        },
        None => Err(Stop::Usage("no command".to_owned())),
    };
    match result {
        Ok(code) => code,
        Err(Stop::Usage(why)) => {
            let _ = write!(err, "{why}\n{USAGE}");
            WRONG
        }
        Err(Stop::Refused(refusal)) => {
            let _ = writeln!(
                err,
                "{}",
                serde_json::to_string(&refusal).unwrap_or_else(|_| refusal.to_string())
            );
            FOUND
        }
    }
}

pub fn main(demo: &Demo, args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    let tools = CliTools::new().with_letter("u");
    main_with_tools(demo, &tools, args, out, err)
}
