//! Cage security tests (`bwrap`, helper path fence, symlinks, 0700 temp folders, format
//! whitelist, sandbox facts, and no automatic uncaged fallback).

use std::ffi::OsStr;
use std::net::TcpListener;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use cgs::Code;
use cgs::process::TempDir;
use cgs::tools::ToolFacts;
use cgsu::cage::{self, Cage};
use cgsu::measure::{self, AUDIO_FORMATS};
use cgsu::render::{RenderPlan, RenderQuality, RenderResult};
use serde_json::json;

use crate::common::{bwrap_cage, bwrap_sandbox, dir, repository};

fn sh() -> String {
    cage::helper("sh").unwrap().to_string_lossy().into_owned()
}

fn require_bwrap() -> bool {
    if let Err(why) = bwrap_cage() {
        println!("NOT RUN: {why}");
        return false;
    }
    true
}

/// Security 1: ordinary uid/gid (not 0), and HyperFrames receives `HYPERFRAMES_CHROME_SANDBOX=1`
/// so Chrome must keep its own sandbox.
#[test]
fn security_1_ordinary_identity_and_chrome_sandbox_required() {
    if !require_bwrap() {
        return;
    }
    let work = TempDir::outside_home("sec1").unwrap();
    let out = Cage::new(work.path(), true)
        .checked(
            &sh(),
            &["-c".to_owned(), "echo $(id -u):$(id -g)".to_owned()],
            Duration::from_secs(10),
        )
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    let (uid, gid) = text.trim().split_once(':').unwrap();
    assert_ne!(uid, "0", "cage must not map uid 0: {text}");
    assert_ne!(gid, "0", "cage must not map gid 0: {text}");

    let engine_home = dir("sec1-engine");
    let bin_dir = engine_home.join("engine/node_modules/.bin");
    let browser_dir = engine_home.join("browser/chrome-headless-shell/linux-1.0/linux64");
    std::fs::create_dir_all(&bin_dir).unwrap();
    std::fs::create_dir_all(&browser_dir).unwrap();
    std::fs::write(browser_dir.join("chrome-headless-shell"), b"stub").unwrap();
    let hf = bin_dir.join("hyperframes");
    std::fs::write(
        &hf,
        "#!/bin/sh\nif [ \"$(id -u)\" = 0 ] || [ \"$HYPERFRAMES_CHROME_SANDBOX\" != 1 ]; then echo '{\"ok\":false,\"runtime\":{\"findings\":[{\"severity\":\"error\",\"code\":\"sandbox\",\"message\":\"bad\"}]}}'; exit 1; fi\ncase \"$1\" in\n  check) echo '{\"ok\":true}' ;;\n  render)\n    while [ $# -gt 0 ]; do\n      if [ \"$1\" = \"-o\" ]; then printf 'stub' > \"$2\"; exit 0; fi\n      shift\n    done\n    ;;\nesac\n",
    )
    .unwrap();
    std::fs::set_permissions(&hf, std::fs::Permissions::from_mode(0o755)).unwrap();

    let scene_dir = dir("sec1-scene");
    std::fs::write(
        scene_dir.join("index.html"),
        "<body><div id=\"film\"></div></body>",
    )
    .unwrap();
    let plan = RenderPlan {
        scene_dir,
        width: 320,
        height: 180,
        fps: 30,
        seconds: 1.0,
        cadence_step: 1,
        quality: RenderQuality::Draft,
        span: None,
        stills_at: Vec::new(),
    };
    let build_dir = dir("sec1-build");
    let plan_path = build_dir.join("plan.json");
    let out_dir = build_dir.join("out");
    std::fs::write(&plan_path, serde_json::to_vec(&plan).unwrap()).unwrap();
    let status = std::process::Command::new(env!("CARGO_BIN_EXE_cgsu-hyperframes"))
        .env("CGSU_ENGINE", &engine_home)
        .env_remove("CGSU_SANDBOX")
        .env_remove("CGSM_SANDBOX")
        .args(["build", "--plan"])
        .arg(&plan_path)
        .arg("--out")
        .arg(&out_dir)
        .status()
        .unwrap();
    assert!(status.success());
    let result: RenderResult =
        serde_json::from_slice(&std::fs::read(out_dir.join("result.json")).unwrap()).unwrap();
    assert!(result.page.is_empty(), "{:?}", result.page);
    assert_eq!(result.film.as_deref(), Some("silent.mp4"));
}

