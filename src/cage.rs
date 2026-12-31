//! Sandboxing for recorded software ([`RecordingCage`]) and for engine/`ffmpeg` calls ([`Cage`]).
//!
//! Recorded software runs with loopback-only networking, `csandbox` over credentials, an empty
//! `/tmp/demo` home, and a cleared environment. Engine and `ffmpeg` calls run inside `bwrap`
//! unless `CGSU_SANDBOX=none` (or `CGSM_SANDBOX=none`) is set.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::brief::check_rel_path;
use crate::{Refusal, Result};
pub use cgs::cage::{
    Cage, HELPER_DIRS, NIX_STORE, copy_out, helper, helper_in, private_proc_supported, render_node,
    sandbox_label,
};
use cgs::process;

/// The home and working folder of a recorded program inside [`RecordingCage`].
pub const HOME: &str = "/tmp/demo";
/// The web recorder's browser and `puppeteer-core` mount inside [`RecordingCage`].
pub const ENGINE: &str = "/tmp/engine";

/// Whether the process environment asks for the cage. `CGSM_SANDBOX=none` turns it off here too.
pub fn sandbox_enabled() -> bool {
    cgs::cage::sandbox_enabled_unless(&["CGSU_SANDBOX", "CGSM_SANDBOX"])
}

/// Reads a regular file under `root`, refusing symlinks at `root` and every path component.
pub fn read_below(root: &Path, rel: &Path) -> Result<Vec<u8>> {
    let rel_str = rel
        .to_str()
        .ok_or_else(|| Refusal::invalid(format!("path {}: valid UTF-8 required", rel.display())))?;
    cgs::below::read_below(root, rel_str)?
        .ok_or_else(|| Refusal::not_found(format!("path {} is missing", rel.display())))
}

/// The program's files: name and bytes.
pub type Files = Vec<(String, Vec<u8>)>;

const SETUP: &str = r#"set -e
mount -t tmpfs tmpfs /mnt
mkdir /mnt/w /mnt/e
mount --bind "$1" /mnt/w
if [ -n "$2" ]; then mount --rbind "$2" /mnt/e; fi
mount -t tmpfs tmpfs /tmp
mkdir /tmp/demo /tmp/engine
mount --bind /mnt/w/home /tmp/demo
cp -a /mnt/w/outside/. /tmp/
if [ -n "$2" ]; then mount --rbind /mnt/e /tmp/engine; fi
mount -t tmpfs tmpfs /home
mkdir /home/cage
ip link set lo up
cd /tmp/demo
if [ -n "$3" ]; then exec 0<>"$3" 1>&0 2>&0; fi
shift 3
exec "$@"
"#;

pub fn find(program: &str) -> Result<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .map(|dir| dir.join(program))
        .find(|p| p.is_file())
        .and_then(|p| p.canonicalize().ok())
        .ok_or_else(|| Refusal::unavailable(format!("{program} is missing")))
}

/// Namespace + `csandbox` cage for recording untrusted terminal or web software.
#[derive(Clone)]
pub struct RecordingCage {
    pub sandbox: bool,
    pub web_runtime: Option<PathBuf>,
}

impl RecordingCage {
    pub fn new(sandbox: bool, web_runtime: Option<PathBuf>) -> Self {
        Self {
            sandbox,
            web_runtime,
        }
    }

