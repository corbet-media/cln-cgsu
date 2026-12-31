//! Records a web page: the caged headless browser driven by `recorder/web.mjs` over loopback.

use std::path::PathBuf;
use std::time::Duration;

use serde::Deserialize;
use serde_json::json;

use crate::brief::{Step, Web};
use crate::cage::{self, RecordingCage};
use crate::session::{Recording, Session, WebStep};
use crate::{Refusal, Result};
use cgs::process::{self, TempDir};

const DRIVER: &str = include_str!("../recorder/web.mjs");
const LIMIT: Duration = Duration::from_secs(5 * 60);
const OUT: &str = ".cgsu-recording.json";

#[derive(Deserialize)]
struct Recorded {
    steps: Vec<WebStep>,
}

fn browser(engine: &std::path::Path) -> Result<PathBuf> {
    let root = engine.join("browser/chrome-headless-shell");
    let children = |dir: &std::path::Path| {
        let mut all: Vec<PathBuf> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .collect();
        all.sort();
        all
    };
    children(&root)
        .iter()
        .flat_map(|build| children(build))
        .map(|dir| dir.join("chrome-headless-shell"))
        .find(|p| p.is_file())
        .and_then(|p| p.strip_prefix(engine).ok().map(PathBuf::from))
        .ok_or_else(|| {
            Refusal::unavailable(format!("no headless browser under {}", root.display()))
        })
}

pub fn record(
    cage: &RecordingCage,
    web: &Web,
    files: &[(String, Vec<u8>)],
    steps: &[Step],
) -> Result<Session> {
    let runtime = cage
        .web_runtime
        .as_ref()
        .ok_or_else(|| {
            Refusal::unavailable(
                "live web recording requires a headless browser runtime (`webRuntime` from the active tool or `CGSU_WEB_RUNTIME`)",
            )
        })?
        .canonicalize()
        .map_err(|e| Refusal::unavailable(format!("web runtime: {e}")))?;
    let engine_path = cage.runtime_path(&runtime);
    let chrome = engine_path.join(browser(&runtime)?);
    let work = TempDir::outside_home("web")?;
    cage::prepare(work.path(), files)?;
    let home_path = cage.home_path(work.path());
    let job = json!({
        "engine": engine_path,
        "chrome": chrome,
        "home": home_path,
        "out": home_path.join(OUT),
        "address": web.address,
        "width": web.width,
        "height": web.height,
        "steps": steps,
    });
    let outside = work.path().join("outside");
    let io = |e: std::io::Error| Refusal::unavailable(format!("preparing the recording: {e}"));
    std::fs::write(outside.join("web.mjs"), DRIVER).map_err(io)?;
    std::fs::write(outside.join("job.json"), job.to_string()).map_err(io)?;
    let node = cage::find("node")?;
    let node = node.to_string_lossy();
    let script = cage.outside_path(work.path(), "web.mjs");
    let script = script.to_string_lossy();
    let job_path = cage.outside_path(work.path(), "job.json");
    let job_path = job_path.to_string_lossy();
    let mut command = cage.command(
        work.path(),
        Some(&runtime),
        None,
        &[],
        &[&node, &script, &job_path],
    )?;
    let output = process::run(&mut command, LIMIT)?;
    let recorded = if output.status.success() {
        cage::read_below(&work.path().join("home"), std::path::Path::new(OUT))?
    } else {
        return Err(Refusal::unavailable(format!(
            "the browser recording failed:\n{}",
            output.tail()
        )));
    };
    let recorded: Recorded = serde_json::from_slice(&recorded)
        .map_err(|e| Refusal::unavailable(format!("the browser recording: {e}")))?;
    Ok(Session {
        recording: Recording::Web {
            steps: recorded.steps,
        },
    })
}
