//! Records a terminal session: a shell on a pseudo-terminal of the brief's size, caged.

use std::fs::File;
use std::io::{Read as _, Write as _};
use std::os::unix::ffi::OsStringExt;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::fs::{Mode, OFlags};
use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
use rustix::termios::{Winsize, tcsetwinsize};

use crate::brief::{Do, Expect, Step, Terminal, key_bytes};
use crate::cage::{self, RecordingCage};
use crate::screen::{Emulator, plain};
use crate::session::{Event, Recording, Session, TerminalStep};
use crate::{Refusal, Result};
use cgs::process::{self, TempDir};

const SESSION_LIMIT: Duration = Duration::from_secs(5 * 60);
const STEP_LIMIT: Duration = Duration::from_secs(60);
const QUIET: Duration = Duration::from_secs(3);
const SETTLE: Duration = Duration::from_millis(150);

/// What the shell of a recording is told, as environment and not as a start file: with `--rcfile` bash still reads the machine's own
/// one first (`/etc/bashrc`, `/etc/bash.bashrc`), and whatever that prints or sets is then in the film.
const SHELL: [(&str, &str); 3] = [
    ("PS1", "${CGSU_PROMPT}"),
    ("PROMPT_COMMAND", r#"printf "\033]7117;%d\007" "$?""#),
    ("HISTFILE", "/dev/null"),
];
const MARK_START: &str = "\x1b]7117;";

struct Pty {
    master: File,
    pending: Vec<u8>,
}

struct Chunk {
    text: String,
    exit: Option<i32>,
}

fn take_whole(pending: &mut Vec<u8>) -> Chunk {
    let whole = match std::str::from_utf8(pending) {
        Ok(_) => pending.len(),
        Err(e) if e.error_len().is_none() => e.valid_up_to(),
        Err(_) => pending.len(),
    };
    let mut text = String::from_utf8_lossy(&pending[..whole]).into_owned();
    let mut kept = pending.split_off(whole);
    let mut exit = None;
    while let Some(at) = text.find(MARK_START) {
        let Some(end) = text[at..].find('\x07') else {
            break;
        };
        exit = text[at + MARK_START.len()..at + end].parse().ok().or(exit);
        text.replace_range(at..=at + end, "");
    }
    let half = text.rfind('\x1b').filter(|&at| {
        let tail = &text[at..];
        MARK_START.starts_with(tail) || (tail.starts_with(MARK_START) && !tail.contains('\x07'))
    });
    if let Some(at) = half {
        let mut back = text.split_off(at).into_bytes();
        back.append(&mut kept);
        kept = back;
    }
    *pending = kept;
    Chunk { text, exit }
}

impl Pty {
    fn read(&mut self, wait: Duration) -> Result<Option<Chunk>> {
        let failed = |e: String| Refusal::unavailable(format!("reading the terminal: {e}"));
        let wait = Timespec::try_from(wait).map_err(|e| failed(e.to_string()))?;
        let ready = {
            let mut fds = [PollFd::new(&self.master, PollFlags::IN)];
            poll(&mut fds, Some(&wait)).map_err(|e| failed(e.to_string()))?
        };
        if ready == 0 {
            return Ok(None);
        }
        let mut buffer = [0; 8192];
        match self.master.read(&mut buffer) {
            Ok(0) => Ok(None),
            Ok(n) => {
                self.pending.extend_from_slice(&buffer[..n]);
                Ok(Some(take_whole(&mut self.pending)))
            }
            Err(e) => Err(failed(e.to_string())),
        }
    }

    fn write(&mut self, bytes: &[u8]) -> Result<()> {
        self.master
            .write_all(bytes)
            .map_err(|e| Refusal::unavailable(format!("writing to the terminal: {e}")))
    }
}

fn open(columns: u16, rows: u16) -> Result<(File, PathBuf, File)> {
    let failed = |e: rustix::io::Errno| Refusal::unavailable(format!("no pseudo-terminal: {e}"));
    let master =
        openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY | OpenptFlags::CLOEXEC).map_err(failed)?;
    grantpt(&master).map_err(failed)?;
    unlockpt(&master).map_err(failed)?;
    let name = ptsname(&master, Vec::new()).map_err(failed)?;
    let slave = rustix::fs::open(
        name.as_c_str(),
        OFlags::RDWR | OFlags::NOCTTY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(failed)?;
    let size = Winsize {
        ws_col: columns,
        ws_row: rows,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    tcsetwinsize(&slave, size).map_err(failed)?;
    let name = PathBuf::from(std::ffi::OsString::from_vec(name.into_bytes()));
    Ok((File::from(master), name, File::from(slave)))
}

struct Recorder {
    pty: Pty,
    screen: Emulator,
}

impl Recorder {
    fn collect(
        &mut self,
        limit: Duration,
        mut done: impl FnMut(&Emulator, &str, Duration) -> bool,
    ) -> Result<(Vec<Event>, Option<i32>)> {
        let started = Instant::now();
        let mut heard = started;
        let mut events = Vec::new();
        let mut all = String::new();
        let mut exit = None;
        while started.elapsed() < limit {
            if let Some(chunk) = self.pty.read(Duration::from_millis(20))? {
                heard = Instant::now();
                exit = chunk.exit.or(exit);
                if !chunk.text.is_empty() {
                    self.screen.feed(&chunk.text);
                    all.push_str(&chunk.text);
                    events.push((started.elapsed().as_millis() as u32, chunk.text));
                }
                continue;
            }
            let quiet = heard.elapsed();
            if (exit.is_some() && quiet >= SETTLE) || done(&self.screen, &all, quiet) {
                break;
            }
        }
        Ok((events, exit))
    }

    fn step(&mut self, step: &Step) -> Result<TerminalStep> {
        let mut record = TerminalStep {
            id: step.id.clone(),
            ..TerminalStep::default()
        };
        let expected = match &step.expect {
            Some(Expect::Text(t)) => Some(t.as_str()),
            _ => None,
        };
        let wants_exit = matches!(step.expect, Some(Expect::Exit { .. }));
        match step.action {
            Do::Type => {
                for c in step.text.as_deref().unwrap_or_default().chars() {
                    self.pty.write(c.to_string().as_bytes())?;
                    let (echo, _) = self.collect(Duration::from_millis(500), |_, all, quiet| {
                        !all.is_empty() && quiet >= Duration::from_millis(15)
                            || quiet >= Duration::from_millis(150)
                    })?;
                    record
                        .typed
                        .push(echo.into_iter().map(|(_, t)| t).collect());
                }
                self.pty.write(b"\r")?;
            }
            Do::Press => {
                for key in &step.keys {
                    self.pty.write(&key_bytes(key).unwrap_or_default())?;
                }
            }
            Do::Wait => {}
            Do::Click | Do::Open => {
                return Err(Refusal::invalid(format!(
                    "step {}: not for a terminal",
                    step.id
                )));
            }
        }
        let awaited = (step.action == Do::Wait).then(|| step.text.clone().unwrap_or_default());
        let (events, exit) = self.collect(STEP_LIMIT, |screen, all, quiet| match &awaited {
            Some(text) => screen.find(text).is_some() && quiet >= SETTLE,
            None => match expected {
                Some(text) => plain(all).contains(text) && quiet >= Duration::from_millis(500),
                None => !wants_exit && quiet >= QUIET,
            },
        })?;
        record.output = events;
        record.exit = exit;
        Ok(record)
    }
}

/// Runs the steps in a caged shell and returns the recorded session.
pub fn record(
    cage: &RecordingCage,
    terminal: &Terminal,
    files: &[(String, Vec<u8>)],
    steps: &[Step],
) -> Result<Session> {
    let work = TempDir::outside_home("session")?;
    cage::prepare(work.path(), files)?;
    let (master, name, slave) = open(terminal.columns, terminal.rows)?;
    let mut env = vec![
        ("TERM", "xterm-256color"),
        ("CGSU_PROMPT", terminal.prompt.as_str()),
    ];
    env.extend(SHELL);
    let mut command = cage.command(
        work.path(),
        None,
        Some(&name),
        &env,
        &[
            "setsid",
            "-c",
            "-w",
            "bash",
            "--noprofile",
            "--norc",
            "--noediting",
            "-i",
        ],
    )?;
    let child = std::thread::spawn(move || process::run(&mut command, SESSION_LIMIT));
    let mut recorder = Recorder {
        pty: Pty {
            master,
            pending: Vec::new(),
        },
        screen: Emulator::new(terminal.columns, terminal.rows)?,
    };
    let recorded = drive(&mut recorder, steps, &child);
    let _ = recorder.pty.write(b"\x03\rexit\r");
    let _ = recorder.collect(Duration::from_secs(1), |_, _, _| child.is_finished());
    drop(recorder);
    drop(slave);
    let said = child
        .join()
        .map_err(|_| Refusal::unavailable("the recording stopped unexpectedly"))?;
    match (recorded, said) {
        (Ok(recording), _) => Ok(Session { recording }),
        (Err(_), Err(refusal)) => Err(refusal),
        (Err(refusal), Ok(output)) => Err(Refusal::unavailable(format!(
            "{}\n{}",
            refusal.reason,
            output.tail()
        ))),
    }
}

fn drive<T>(
    recorder: &mut Recorder,
    steps: &[Step],
    child: &std::thread::JoinHandle<T>,
) -> Result<Recording> {
    let (start, ready) =
        recorder.collect(Duration::from_secs(30), |_, _, _| child.is_finished())?;
    if ready.is_none() {
        return Err(Refusal::unavailable("the caged shell did not start"));
    }
    let mut records = Vec::new();
    for step in steps {
        if child.is_finished() {
            return Err(Refusal::unavailable(format!(
                "the shell ended before step {}",
                step.id
            )));
        }
        records.push(recorder.step(step)?);
    }
    Ok(Recording::Terminal {
        start: start.into_iter().map(|(_, t)| t).collect(),
        steps: records,
    })
}
