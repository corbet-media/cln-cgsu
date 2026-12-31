//! Sandboxing for recorded software ([`RecordingCage`]) and for engine/`ffmpeg` calls ([`Cage`]).
//!
//! Recorded software runs with loopback-only networking, `csandbox` over credentials, an empty
//! `/tmp/demo` home, and a cleared environment. Engine and `ffmpeg` calls run inside `bwrap`
//! unless `CGSU_SANDBOX=none` (or `CGSM_SANDBOX=none`) is set.

use std::ffi::OsStr;
use std::fs::OpenOptions;
use std::io::{Read as _, Write as _};
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use crate::brief::check_rel_path;
use crate::process::{self, Output};
use crate::{Refusal, Result};

/// Fixed folders searched first for system helpers (`bwrap`, `ffmpeg`, `ffprobe`, `true`),
/// before `PATH` entries whose canonical path lies in `/nix/store/`.
pub const HELPER_DIRS: [&str; 3] = ["/usr/bin", "/bin", "/run/current-system/sw/bin"];
/// Read-only Nix store prefix accepted when resolving a helper via `PATH`.
pub const NIX_STORE: &str = "/nix/store";
const CAGE_PATH: &str = "/usr/bin:/bin:/run/current-system/sw/bin";

/// The home and working folder of a recorded program inside [`RecordingCage`].
pub const HOME: &str = "/tmp/demo";
/// The web recorder's browser and `puppeteer-core` mount inside [`RecordingCage`].
pub const ENGINE: &str = "/tmp/engine";

pub fn sandbox_enabled() -> bool {
    let is_none = |name: &str| std::env::var(name).is_ok_and(|v| v == "none");
    !(is_none("CGSU_SANDBOX") || is_none("CGSM_SANDBOX"))
}

pub fn sandbox_label(sandbox: bool) -> &'static str {
    if sandbox { "bwrap" } else { "none" }
}

fn is_executable_file(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// Finds a helper in fixed folders `dirs` first, then on `path` only when its canonical target
/// lies in `/nix/store/`.
pub fn helper_in(name: &str, dirs: &[&str], path: Option<&OsStr>) -> Result<PathBuf> {
    if name.contains('/') || name.is_empty() {
        return Err(Refusal::unavailable(format!(
            "helper {name:?}: plain program name"
        )));
    }
    if let Some(p) = dirs
        .iter()
        .map(|dir| Path::new(dir).join(name))
        .find(|p| p.is_file())
    {
        return Ok(p);
    }
    if let Some(cand) = std::env::split_paths(path.unwrap_or_default())
        .map(|dir| dir.join(name))
        .find(|p| is_executable_file(p))
    {
        let canon = cand.canonicalize().map_err(|e| {
            Refusal::unavailable(format!("{name} on PATH ({}): {e}", cand.display()))
        })?;
        if canon.starts_with(NIX_STORE) && canon != Path::new(NIX_STORE) {
            // Keep multicall symlinks inside /nix/store/ (such as coreutils `true -> coreutils`)
            // intact so argv[0] preserves the program name, while never returning a path outside
            // /nix/store/.
            let mut cur = cand;
            for _ in 0..40 {
                if let Some(file) = cur.file_name()
                    && let Some(parent) = cur.parent()
                    && let Ok(p) = parent.canonicalize()
                    && p.starts_with(NIX_STORE)
                {
                    return Ok(p.join(file));
                }
                let Ok(next) = std::fs::read_link(&cur) else {
                    break;
                };
                cur = if next.is_absolute() {
                    next
                } else {
                    cur.parent().unwrap_or_else(|| Path::new("/")).join(next)
                };
            }
            return Ok(canon);
        }
        return Err(Refusal::unavailable(format!(
            "{name} on PATH ({}) resolves to {}, outside {NIX_STORE}",
            cand.display(),
            canon.display()
        )));
    }
    Err(Refusal::unavailable(format!(
        "{name} is missing from {} and {NIX_STORE} on PATH",
        dirs.join(", ")
    )))
}

pub fn helper(name: &str) -> Result<PathBuf> {
    helper_in(name, &HELPER_DIRS, std::env::var_os("PATH").as_deref())
}

fn ordinary_ids() -> (u32, u32) {
    let uid = match rustix::process::getuid().as_raw() {
        0 => 1000,
        u => u,
    };
    let gid = match rustix::process::getgid().as_raw() {
        0 => 1000,
        g => g,
    };
    (uid, gid)
}

fn bind_system(cmd: &mut Command) {
    if Path::new("/usr").is_dir() {
        cmd.args(["--ro-bind", "/usr", "/usr"]);
    }
    for dir in ["/bin", "/sbin", "/lib", "/lib64"] {
        let p = Path::new(dir);
        let Ok(meta) = std::fs::symlink_metadata(p) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            if let Ok(target) = std::fs::read_link(p) {
                cmd.arg("--symlink").arg(target).arg(dir);
            }
        } else if meta.is_dir() {
            cmd.args(["--ro-bind", dir, dir]);
        }
    }
    if Path::new("/nix/store").is_dir() {
        cmd.args(["--ro-bind", "/nix/store", "/nix/store"]);
    }
    for etc in [
        "/etc/ld.so.cache",
        "/etc/ld.so.conf",
        "/etc/ld.so.conf.d",
        "/etc/fonts",
        "/etc/localtime",
        "/etc/nsswitch.conf",
        "/etc/passwd",
        "/etc/group",
    ] {
        if Path::new(etc).exists() {
            cmd.args(["--ro-bind", etc, etc]);
        }
    }
}

