//! `cgsu-hyperframes`: scene check, snapshot, and silent MP4 render adapter for HyperFrames
//! (`facts` and `build --plan <plan.json> --out <dir>`).

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use cgs::tools::ToolFacts;
use cgsu::cage::{self, Cage};
use cgsu::process::{self, TempDir};
use cgsu::render::{Problem, RenderPlan, RenderQuality, RenderResult};
use cgsu::{Refusal, Result};
use serde_json::{Value, json};

const TOOL_NAME: &str = "hyperframes";
const WORKERS: u32 = 3;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(refusal) => {
            if let Ok(json) = serde_json::to_string(&refusal) {
                eprintln!("{json}");
            } else {
                eprintln!("{refusal}");
            }
            ExitCode::FAILURE
        }
    }
}

fn engine_home_from_env() -> Option<PathBuf> {
    std::env::var_os("CGSU_ENGINE")
        .or_else(|| std::env::var_os("CGSM_ENGINE"))
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

fn resolve_engine_home() -> Result<PathBuf> {
    let home = engine_home_from_env().ok_or_else(|| {
        Refusal::unavailable(
            "CGSU_ENGINE (or CGSM_ENGINE) is not set: configure a scene/browser engine folder with engine/ and browser/",
        )
    })?;
    std::path::absolute(&home).map_err(|e| Refusal::unavailable(format!("CGSU_ENGINE: {e}")))
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

fn delegate_exe(exe: &Path, args: &[String]) -> Result<Vec<u8>> {
    let mut cmd = Command::new(exe);
    cmd.args(args);
    let out = process::run_in_group(&mut cmd)?;
    if !out.status.success() {
        return Err(Refusal::unavailable(format!(
            "{} failed ({}):\n{}",
            exe.display(),
            out.status,
            out.tail()
        )));
    }
    Ok(out.stdout)
}

fn run(args: &[String]) -> Result<()> {
    match args.first().map(String::as_str) {
        Some("facts") if args.len() == 1 => {
            let home = resolve_engine_home()?;
            if is_executable_file(&home) {
                let stdout = delegate_exe(&home, args)?;
                let facts: ToolFacts = serde_json::from_slice(&stdout).map_err(|e| {
                    Refusal::unavailable(format!("invalid facts JSON from {}: {e}", home.display()))
                })?;
                if facts.name != TOOL_NAME {
                    return Err(Refusal::unavailable(format!(
                        "{} reported tool name {:?}, expected {:?}",
                        home.display(),
                        facts.name,
                        TOOL_NAME
                    )));
                }
                if facts.version.trim().is_empty() {
                    return Err(Refusal::unavailable(format!(
                        "{} reported an empty version",
                        home.display()
                    )));
                }
                println!(
                    "{}",
                    serde_json::to_string_pretty(&facts)
                        .map_err(|e| Refusal::unavailable(e.to_string()))?
                );
                return Ok(());
            }
            let facts = dir_facts(&home)?;
            let json = serde_json::to_string_pretty(&facts)
                .map_err(|e| Refusal::unavailable(format!("cannot serialize facts: {e}")))?;
            println!("{json}");
            Ok(())
        }
        Some("build") => {
            let (plan_path, out_dir) = parse_build_args(&args[1..])?;
            let plan_bytes = cage::read_no_follow(&plan_path)?;
            cage::ensure_dir_no_follow(&out_dir)?;
            let home = resolve_engine_home()?;
            if is_executable_file(&home) {
                let _ = delegate_exe(
                    &home,
                    &[
                        "build".to_owned(),
                        "--plan".to_owned(),
                        plan_path.to_string_lossy().into_owned(),
                        "--out".to_owned(),
                        out_dir.to_string_lossy().into_owned(),
                    ],
                )?;
                return Ok(());
            }
            let plan: RenderPlan = serde_json::from_slice(&plan_bytes)
                .map_err(|e| Refusal::invalid(format!("invalid render plan JSON: {e}")))?;
            build_with_dir_engine(&home, &plan, &out_dir)
        }
        _ => Err(Refusal::invalid(
            "usage: cgsu-hyperframes <facts | build --plan <plan.json> --out <dir>>",
        )),
    }
}

fn parse_build_args(args: &[String]) -> Result<(PathBuf, PathBuf)> {
    let mut plan = None;
    let mut out = None;
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--plan" if i + 1 < args.len() => {
                plan = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--out" if i + 1 < args.len() => {
                out = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            other => {
                return Err(Refusal::invalid(format!(
                    "unknown cgsu-hyperframes argument {other:?}"
                )));
            }
        }
    }
    match (plan, out) {
        (Some(p), Some(o)) => Ok((p, o)),
        _ => Err(Refusal::invalid(
            "usage: cgsu-hyperframes build --plan <plan.json> --out <dir>",
        )),
    }
}

