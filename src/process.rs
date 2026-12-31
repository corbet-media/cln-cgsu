//! Bounded child-process execution and temporary working directories.

use std::fs::{DirBuilder, File};
use std::io::Read;
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use crate::{Refusal, Result};

fn random_hex() -> Result<String> {
    let mut bytes = [0_u8; 16];
    let mut rng = File::open("/dev/urandom")
        .map_err(|e| Refusal::unavailable(format!("cannot open /dev/urandom: {e}")))?;
    rng.read_exact(&mut bytes)
        .map_err(|e| Refusal::unavailable(format!("cannot read /dev/urandom: {e}")))?;
    let mut out = String::with_capacity(32);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    Ok(out)
}

/// A fresh directory (mode 0700, random name) removed when dropped.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new(what: &str) -> Result<TempDir> {
        let mut base = std::env::temp_dir();
        if std::env::var_os("HOME").is_some_and(|home| base.starts_with(home)) {
            base = PathBuf::from("/tmp");
        }
        let dir = base.join(format!("cgsu-{what}-{}", random_hex()?));
        DirBuilder::new().mode(0o700).create(&dir).map_err(|e| {
            Refusal::unavailable(format!("cannot make the folder {}: {e}", dir.display()))
        })?;
        Ok(TempDir(dir))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const MARK: &str = "CGSU_CALL";

fn of_call(mark: &str, root: Option<u32>) -> Vec<u32> {
    let wanted = format!("{MARK}={mark}");
    let mut found: Vec<u32> = root.into_iter().collect();
    let mut others = Vec::new();
    for entry in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|n| n.parse::<u32>().ok())
        else {
            continue;
        };
        let stat = std::fs::read_to_string(entry.path().join("stat")).unwrap_or_default();
        let mut fields = stat
            .rsplit_once(')')
            .map_or("", |(_, rest)| rest)
            .split_whitespace();
        let (Some(state), Some(parent)) = (fields.next(), fields.next()) else {
            continue;
        };
        if state == "Z" {
            continue;
        }
        let marked = std::fs::read(entry.path().join("environ"))
            .is_ok_and(|env| env.split(|b| *b == 0).any(|v| v == wanted.as_bytes()));
        if marked && !found.contains(&pid) {
            found.push(pid);
        } else {
            others.push((pid, parent.parse::<u32>().unwrap_or(0)));
        }
    }
    loop {
        let before = found.len();
        for (pid, parent) in &others {
            if found.contains(parent) && !found.contains(pid) {
                found.push(*pid);
            }
        }
        if found.len() == before {
            return found;
        }
    }
}

fn stop_all(mark: &str, root: Option<u32>) {
    let signal = |pids: &[u32], signal| {
        for pid in pids {
            if let Some(pid) = i32::try_from(*pid)
                .ok()
                .and_then(rustix::process::Pid::from_raw)
            {
                let _ = rustix::process::kill_process(pid, signal);
            }
        }
    };
    let mut root = root;
    for _ in 0..50 {
        let pids = of_call(mark, root);
        if pids.is_empty() {
            return;
        }
        signal(&pids, rustix::process::Signal::STOP);
        let all = of_call(mark, root);
        signal(&all, rustix::process::Signal::KILL);
        root = None;
        std::thread::sleep(Duration::from_millis(20));
    }
}

pub struct Output {
    pub status: ExitStatus,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

impl Output {
    pub fn tail(&self) -> String {
        let text = if self.stderr.is_empty() {
            &self.stdout
        } else {
            &self.stderr
        };
        let text = String::from_utf8_lossy(text);
        let mut lines: Vec<&str> = text.lines().rev().take(15).collect();
        lines.reverse();
        lines.join("\n")
    }
}

/// Runs `command` in its own process group with a strict timeout, reaping any descendants.
pub fn run(command: &mut Command, limit: Duration) -> Result<Output> {
    let name = command.get_program().to_string_lossy().into_owned();
    let dir = TempDir::new("run")?;
    let out = dir.path().join("stdout");
    let err = dir.path().join("stderr");
    let create =
        |path: &Path| File::create(path).map_err(|e| Refusal::unavailable(format!("{name}: {e}")));
    let mark = dir
        .path()
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    command
        .env(MARK, &mark)
        .stdin(Stdio::null())
        .stdout(create(&out)?)
        .stderr(create(&err)?)
        .process_group(0);
    let mut child = command
        .spawn()
        .map_err(|e| Refusal::unavailable(format!("cannot start {name}: {e}")))?;
    let root = child.id();
    let started = Instant::now();
    let mut pause = Duration::from_millis(5);
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() < limit => {
                std::thread::sleep(pause);
                pause = (pause * 2).min(Duration::from_millis(100));
            }
            Ok(None) => {
                stop_all(&mark, Some(root));
                let _ = child.wait();
                return Err(Refusal::unavailable(format!(
                    "{name} did not end within {} s and was stopped",
                    limit.as_secs()
                )));
            }
            Err(e) => {
                stop_all(&mark, Some(root));
                return Err(Refusal::unavailable(format!("{name}: {e}")));
            }
        }
    };
    stop_all(&mark, None);
    Ok(Output {
        status,
        stdout: std::fs::read(&out).unwrap_or_default(),
        stderr: std::fs::read(&err).unwrap_or_default(),
    })
}

/// Runs `command` in the caller's process group without imposing a separate timeout, so an outer
/// supervisor (`cgs::tools::CliTools`) owns limits and process-group teardown.
pub fn run_in_group(command: &mut Command) -> Result<Output> {
    let name = command.get_program().to_string_lossy().into_owned();
    let out = command
        .stdin(Stdio::null())
        .output()
        .map_err(|e| Refusal::unavailable(format!("cannot start {name}: {e}")))?;
    Ok(Output {
        status: out.status,
        stdout: out.stdout,
        stderr: out.stderr,
    })
}

pub fn checked(command: &mut Command, limit: Duration) -> Result<Output> {
    let name = command.get_program().to_string_lossy().into_owned();
    let output = run(command, limit)?;
    if output.status.success() {
        Ok(output)
    } else {
        Err(Refusal::unavailable(format!(
            "{name} failed ({}):\n{}",
            output.status,
            output.tail()
        )))
    }
}