pub fn private_proc_supported() -> bool {
    static SUPPORTED: OnceLock<bool> = OnceLock::new();
    *SUPPORTED.get_or_init(|| {
        let Ok(bwrap) = helper("bwrap") else {
            return false;
        };
        let Ok(true_bin) = helper("true") else {
            return false;
        };
        let (uid, gid) = ordinary_ids();
        let mut cmd = Command::new(bwrap);
        bind_system(&mut cmd);
        if Path::new("/run/current-system/sw").is_dir() {
            cmd.args([
                "--ro-bind",
                "/run/current-system/sw",
                "/run/current-system/sw",
            ]);
        }
        cmd.args([
            "--unshare-user",
            "--uid",
            &uid.to_string(),
            "--gid",
            &gid.to_string(),
            "--unshare-pid",
            "--proc",
            "/proc",
            "--",
        ])
        .arg(true_bin);
        cmd.output().is_ok_and(|o| o.status.success())
    })
}

pub fn render_node() -> Result<PathBuf> {
    let preferred = PathBuf::from("/dev/dri/renderD128");
    if preferred.exists() {
        return Ok(preferred);
    }
    let mut nodes: Vec<PathBuf> = std::fs::read_dir("/dev/dri")
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(OsStr::to_str)
                .is_some_and(|n| n.starts_with("renderD"))
        })
        .collect();
    nodes.sort();
    nodes.into_iter().next().ok_or_else(|| {
        Refusal::unavailable("CGSU_RASTER=card: no render node under /dev/dri/renderD*")
    })
}

/// `bwrap` cage for engine and `ffmpeg`/`ffprobe` invocations.
pub struct Cage {
    sandbox: bool,
    work: PathBuf,
    ro_binds: Vec<(PathBuf, String)>,
    env: Vec<(String, String)>,
    card: bool,
    need_proc: bool,
}

impl Cage {
    pub fn new(work: &Path, sandbox: bool) -> Self {
        Cage {
            sandbox,
            work: work.to_owned(),
            ro_binds: Vec::new(),
            env: Vec::new(),
            card: false,
            need_proc: false,
        }
    }