/// Security 2: helpers come from fixed system folders or canonical `/nix/store/` on `PATH`;
/// a planted `ffmpeg` in a writable folder on `PATH` is refused, and caged code cannot plant a
/// helper in `/usr/bin` or host `~/.cargo/bin`.
#[test]
fn security_2_fixed_helpers_and_no_planting() {
    for name in ["ffmpeg", "ffprobe"] {
        let p = cage::helper(name).unwrap();
        assert!(
            cage::HELPER_DIRS.iter().any(|d| p.starts_with(d)) || p.starts_with("/nix/store"),
            "{name}: {}",
            p.display()
        );
    }
    assert!(cage::helper("../sh").is_err());

    // A planted `ffmpeg` in a writable folder on PATH is always refused.
    let planted_dir = dir("sec2-planted");
    let planted_ffmpeg = planted_dir.join("ffmpeg");
    std::fs::write(&planted_ffmpeg, "#!/bin/sh\necho planted\n").unwrap();
    std::fs::set_permissions(&planted_ffmpeg, std::fs::Permissions::from_mode(0o755)).unwrap();
    let err = cage::helper_in("ffmpeg", &[], Some(planted_dir.as_os_str()))
        .expect_err("planted ffmpeg in writable folder on PATH must be refused");
    assert_eq!(err.code, Code::Unavailable);

    let mut prepended = vec![planted_dir.clone()];
    prepended.extend(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    ));
    let joined = std::env::join_paths(&prepended).unwrap();
    let err2 = cage::helper_in("ffmpeg", &[], Some(&joined))
        .expect_err("planted ffmpeg prepended to PATH must be refused");
    assert_eq!(err2.code, Code::Unavailable);

    // A symlink in a writable folder pointing to an executable outside /nix/store is also refused.
    let link_ffmpeg = dir("sec2-link").join("ffmpeg");
    symlink(&planted_ffmpeg, &link_ffmpeg).unwrap();
    let err3 = cage::helper_in(
        "ffmpeg",
        &[],
        Some(link_ffmpeg.parent().unwrap().as_os_str()),
    )
    .expect_err("symlink outside /nix/store must be refused");
    assert_eq!(err3.code, Code::Unavailable);

    // A non-executable file named `ffmpeg` on PATH is skipped like POSIX PATH lookup.
    let nonexec_dir = dir("sec2-nonexec");
    std::fs::write(nonexec_dir.join("ffmpeg"), "not executable").unwrap();
    std::fs::set_permissions(
        nonexec_dir.join("ffmpeg"),
        std::fs::Permissions::from_mode(0o644),
    )
    .unwrap();
    let err4 = cage::helper_in("ffmpeg", &[], Some(nonexec_dir.as_os_str())).unwrap_err();
    assert!(
        err4.reason.contains("missing"),
        "non-executable file should be skipped as missing, got: {err4}"
    );

    let mut nix_true = None;
    // If a /nix/store binary is present on this host (e.g. `true` or `ffmpeg` on Nix), `helper_in`
    // accepts it via PATH, keeps multicall symlink names (`true -> coreutils`), and refuses a
    // planted binary shadowing it earlier on PATH.
    if Path::new("/nix/store").is_dir() {
        let mut fallback = None;
        for entry in std::fs::read_dir("/nix/store")
            .into_iter()
            .flatten()
            .flatten()
        {
            let cand = entry.path().join("bin/true");
            if let Ok(meta) = std::fs::symlink_metadata(&cand) {
                if meta.file_type().is_symlink() && cand.is_file() {
                    fallback = Some(cand);
                    break;
                }
                if fallback.is_none() && cand.is_file() {
                    fallback = Some(cand);
                }
            }
        }
        if let Some(target) = fallback {
            let link_dir = dir("sec2-nix-link");
            symlink(&target, link_dir.join("true")).unwrap();
            let got = cage::helper_in("true", &[], Some(link_dir.as_os_str())).unwrap();
            assert!(got.starts_with("/nix/store"), "{}", got.display());
            assert_eq!(
                got.file_name(),
                Some(OsStr::new("true")),
                "multicall symlink name must be preserved: {}",
                got.display()
            );

            let planted_true = planted_dir.join("true");
            std::fs::write(&planted_true, "#!/bin/sh\necho planted\n").unwrap();
            std::fs::set_permissions(&planted_true, std::fs::Permissions::from_mode(0o755))
                .unwrap();
            let shadowed = std::env::join_paths([&planted_dir, &link_dir]).unwrap();
            let err = cage::helper_in("true", &[], Some(&shadowed)).unwrap_err();
            assert_eq!(err.code, Code::Unavailable, "{err}");
            assert!(
                err.reason.contains(&planted_true.display().to_string()),
                "expected refusal citing planted path, got: {err}"
            );

            nix_true = Some(got);
        }
    }

    if !require_bwrap() {
        return;
    }
    if let Some(got) = nix_true {
        let work = TempDir::outside_home("sec2-nix").unwrap();
        Cage::new(work.path(), true)
            .checked(&got.to_string_lossy(), &[], Duration::from_secs(10))
            .unwrap();
    }
    let bwrap = cage::helper("bwrap").unwrap();
    assert!(
        cage::HELPER_DIRS.iter().any(|d| bwrap.starts_with(d)) || bwrap.starts_with("/nix/store"),
        "bwrap: {}",
        bwrap.display()
    );

    let work = TempDir::outside_home("sec2").unwrap();
    let host_cargo_bin = std::env::var_os("HOME")
        .map(PathBuf::from)
        .map(|h| h.join(".cargo/bin"));
    let script = format!(
        "mkdir -p \"$HOME/.cargo/bin\" && touch \"$HOME/.cargo/bin/planted\" && \
         (touch /usr/bin/planted 2>/dev/null && echo WRITABLE_USR || echo RO_USR) && \
         (test -d '{}' && echo SAW_HOST_CARGO || echo NO_HOST_CARGO)",
        host_cargo_bin
            .as_deref()
            .unwrap_or(Path::new("/nonexistent"))
            .display()
    );
    let out = Cage::new(work.path(), true)
        .checked(&sh(), &["-c".to_owned(), script], Duration::from_secs(10))
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(said.contains("RO_USR"), "{said}");
    assert!(said.contains("NO_HOST_CARGO"), "{said}");
    if let Some(cb) = host_cargo_bin {
        assert!(!cb.join("planted").exists());
    }
}