fn is_card() -> bool {
    std::env::var("CGSU_RASTER")
        .or_else(|_| std::env::var("CGSM_RASTER"))
        .is_ok_and(|v| v == "card")
}

fn program_rel(home: &Path) -> Result<PathBuf> {
    let rel = PathBuf::from("engine/node_modules/.bin/hyperframes");
    let full = home.join(&rel);
    if full.is_file() {
        Ok(rel)
    } else {
        Err(Refusal::unavailable(format!(
            "no hyperframes engine at {}",
            full.display()
        )))
    }
}

fn browser_rel(home: &Path) -> Result<(PathBuf, String)> {
    let root = home.join("browser/chrome-headless-shell");
    let entries = |dir: &Path| -> Vec<PathBuf> {
        let mut all: Vec<PathBuf> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .collect();
        all.sort();
        all
    };
    for build in entries(&root) {
        for dir in entries(&build) {
            let binary = dir.join("chrome-headless-shell");
            if binary.is_file() {
                let rel = binary
                    .strip_prefix(home)
                    .map_err(|e| Refusal::unavailable(format!("browser path: {e}")))?
                    .to_owned();
                let name = build.file_name().unwrap_or_default().to_string_lossy();
                let version = name.rsplit('-').next().unwrap_or_default().to_owned();
                return Ok((rel, version));
            }
        }
    }
    Err(Refusal::unavailable(format!(
        "no headless browser under {}",
        root.display()
    )))
}

fn dir_facts(home: &Path) -> Result<ToolFacts> {
    let package = home.join("engine/node_modules/hyperframes/package.json");
    let version = std::fs::read(&package)
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| v["version"].as_str().map(str::to_owned))
        .ok_or_else(|| Refusal::unavailable(format!("no version in {}", package.display())))?;
    let (_, browser_ver) = browser_rel(home)?;
    let sandbox = cage::sandbox_enabled();
    let card = is_card();
    let mut extra = BTreeMap::new();
    extra.insert(
        "browser".to_owned(),
        json!(format!("chrome-headless-shell {browser_ver}")),
    );
    extra.insert(
        "raster".to_owned(),
        json!(if card { "card" } else { "cpu" }),
    );
    extra.insert("sandbox".to_owned(), json!(cage::sandbox_label(sandbox)));
    extra.insert("workers".to_owned(), json!(WORKERS));
    extra.insert("webRuntime".to_owned(), json!(home));
    Ok(ToolFacts {
        name: TOOL_NAME.to_owned(),
        version,
        extra: extra.into_iter().collect(),
    })
}

fn call_hyperframes(
    home: &Path,
    sandbox: bool,
    card: bool,
    work: &Path,
    args: &[String],
) -> Result<process::Output> {
    let prog_rel = program_rel(home)?;
    let (browser_p, _) = browser_rel(home)?;
    let engine_root = if sandbox {
        PathBuf::from("/engine")
    } else {
        home.to_path_buf()
    };
    let program = engine_root.join(&prog_rel).to_string_lossy().into_owned();
    let browser = engine_root.join(&browser_p).to_string_lossy().into_owned();
    // Named by path: where ffmpeg stands on the PATH alone (an installed generator, NixOS), the cage would not find it.
    let ffmpeg = cage::helper("ffmpeg")?.to_string_lossy().into_owned();
    let ffprobe = cage::helper("ffprobe")?.to_string_lossy().into_owned();
    let mut cage = Cage::new(work, sandbox)
        .ro_bind(home, "/engine")
        .card(card)
        .need_proc(true)
        .env("HYPERFRAMES_NO_TELEMETRY", "1")
        .env("DO_NOT_TRACK", "1")
        .env("HYPERFRAMES_NO_UPDATE_CHECK", "1")
        .env("HYPERFRAMES_NO_OPTIONAL_INSTALL", "1")
        .env("HYPERFRAMES_SKIP_SKILLS", "1")
        .env("HYPERFRAMES_NO_WARM_CHECK", "1")
        .env("HYPERFRAMES_BROWSER_PATH", &browser)
        .env("PRODUCER_HEADLESS_SHELL_PATH", &browser)
        .env("HYPERFRAMES_FFMPEG_PATH", &ffmpeg)
        .env("HYPERFRAMES_FFPROBE_PATH", &ffprobe);
    if sandbox {
        cage = cage.env("HYPERFRAMES_CHROME_SANDBOX", "1");
    }
    cage.run_in_group(&program, args)
}