    pub fn ro_bind(mut self, host: impl Into<PathBuf>, guest: impl Into<String>) -> Self {
        self.ro_binds.push((host.into(), guest.into()));
        self
    }

    pub fn env(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.env.push((key.into(), value.into()));
        self
    }

    pub fn card(mut self, card: bool) -> Self {
        self.card = card;
        self
    }

    pub fn need_proc(mut self, need: bool) -> Self {
        self.need_proc = need;
        self
    }

    pub fn work_path(&self, rel: &str) -> String {
        if self.sandbox {
            if rel.is_empty() {
                "/work".to_owned()
            } else {
                format!("/work/{rel}")
            }
        } else if rel.is_empty() {
            self.work.to_string_lossy().into_owned()
        } else {
            self.work.join(rel).to_string_lossy().into_owned()
        }
    }

    pub fn command(&self, program: &str, args: &[String]) -> Result<Command> {
        self.command_in(
            program,
            args,
            &HELPER_DIRS,
            std::env::var_os("PATH").as_deref(),
        )
    }

    /// Builds the `Command`, resolving `bwrap` from `dirs` and `path` (canonical `/nix/store/`).
    pub fn command_in(
        &self,
        program: &str,
        args: &[String],
        dirs: &[&str],
        path: Option<&OsStr>,
    ) -> Result<Command> {
        if !self.sandbox {
            let mut cmd = Command::new(program);
            let home = self.work.join(".home");
            let tmp = self.work.join(".tmp");
            let _ = std::fs::create_dir_all(&home);
            let _ = std::fs::create_dir_all(&tmp);
            cmd.args(args)
                .env_clear()
                .env("PATH", CAGE_PATH)
                .env("HOME", &home)
                .env("TMPDIR", &tmp)
                .env("LANG", "C.UTF-8")
                .env("TZ", "UTC")
                .current_dir(&self.work);
            for (k, v) in &self.env {
                cmd.env(k, v);
            }
            return Ok(cmd);
        }

        let bwrap = helper_in("bwrap", dirs, path)?;
        let (uid, gid) = ordinary_ids();
        let mut cmd = Command::new(bwrap);
        bind_system(&mut cmd);
        if Path::new("/run/current-system/sw").is_dir() {
            cmd.args([
                "--ro-bind",
                "/run/current-system/sw",
                "/run/current-system/sw",
            ]);
        }
        cmd.args([
            "--unshare-user",
            "--uid",
            &uid.to_string(),
            "--gid",
            &gid.to_string(),
            "--unshare-net",
            "--unshare-pid",
            "--unshare-ipc",
            "--unshare-uts",
            "--die-with-parent",
            "--new-session",
            "--clearenv",
            "--dev",
            "/dev",
        ]);
        if self.card {
            let node = render_node()?;
            cmd.arg("--dev-bind").arg(&node).arg(&node);
        }
        if private_proc_supported() {
            cmd.args(["--proc", "/proc"]);
        } else if self.need_proc {
            cmd.args(["--bind", "/proc", "/proc"]);
        }
        cmd.args(["--tmpfs", "/tmp", "--tmpfs", "/run", "--tmpfs", "/home"]);
        if Path::new("/run/current-system/sw").is_dir() {
            cmd.args([
                "--ro-bind",
                "/run/current-system/sw",
                "/run/current-system/sw",
            ]);
        }
        for (host, guest) in &self.ro_binds {
            cmd.arg("--ro-bind").arg(host).arg(guest);
        }
        cmd.arg("--bind").arg(&self.work).arg("/work");
        cmd.args(["--chdir", "/work"]);
        cmd.args([
            "--setenv", "PATH", CAGE_PATH, "--setenv", "HOME", "/home", "--setenv", "TMPDIR",
            "/tmp", "--setenv", "LANG", "C.UTF-8", "--setenv", "TZ", "UTC",
        ]);
        for (k, v) in &self.env {
            cmd.arg("--setenv").arg(k).arg(v);
        }
        cmd.arg("--").arg(program).args(args);
        Ok(cmd)
    }