    pub fn from_env() -> Self {
        let web_runtime = std::env::var_os("CGSU_WEB_RUNTIME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from);
        Self::new(sandbox_enabled(), web_runtime)
    }

    pub fn with_web_runtime(mut self, runtime: Option<PathBuf>) -> Self {
        if self.web_runtime.is_none() {
            self.web_runtime = runtime;
        }
        self
    }

    pub fn home_path(&self, work: &Path) -> PathBuf {
        if self.sandbox {
            PathBuf::from(HOME)
        } else {
            work.join("home")
        }
    }

    pub fn outside_path(&self, work: &Path, name: &str) -> PathBuf {
        if self.sandbox {
            Path::new("/tmp").join(name)
        } else {
            work.join("outside").join(name)
        }
    }

    pub fn runtime_path(&self, runtime: &Path) -> PathBuf {
        if self.sandbox {
            PathBuf::from(ENGINE)
        } else {
            runtime.to_path_buf()
        }
    }

    pub fn command(
        &self,
        work: &Path,
        engine: Option<&Path>,
        terminal: Option<&Path>,
        env: &[(&str, &str)],
        args: &[&str],
    ) -> Result<Command> {
        if !self.sandbox {
            let home = work.join("home");
            let tmp = work.join(".tmp");
            let _ = std::fs::create_dir_all(&home);
            let _ = std::fs::create_dir_all(&tmp);
            let mut path_dirs = vec![home.join("bin")];
            if let Some(host_path) = std::env::var_os("PATH") {
                path_dirs.extend(std::env::split_paths(&host_path));
            }
            let joined_path = std::env::join_paths(path_dirs)
                .map_err(|e| Refusal::unavailable(format!("joining PATH: {e}")))?;
            let mut command = Command::new(helper("sh")?);
            command
                .args([
                    "-c",
                    "if [ -n \"$1\" ]; then exec 0<>\"$1\" 1>&0 2>&0; fi; shift; exec \"$@\"",
                    "sh",
                ])
                .arg(terminal.unwrap_or(Path::new("")))
                .args(args)
                .current_dir(&home)
                .env_clear()
                .env("HOME", &home)
                .env("TMPDIR", &tmp)
                .env("LANG", "C.UTF-8")
                .env("LC_ALL", "C.UTF-8")
                .env("TZ", "UTC")
                .env("PATH", joined_path);
            for (name, value) in env {
                command.env(name, value);
            }
            return Ok(command);
        }

        let mut command = Command::new(helper("unshare")?);
        command
            .arg("-rnm")
            .arg(helper("sh")?)
            .args(["-c", SETUP, "sh"])
            .arg(work)
            .arg(engine.unwrap_or(Path::new("")))
            .arg(terminal.unwrap_or(Path::new("")));
        command.args(["env", "HOME=/home/cage"]);
        command.arg(helper("csandbox")?);
        command.args(["sh", "-c"]);
        // The mark of the call is handed on: without it what the recorded program starts is not
        // found again and outlives the recording.
        command.arg(format!(
            "exec env -i {mark}=\"${mark}\" HOME=/tmp/demo LANG=C.UTF-8 LC_ALL=C.UTF-8 \
             TZ=UTC PATH=/tmp/demo/bin:/run/current-system/sw/bin:/usr/local/bin:/usr/bin:/bin \"$@\"",
            mark = process::CALL_MARK
        ));
        command.arg("sh");
        for (name, value) in env {
            command.arg(format!("{name}={value}"));
        }
        command.args(args);
        command.env_clear();
        for name in [
            "PATH",
            "XDG_RUNTIME_DIR",
            "CSANDBOX_POLICY",
            "USER",
            "LOGNAME",
        ] {
            if let Some(value) = std::env::var_os(name) {
                command.env(name, value);
            }
        }
        Ok(command)
    }
}

/// Writes the brief's files into `work/home`. Files beginning with `#!` are made executable.
pub fn prepare(work: &Path, files: &[(String, Vec<u8>)]) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let io = |e: std::io::Error| Refusal::unavailable(format!("preparing the recording: {e}"));
    std::fs::create_dir_all(work.join("home")).map_err(io)?;
    std::fs::create_dir_all(work.join("outside")).map_err(io)?;
    for (name, bytes) in files {
        check_rel_path(name)?;
        let to = work.join("home").join(name);
        if let Some(dir) = to.parent() {
            std::fs::create_dir_all(dir).map_err(io)?;
        }
        std::fs::write(&to, bytes).map_err(io)?;
        if bytes.starts_with(b"#!") {
            std::fs::set_permissions(&to, std::fs::Permissions::from_mode(0o755)).map_err(io)?;
        }
    }
    Ok(())
}