fn stage_scene(plan: &RenderPlan, sandbox: bool) -> Result<(TempDir, String)> {
    let work = TempDir::new("engine")?;
    let scene_dir = work.path().join("scene");
    let io = |e: std::io::Error| Refusal::unavailable(format!("staging the scene: {e}"));
    copy_dir(&plan.scene_dir, &scene_dir).map_err(io)?;
    let index = scene_dir.join("index.html");
    let html = std::fs::read_to_string(&index)
        .map_err(|e| Refusal::invalid(format!("index.html: {e}")))?;
    std::fs::write(&index, adapt_html(&html, plan)?).map_err(io)?;
    let guest_scene = Cage::new(work.path(), sandbox).work_path("scene");
    Ok((work, guest_scene))
}

fn adapt_html(html: &str, plan: &RenderPlan) -> Result<String> {
    let at = film_tag(html)
        .ok_or_else(|| Refusal::invalid("index.html: the film must be in `<div id=\"film\">`"))?;
    let attributes = format!(
        " data-composition-id=\"main\" data-start=\"0\" data-duration=\"{}\" data-width=\"{}\" data-height=\"{}\" data-fps=\"{}\" data-no-timeline",
        plan.seconds, plan.width, plan.height, plan.fps
    );
    let mut out = String::with_capacity(html.len() + 512);
    out.push_str(&html[..at]);
    out.push_str(&attributes);
    out.push_str(&html[at..]);
    let step = plan.cadence_step.max(1);
    let script = if step > 1 {
        format!(
            "<script>const __cgsuQuant = (t) => Math.floor(Math.floor(t * {} + 1e-6) / {step}) * {step} / {}; window.addEventListener(\"hf-seek\", (e) => window.film.seek(__cgsuQuant(e.detail.time))); window.film.seek(0);</script>\n",
            plan.fps, plan.fps
        )
    } else {
        "<script>window.addEventListener(\"hf-seek\", (e) => window.film.seek(e.detail.time)); window.film.seek(0);</script>\n".to_owned()
    };
    let end = out
        .to_ascii_lowercase()
        .rfind("</body>")
        .unwrap_or(out.len());
    out.insert_str(end, &script);
    Ok(out)
}

fn film_tag(html: &str) -> Option<usize> {
    let lower = html.to_ascii_lowercase();
    let mut from = 0;
    while let Some(found) = lower[from..].find("<div") {
        let start = from + found + "<div".len();
        let end = start + lower[start..].find('>')?;
        let tag = &html[start..end];
        if [" id=\"film\"", " id='film'", "\nid=\"film\""]
            .iter()
            .any(|id| tag.contains(id))
        {
            return Some(start);
        }
        from = start;
    }
    None
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    let from_meta = std::fs::symlink_metadata(from)?;
    if from_meta.file_type().is_symlink() || !from_meta.is_dir() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!(
                "{}: scene directory must be a real directory",
                from.display()
            ),
        ));
    }
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        let path = entry.path();
        let meta = std::fs::symlink_metadata(&path)?;
        let kind = meta.file_type();
        if kind.is_symlink() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("{}: symlink refused in scene directory", path.display()),
            ));
        } else if kind.is_dir() {
            copy_dir(&path, &target)?;
        } else if kind.is_file() {
            std::fs::copy(&path, target)?;
        } else {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!(
                    "{}: unsupported file kind in scene directory",
                    path.display()
                ),
            ));
        }
    }
    Ok(())
}

fn number(t: f64) -> String {
    format!("{}", (t * 1000.0).round() / 1000.0)
}

fn parse_problems(report: &Value) -> Vec<Problem> {
    let mut found = Vec::new();
    for area in [
        "lint", "runtime", "layout", "motion", "contrast", "craft", "audio",
    ] {
        for f in report[area]["findings"].as_array().into_iter().flatten() {
            if f["severity"] != "error" {
                continue;
            }
            let word = |name: &str| f[name].as_str().unwrap_or_default().to_owned();
            found.push(Problem {
                area: area.to_owned(),
                code: word("code"),
                message: word("message"),
                selector: f["selector"].as_str().map(str::to_owned),
                second: f["time"].as_f64(),
            });
        }
    }
    if found.is_empty() && report["ok"] != true {
        found.push(Problem {
            area: "engine".to_owned(),
            code: "not_ok".to_owned(),
            message: "the engine's check is not ok and names no error".to_owned(),
            selector: None,
            second: None,
        });
    }
    found
}