    pub fn run(&self, program: &str, args: &[String], limit: Duration) -> Result<Output> {
        let mut cmd = self.command(program, args)?;
        process::run(&mut cmd, limit)
    }

    pub fn run_in_group(&self, program: &str, args: &[String]) -> Result<Output> {
        let mut cmd = self.command(program, args)?;
        process::run_in_group(&mut cmd)
    }

    pub fn checked(&self, program: &str, args: &[String], limit: Duration) -> Result<Output> {
        let mut cmd = self.command(program, args)?;
        process::checked(&mut cmd, limit)
    }
}

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Reads a regular file under `root`, refusing symlinks at `root` and every path component.
pub fn read_below(root: &Path, rel: &Path) -> Result<Vec<u8>> {
    let rel_str = rel
        .to_str()
        .ok_or_else(|| Refusal::invalid(format!("path {}: valid UTF-8 required", rel.display())))?;
    cgs::models::read_below(root, rel_str)?
        .ok_or_else(|| Refusal::not_found(format!("path {} is missing", rel.display())))
}

/// Reads an existing regular file at `path` without following symlinks at the final component.
pub fn read_no_follow(path: &Path) -> Result<Vec<u8>> {
    let meta = std::fs::symlink_metadata(path)
        .map_err(|e| Refusal::not_found(format!("{}: {e}", path.display())))?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err(Refusal::invalid(format!(
            "{}: regular non-symlink file required",
            path.display()
        )));
    }
    let flags = (rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK).bits() as i32;
    let mut file = OpenOptions::new()
        .read(true)
        .custom_flags(flags)
        .open(path)
        .map_err(|e| Refusal::invalid(format!("{}: {e}", path.display())))?;
    let opened_meta = file
        .metadata()
        .map_err(|e| Refusal::unavailable(format!("{}: {e}", path.display())))?;
    if !opened_meta.is_file() {
        return Err(Refusal::invalid(format!(
            "{}: regular file required",
            path.display()
        )));
    }
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)
        .map_err(|e| Refusal::unavailable(format!("{}: {e}", path.display())))?;
    Ok(bytes)
}

fn ensure_dir_one_no_follow(path: &Path) -> Result<()> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if !meta.file_type().is_symlink() && meta.is_dir() => return Ok(()),
        Ok(_) => {
            return Err(Refusal::invalid(format!(
                "{}: directory expected, symlink or non-directory found",
                path.display()
            )));
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(Refusal::unavailable(format!("{}: {e}", path.display()))),
    }
    match std::fs::create_dir(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            let meta = std::fs::symlink_metadata(path)
                .map_err(|e| Refusal::unavailable(format!("{}: {e}", path.display())))?;
            if !meta.file_type().is_symlink() && meta.is_dir() {
                Ok(())
            } else {
                Err(Refusal::invalid(format!(
                    "{}: directory expected, symlink or non-directory found",
                    path.display()
                )))
            }
        }
        Err(e) => Err(Refusal::unavailable(format!("{}: {e}", path.display()))),
    }
}

/// Ensures `dir` exists as a real directory without traversing symlinks (beyond existing OS `/tmp`
/// and `/var` roots when directories).
pub fn ensure_dir_no_follow(dir: &Path) -> Result<()> {
    if dir.as_os_str().is_empty() || dir.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(Refusal::invalid(format!(
            "{}: plain directory path required",
            dir.display()
        )));
    }
    let abs = std::path::absolute(dir)
        .map_err(|e| Refusal::unavailable(format!("{}: {e}", dir.display())))?;
    let mut cur = PathBuf::new();
    for comp in abs.components() {
        match comp {
            Component::Prefix(p) => cur.push(p.as_os_str()),
            Component::RootDir => cur.push(comp.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                return Err(Refusal::invalid(format!(
                    "{}: parent component refused",
                    dir.display()
                )));
            }
            Component::Normal(part) => {
                cur.push(part);
                if matches!(cur.to_str(), Some("/tmp" | "/var")) && cur.is_dir() {
                    continue;
                }
                ensure_dir_one_no_follow(&cur)?;
            }
        }
    }
    Ok(())
}