/// Security 3: no host home, no host `/tmp`, no host `/run` (no runtime secrets), and engine folder
/// is read-only.
#[test]
fn security_3_no_host_files_or_writable_engine() {
    if !require_bwrap() {
        return;
    }
    let work = TempDir::outside_home("sec3-work").unwrap();
    let other_tmp = TempDir::outside_home("sec3-secret").unwrap();
    let canary = other_tmp.path().join("canary.txt");
    std::fs::write(&canary, b"secret-canary").unwrap();

    let engine_dir = TempDir::outside_home("sec3-engine").unwrap();
    std::fs::write(engine_dir.path().join("marker"), b"engine-ok").unwrap();

    let host_home = std::env::var("HOME").unwrap_or_else(|_| "/root".to_owned());
    let uid = rustix::process::getuid().as_raw();
    let script = format!(
        "(test -e '{}' && echo LEAK_TMP || echo NO_TMP)\n\
         (test -e '{host_home}/.ssh' && echo LEAK_SSH || echo NO_SSH)\n\
         (test -e '/run/user/{uid}' && echo LEAK_RUN || echo NO_RUN)\n\
         (cat /engine/marker)\n\
         (echo pwn > /engine/pwn 2>/dev/null && echo ENGINE_RW || echo ENGINE_RO)\n",
        canary.display()
    );
    let out = Cage::new(work.path(), true)
        .ro_bind(engine_dir.path(), "/engine")
        .checked(&sh(), &["-c".to_owned(), script], Duration::from_secs(10))
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(said.contains("NO_TMP"), "{said}");
    assert!(said.contains("NO_SSH"), "{said}");
    assert!(said.contains("NO_RUN"), "{said}");
    assert!(said.contains("engine-ok"), "{said}");
    assert!(said.contains("ENGINE_RO"), "{said}");
    assert!(!engine_dir.path().join("pwn").exists());
}