fn build_with_dir_engine(home: &Path, plan: &RenderPlan, out_dir: &Path) -> Result<()> {
    let sandbox = cage::sandbox_enabled();
    let card = is_card();
    let gpu_flag = if card {
        "--browser-gpu"
    } else {
        "--no-browser-gpu"
    }
    .to_owned();

    cage::ensure_dir_no_follow(out_dir)?;

    if !plan.stills_at.is_empty() {
        let (work, guest_scene) = stage_scene(plan, sandbox)?;
        let shots = work.path().join("stills");
        std::fs::create_dir(&shots)
            .map_err(|e| Refusal::unavailable(format!("{}: {e}", shots.display())))?;
        let guest_shots = Cage::new(work.path(), sandbox).work_path("stills");
        let seconds: Vec<String> = plan.stills_at.iter().map(|t| number(*t)).collect();
        let args = vec![
            "snapshot".to_owned(),
            guest_scene,
            "--at".to_owned(),
            seconds.join(","),
            "--no-end".to_owned(),
            "--keep".to_owned(),
            "-o".to_owned(),
            guest_shots,
            gpu_flag,
        ];
        let output = call_hyperframes(home, sandbox, card, work.path(), &args)?;
        if !output.status.success() {
            return Err(Refusal::unavailable(format!(
                "the engine's stills failed:\n{}",
                output.tail()
            )));
        }
        let mut stills = Vec::with_capacity(seconds.len());
        for s in &seconds {
            let name = format!("at-{s}s.png");
            cage::copy_out(
                work.path(),
                &Path::new("stills").join(&name),
                &out_dir.join(&name),
            )
            .map_err(|e| {
                Refusal::unavailable(format!(
                    "the engine wrote no usable {name}: {}\n{}",
                    e.reason,
                    output.tail()
                ))
            })?;
            stills.push(name);
        }
        let result = RenderResult {
            page: Vec::new(),
            film: None,
            stills,
            workers: Some(WORKERS),
        };
        let bytes =
            serde_json::to_vec_pretty(&result).map_err(|e| Refusal::unavailable(e.to_string()))?;
        cage::write_below_no_follow(out_dir, "result.json", &bytes)?;
        return Ok(());
    }

    let page_problems = {
        let (work, guest_scene) = stage_scene(plan, sandbox)?;
        let args = vec![
            "check".to_owned(),
            guest_scene,
            "--json".to_owned(),
            "--no-cache".to_owned(),
            gpu_flag.clone(),
        ];
        let output = call_hyperframes(home, sandbox, card, work.path(), &args)?;
        let said = String::from_utf8_lossy(&output.stdout);
        let report: Value = said
            .find('{')
            .and_then(|at| serde_json::from_str(said[at..].trim()).ok())
            .ok_or_else(|| {
                Refusal::unavailable(format!(
                    "the engine's check gave no report:\n{}",
                    output.tail()
                ))
            })?;
        parse_problems(&report)
    };

    let (work, guest_scene) = stage_scene(plan, sandbox)?;
    let guest_film = Cage::new(work.path(), sandbox).work_path("film.mp4");
    let mut args = vec![
        "render".to_owned(),
        guest_scene,
        "-o".to_owned(),
        guest_film,
        "--fps".to_owned(),
        plan.fps.to_string(),
        "--workers".to_owned(),
        WORKERS.to_string(),
        "--quality".to_owned(),
        match plan.quality {
            RenderQuality::Draft => "draft",
            RenderQuality::Delivery => "delivery",
        }
        .to_owned(),
        "--quiet".to_owned(),
        gpu_flag,
    ];
    if let Some((from, to)) = plan.span {
        args.extend([
            "--start".to_owned(),
            number(from),
            "--end".to_owned(),
            number(to),
        ]);
    }
    let output = call_hyperframes(home, sandbox, card, work.path(), &args)?;
    let film = if output.status.success() {
        let target = out_dir.join("silent.mp4");
        cage::copy_out(work.path(), Path::new("film.mp4"), &target).map_err(|e| {
            Refusal::unavailable(format!(
                "the engine wrote no usable film.mp4: {}\n{}",
                e.reason,
                output.tail()
            ))
        })?;
        Some("silent.mp4".to_owned())
    } else if page_problems.is_empty() {
        return Err(Refusal::unavailable(format!(
            "the engine's render failed:\n{}",
            output.tail()
        )));
    } else {
        None
    };

    let result = RenderResult {
        page: page_problems,
        film,
        stills: Vec::new(),
        workers: Some(WORKERS),
    };
    let bytes =
        serde_json::to_vec_pretty(&result).map_err(|e| Refusal::unavailable(e.to_string()))?;
    cage::write_below_no_follow(out_dir, "result.json", &bytes)?;
    Ok(())
}