/// Atomically writes `dir/<rel>` using `O_NOFOLLOW` without following symlinks on directories or files.
pub fn write_below_no_follow(dir: &Path, rel: &str, bytes: &[u8]) -> Result<()> {
    if !cgs::models::is_plain(rel) {
        return Err(Refusal::invalid(format!(
            "{rel:?}: plain relative path required below {}",
            dir.display()
        )));
    }
    ensure_dir_no_follow(dir)?;
    let mut dst = dir.to_path_buf();
    let mut parts = rel.split('/').peekable();
    while let Some(part) = parts.next() {
        dst.push(part);
        if parts.peek().is_some() {
            ensure_dir_one_no_follow(&dst)?;
        }
    }
    match std::fs::symlink_metadata(&dst) {
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_file() => {
            return Err(Refusal::invalid(format!(
                "{}: symlink or non-file destination refused",
                dst.display()
            )));
        }
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(Refusal::unavailable(format!("{}: {e}", dst.display()))),
    }
    let tmp = loop {
        let mut cand = dst.as_os_str().to_owned();
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        cand.push(format!(".tmp-{}-{seq}", std::process::id()));
        let cand = PathBuf::from(cand);
        let nofollow = rustix::fs::OFlags::NOFOLLOW.bits() as i32;
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .custom_flags(nofollow)
            .mode(0o644)
            .open(&cand)
        {
            Ok(mut file) => {
                if let Err(e) = file.write_all(bytes) {
                    let _ = std::fs::remove_file(&cand);
                    return Err(Refusal::unavailable(format!("{}: {e}", dst.display())));
                }
                break cand;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(Refusal::unavailable(format!("{}: {e}", dst.display()))),
        }
    };
    if std::fs::symlink_metadata(&dst).is_ok_and(|m| m.file_type().is_symlink() || !m.is_file()) {
        let _ = std::fs::remove_file(&tmp);
        return Err(Refusal::invalid(format!(
            "{}: symlink destination refused",
            dst.display()
        )));
    }
    if let Err(e) = std::fs::rename(&tmp, &dst) {
        let _ = std::fs::remove_file(&tmp);
        return Err(Refusal::unavailable(format!("{}: {e}", dst.display())));
    }
    Ok(())
}

/// Writes `bytes` to `to`, ensuring parent directories and target are not symlinks.
pub fn write_no_follow(to: &Path, bytes: &[u8]) -> Result<()> {
    let abs = std::path::absolute(to)
        .map_err(|e| Refusal::unavailable(format!("{}: {e}", to.display())))?;
    let parent = abs
        .parent()
        .ok_or_else(|| Refusal::invalid(format!("{}: missing parent directory", to.display())))?;
    let file = abs
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| cgs::models::is_plain(s))
        .ok_or_else(|| Refusal::invalid(format!("{}: invalid output file name", to.display())))?;
    write_below_no_follow(parent, file, bytes)
}

/// Copies a regular file out of `work`, refusing symlinks on both source and destination.
pub fn copy_out(work: &Path, rel: &Path, to: &Path) -> Result<()> {
    let bytes = read_below(work, rel)?;
    write_no_follow(to, &bytes)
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
        command.arg(
            "exec env -i CGSU_CALL=\"$CGSU_CALL\" HOME=/tmp/demo LANG=C.UTF-8 LC_ALL=C.UTF-8 \
             TZ=UTC PATH=/tmp/demo/bin:/run/current-system/sw/bin:/usr/local/bin:/usr/bin:/bin \"$@\"",
        );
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