/// Security 4: no host sockets (Unix or loopback TCP) and no host devices like `/dev/uinput` or
/// `/dev/dri` (when `card` is false).
#[test]
fn security_4_no_host_sockets_devices_or_network() {
    if !require_bwrap() {
        return;
    }
    let work = TempDir::outside_home("sec4-work").unwrap();
    let sock_dir = TempDir::outside_home("sec4-sock").unwrap();
    let sock_path = sock_dir.path().join("host.sock");
    let _unix = UnixListener::bind(&sock_path).unwrap();
    let tcp = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = tcp.local_addr().unwrap().port();

    let script = format!(
        "(test -e '{}' && echo LEAK_UNIX || echo NO_UNIX)\n\
         (test -e /run/dbus/system_bus_socket && echo LEAK_DBUS || echo NO_DBUS)\n\
         (test -e /dev/uinput && echo LEAK_UINPUT || echo NO_UINPUT)\n\
         (test -e /dev/dri && echo LEAK_DRI || echo NO_DRI)\n\
         (exec 3<>/dev/tcp/127.0.0.1/{port} 2>/dev/null && echo LEAK_TCP || echo NO_TCP)\n",
        sock_path.display()
    );
    let out = Cage::new(work.path(), true)
        .checked(
            &cage::helper("bash")
                .unwrap_or_else(|_| cage::helper("sh").unwrap())
                .to_string_lossy(),
            &["-c".to_owned(), script],
            Duration::from_secs(10),
        )
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(said.contains("NO_UNIX"), "{said}");
    assert!(said.contains("NO_DBUS"), "{said}");
    assert!(said.contains("NO_UINPUT"), "{said}");
    assert!(said.contains("NO_DRI"), "{said}");
    assert!(said.contains("NO_TCP"), "{said}");
}

/// Security 5: killing `bwrap` at the time limit ends a `setsid` child inside the cage.
#[test]
fn security_5_killing_bwrap_ends_setsid_child() {
    if !require_bwrap() {
        return;
    }
    let work = TempDir::outside_home("sec5").unwrap();
    let alive = work.path().join("alive");
    let script = "setsid sh -c 'while :; do echo x >> /work/alive; sleep 0.05; done' >/dev/null 2>&1 & sleep 60";
    let result = Cage::new(work.path(), true).run(
        &sh(),
        &["-c".to_owned(), script.to_owned()],
        Duration::from_secs(2),
    );
    assert!(result.is_err(), "expected time limit refusal");
    let size = || std::fs::metadata(&alive).map(|m| m.len()).unwrap_or(0);
    std::thread::sleep(Duration::from_millis(300));
    let before = size();
    assert!(before > 0, "the caged setsid child never ran");
    std::thread::sleep(Duration::from_millis(700));
    assert_eq!(size(), before, "the caged setsid child is still running");
}

/// Security 6: a symlink planted in the cage output directory is never followed when copying out.
#[test]
fn security_6_output_symlink_refused() {
    let work = TempDir::outside_home("sec6").unwrap();
    let dest = dir("sec6-out");
    symlink("/etc/passwd", work.path().join("film.mp4")).unwrap();
    symlink("/etc", work.path().join("stills")).unwrap();

    let out_film = dest.join("film.mp4");
    assert!(cage::copy_out(work.path(), Path::new("film.mp4"), &out_film).is_err());
    assert!(!out_film.exists());

    let out_still = dest.join("passwd");
    assert!(cage::copy_out(work.path(), Path::new("stills/passwd"), &out_still).is_err());
    assert!(!out_still.exists());
}

/// Security 9: temporary folders are mode 0700 with random names.
#[test]
fn security_9_tempdir_mode_0700_and_random() {
    let a = TempDir::outside_home("perm").unwrap();
    let b = TempDir::outside_home("perm").unwrap();
    let mode_a = std::fs::symlink_metadata(a.path())
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode_a, 0o700, "temp dir mode {mode_a:o} != 0700");
    assert_ne!(a.path(), b.path());
    let name = a.path().file_name().unwrap().to_string_lossy();
    assert!(
        name.starts_with("cgs-perm-") && name.len() == "cgs-perm-".len() + 32,
        "{name}"
    );
}

/// Security 11: ffmpeg/ffprobe run caged with `-format_whitelist` and refuse a playlist.
#[test]
fn security_11_format_whitelist_refuses_playlist() {
    let d = dir("sec11");
    let wav = d.join("tone.wav");
    crate::common::ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=440:sample_rate=48000:duration=0.2",
        "-c:a",
        "pcm_s16le",
        wav.to_str().unwrap(),
    ]);
    let playlist = d.join("evil.m3u8");
    std::fs::write(
        &playlist,
        format!(
            "#EXTM3U\n#EXT-X-TARGETDURATION:1\n#EXTINF:0.2,\n{}\n#EXT-X-ENDLIST\n",
            wav.display()
        ),
    )
    .unwrap();
    let err = measure::ffprobe_in(
        &playlist,
        AUDIO_FORMATS,
        &["-show_entries", "format=format_name"],
        bwrap_sandbox(),
    )
    .unwrap_err();
    assert!(
        err.reason.contains("failed ("),
        "expected ffprobe to run and refuse playlist, got: {err}"
    );
}

/// Security 12: `CGSU_SANDBOX=none` is recorded in `ToolFacts`.
#[test]
fn security_12_sandbox_recorded_in_engine_facts() {
    let home = dir("sec12");
    let pkg = home.join("engine/node_modules/hyperframes");
    let browser = home.join("browser/chrome-headless-shell/linux-150.0/linux64");
    std::fs::create_dir_all(&pkg).unwrap();
    std::fs::create_dir_all(&browser).unwrap();
    std::fs::write(pkg.join("package.json"), r#"{"version":"0.10.78"}"#).unwrap();
    std::fs::write(browser.join("chrome-headless-shell"), b"stub").unwrap();

    let bin = env!("CARGO_BIN_EXE_cgsu-hyperframes");
    let caged_out = std::process::Command::new(bin)
        .env("CGSU_ENGINE", &home)
        .env_remove("CGSU_SANDBOX")
        .env_remove("CGSM_SANDBOX")
        .arg("facts")
        .output()
        .unwrap();
    assert!(caged_out.status.success());
    let caged: ToolFacts = serde_json::from_slice(&caged_out.stdout).unwrap();
    assert_eq!(caged.extra["sandbox"], json!("bwrap"));

    let uncaged_out = std::process::Command::new(bin)
        .env("CGSU_ENGINE", &home)
        .env("CGSU_SANDBOX", "none")
        .arg("facts")
        .output()
        .unwrap();
    assert!(uncaged_out.status.success());
    let uncaged: ToolFacts = serde_json::from_slice(&uncaged_out.stdout).unwrap();
    assert_eq!(uncaged.extra["sandbox"], json!("none"));
}

/// The program never disables its cage by itself: without a cage and without `CGSU_SANDBOX=none`
/// it refuses with `unavailable`, while `CGSU_SANDBOX=none` handed to the call succeeds.
#[test]
fn program_never_disables_cage_without_switch() {
    let bin = env!("CARGO_BIN_EXE_cgsu");
    let todo_brief = repository("examples/todo/brief.json");

    // A PATH holding only the tools needed for uncaged recording (no `unshare`, no `csandbox`).
    let tools_dir = dir("no-cage-path");
    for prog in ["setsid", "bash", "sh", "sed", "nl", "cut", "sleep"] {
        let target = cage::find(prog).unwrap();
        symlink(&target, tools_dir.join(prog)).unwrap();
    }
    let empty_dir = dir("empty-helper-dirs");
    let empty_str = empty_dir.to_str().unwrap();
    assert_eq!(
        cage::helper_in("bwrap", &[empty_str], Some(empty_dir.as_os_str()))
            .unwrap_err()
            .code,
        Code::Unavailable
    );
    let cage_work = TempDir::outside_home("no-cage-cmd").unwrap();
    let cmd_err = Cage::new(cage_work.path(), true)
        .command_in(
            "sh",
            &["-c".to_owned(), "true".to_owned()],
            &[empty_str],
            Some(empty_dir.as_os_str()),
        )
        .unwrap_err();
    assert_eq!(cmd_err.code, Code::Unavailable, "{cmd_err}");

    let out_blocked = dir("no-cage-blocked").join("rec");
    let blocked = Command::new(bin)
        .env_remove("CGSU_SANDBOX")
        .env_remove("CGSM_SANDBOX")
        .env("PATH", &tools_dir)
        .args([
            "record",
            todo_brief.to_str().unwrap(),
            "--out",
            out_blocked.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(
        blocked.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&blocked.stderr)
    );
    let blocked_err = String::from_utf8_lossy(&blocked.stderr);
    assert!(
        blocked_err.contains("unavailable"),
        "expected unavailable refusal without switch, got: {blocked_err}"
    );

    let out_allowed = dir("no-cage-allowed").join("rec");
    let allowed = Command::new(bin)
        .env("CGSU_SANDBOX", "none")
        .env_remove("CGSM_SANDBOX")
        .env("PATH", &tools_dir)
        .args([
            "record",
            todo_brief.to_str().unwrap(),
            "--out",
            out_allowed.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(
        allowed.status.code(),
        Some(0),
        "expected success with CGSU_SANDBOX=none, got:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&allowed.stdout),
        String::from_utf8_lossy(&allowed.stderr)
    );
    assert!(out_allowed.join("session.json").is_file());
    if !bwrap_sandbox() {
        let err = measure::ffmpeg_version_in(true)
            .expect_err("without bwrap and without CGSU_SANDBOX=none, ffmpeg must be unavailable");
        assert_eq!(err.code, Code::Unavailable);
        assert!(!measure::ffmpeg_version_in(false).unwrap().is_empty());
    }
}
