//! Media measurement and decoding via `cstt-cut` and caged `ffmpeg` / `ffprobe` (`crate::cage::Cage`).

use std::io::Read;
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::cage::{self, Cage};
use crate::process::{Output, TempDir};
use crate::{Refusal, Result};

pub const FFMPEG_LIMIT: Duration = Duration::from_secs(30 * 60);
pub const AUDIO_FORMATS: &str = "wav,mp3,flac,ogg,mov,aac,aiff,matroska";
pub const FILM_FORMATS: &str = "mov";
pub const PICTURE_FORMATS: &str = "mov,image2,png_pipe,mjpeg,jpeg_pipe";
pub const WAV_FORMATS: &str = "wav";

pub struct Ffmpeg {
    sandbox: bool,
    verbose: &'static str,
    nostats: bool,
    pre_args: Vec<String>,
    inputs: Vec<(std::path::PathBuf, String)>,
    post_args: Vec<String>,
}

impl Default for Ffmpeg {
    fn default() -> Self {
        Self::new()
    }
}

impl Ffmpeg {
    pub fn new() -> Self {
        Ffmpeg {
            sandbox: cage::sandbox_enabled(),
            verbose: "error",
            nostats: false,
            pre_args: Vec::new(),
            inputs: Vec::new(),
            post_args: Vec::new(),
        }
    }

    pub fn sandbox(mut self, sandbox: bool) -> Self {
        self.sandbox = sandbox;
        self
    }

    pub fn verbose(mut self, level: &'static str) -> Self {
        self.verbose = level;
        self
    }

    pub fn nostats(mut self) -> Self {
        self.nostats = true;
        self
    }

    pub fn pre_args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.pre_args.extend(args.into_iter().map(Into::into));
        self
    }

    pub fn input(mut self, path: &Path, formats: &str) -> Self {
        self.inputs.push((path.to_owned(), formats.to_owned()));
        self
    }

    pub fn arg(mut self, arg: impl Into<String>) -> Self {
        self.post_args.push(arg.into());
        self
    }

    pub fn args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.post_args.extend(args.into_iter().map(Into::into));
        self
    }

    fn build(&self, work: &Path) -> Result<(Cage, String, Vec<String>)> {
        let bin = cage::helper("ffmpeg")?.to_string_lossy().into_owned();
        let sandbox = self.sandbox;
        let mut cage = Cage::new(work, sandbox);
        let mut args = vec![
            "-hide_banner".to_owned(),
            "-nostdin".to_owned(),
            "-y".to_owned(),
            "-v".to_owned(),
            self.verbose.to_owned(),
            "-filter_threads".to_owned(),
            "1".to_owned(),
            "-filter_complex_threads".to_owned(),
            "1".to_owned(),
        ];
        if self.nostats {
            args.push("-nostats".to_owned());
        }
        args.extend(self.pre_args.iter().cloned());
        for (i, (host, formats)) in self.inputs.iter().enumerate() {
            let abs = std::path::absolute(host)
                .map_err(|e| Refusal::unavailable(format!("{}: {e}", host.display())))?;
            let guest = if sandbox {
                let g = format!("/in/i{i}");
                cage = cage.ro_bind(&abs, &g);
                g
            } else {
                abs.to_string_lossy().into_owned()
            };
            args.extend([
                "-protocol_whitelist".to_owned(),
                "file".to_owned(),
                "-format_whitelist".to_owned(),
                formats.clone(),
                "-i".to_owned(),
                guest,
            ]);
        }
        args.extend(self.post_args.iter().cloned());
        Ok((cage, bin, args))
    }

    pub fn run_to(&self, out_name: &str, out: &Path) -> Result<Output> {
        let work = TempDir::new("ffmpeg")?;
        let (cage, bin, mut args) = self.build(work.path())?;
        args.push(cage.work_path(out_name));
        let output = cage.checked(&bin, &args, FFMPEG_LIMIT)?;
        cage::copy_out(work.path(), Path::new(out_name), out)?;
        Ok(output)
    }

    pub fn run_null(&self) -> Result<Output> {
        let work = TempDir::new("ffmpeg")?;
        let (cage, bin, mut args) = self.build(work.path())?;
        args.extend(["-f".to_owned(), "null".to_owned(), "-".to_owned()]);
        cage.checked(&bin, &args, FFMPEG_LIMIT)
    }
}

pub fn ffmpeg_version_in(sandbox: bool) -> Result<String> {
    let work = TempDir::new("ffver")?;
    let bin = cage::helper("ffmpeg")?.to_string_lossy().into_owned();
    let output =
        Cage::new(work.path(), sandbox).checked(&bin, &["-version".to_owned()], FFMPEG_LIMIT)?;
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(2))
        .unwrap_or("unknown")
        .to_owned())
}

pub fn ffmpeg_version() -> Result<String> {
    ffmpeg_version_in(cage::sandbox_enabled())
}

pub fn ffprobe_in(path: &Path, formats: &str, args: &[&str], sandbox: bool) -> Result<Value> {
    let work = TempDir::new("probe")?;
    let bin = cage::helper("ffprobe")?.to_string_lossy().into_owned();
    let abs = std::path::absolute(path)
        .map_err(|e| Refusal::unavailable(format!("{}: {e}", path.display())))?;
    let mut cage = Cage::new(work.path(), sandbox);
    let guest = if sandbox {
        cage = cage.ro_bind(&abs, "/in/media");
        "/in/media".to_owned()
    } else {
        abs.to_string_lossy().into_owned()
    };
    let mut full: Vec<String> = vec![
        "-v".to_owned(),
        "error".to_owned(),
        "-protocol_whitelist".to_owned(),
        "file".to_owned(),
        "-format_whitelist".to_owned(),
        formats.to_owned(),
        "-of".to_owned(),
        "json".to_owned(),
    ];
    full.extend(args.iter().map(|a| (*a).to_owned()));
    full.push(guest);
    let output = cage.checked(&bin, &full, FFMPEG_LIMIT)?;
    serde_json::from_slice(&output.stdout)
        .map_err(|e| Refusal::unavailable(format!("ffprobe: {e}")))
}

pub fn ffprobe(path: &Path, formats: &str, args: &[&str]) -> Result<Value> {
    ffprobe_in(path, formats, args, cage::sandbox_enabled())
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Picture {
    pub codec: String,
    pub pixel_format: String,
    pub range: String,
    pub space: String,
    pub transfer: String,
    pub primaries: String,
    pub width: u32,
    pub height: u32,
    pub rate: String,
    pub frames: u64,
}

pub fn picture_in(path: &Path, sandbox: bool) -> Result<Picture> {
    let report = ffprobe_in(
        path,
        PICTURE_FORMATS,
        &[
            "-select_streams",
            "v:0",
            "-count_frames",
            "-show_entries",
            "stream=codec_name,pix_fmt,color_range,color_space,color_transfer,color_primaries,width,height,r_frame_rate,nb_read_frames",
        ],
        sandbox,
    )?;
    let s = &report["streams"][0];
    let word = |name: &str| s[name].as_str().unwrap_or_default().to_owned();
    let size = |name: &str| {
        s[name]
            .as_u64()
            .and_then(|v| u32::try_from(v).ok())
            .unwrap_or(0)
    };
    Ok(Picture {
        codec: word("codec_name"),
        pixel_format: word("pix_fmt"),
        range: word("color_range"),
        space: word("color_space"),
        transfer: word("color_transfer"),
        primaries: word("color_primaries"),
        width: size("width"),
        height: size("height"),
        rate: word("r_frame_rate"),
        frames: word("nb_read_frames").parse().unwrap_or(0),
    })
}

pub fn picture(path: &Path) -> Result<Picture> {
    picture_in(path, cage::sandbox_enabled())
}

pub fn pts_monotonic_in(path: &Path, sandbox: bool) -> Result<bool> {
    let report = ffprobe_in(
        path,
        FILM_FORMATS,
        &["-select_streams", "v:0", "-show_entries", "packet=pts"],
        sandbox,
    )?;
    let Some(packets) = report["packets"].as_array() else {
        return Ok(false);
    };
    let mut prev: Option<i64> = None;
    let mut pts_list = Vec::with_capacity(packets.len());
    for pkt in packets {
        let Some(p) = pkt["pts"].as_i64() else {
            return Ok(false);
        };
        pts_list.push(p);
    }
    pts_list.sort_unstable();
    for p in pts_list {
        if prev.is_some_and(|last| p <= last) {
            return Ok(false);
        }
        prev = Some(p);
    }
    Ok(prev.is_some())
}

pub fn pts_monotonic(path: &Path) -> Result<bool> {
    pts_monotonic_in(path, cage::sandbox_enabled())
}

fn decode_rgb_frames(
    path: &Path,
    width: usize,
    height: usize,
    sandbox: bool,
) -> Result<Vec<Vec<u8>>> {
    let dir = TempDir::new("frames")?;
    let raw = dir.path().join("frames.rgb");
    Ffmpeg::new()
        .sandbox(sandbox)
        .input(path, FILM_FORMATS)
        .args([
            "-map",
            "0:v:0",
            "-vf",
            &format!("scale={width}:{height}:flags=area,format=rgb24"),
            "-fps_mode",
            "passthrough",
            "-f",
            "rawvideo",
        ])
        .run_to("frames.rgb", &raw)?;
    let io = |e: std::io::Error| Refusal::unavailable(format!("reading the frames: {e}"));
    let mut file = std::io::BufReader::new(std::fs::File::open(&raw).map_err(io)?);
    let frame_bytes = width * height * 3;
    let mut frames = Vec::new();
    loop {
        let mut frame = vec![0_u8; frame_bytes];
        match file.read_exact(&mut frame) {
            Ok(()) => frames.push(frame),
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(frames),
            Err(e) => return Err(io(e)),
        }
    }
}

pub fn longest_empty_in(path: &Path, sandbox: bool) -> Result<u64> {
    const WIDTH: usize = 320;
    const HEIGHT: usize = 180;
    const SPREAD: u8 = 4;
    let (mut longest, mut run) = (0_u64, 0_u64);
    for frame in decode_rgb_frames(path, WIDTH, HEIGHT, sandbox)? {
        let (mut low, mut high) = ([u8::MAX; 3], [0_u8; 3]);
        for pixel in frame.as_chunks::<3>().0 {
            for c in 0..3 {
                low[c] = low[c].min(pixel[c]);
                high[c] = high[c].max(pixel[c]);
            }
        }
        run = if (0..3).all(|c| high[c] - low[c] <= SPREAD) {
            run + 1
        } else {
            0
        };
        longest = longest.max(run);
    }
    Ok(longest)
}

pub fn longest_empty(path: &Path) -> Result<u64> {
    longest_empty_in(path, cage::sandbox_enabled())
}

fn frame_luma(rgb: &[u8]) -> Vec<f32> {
    rgb.as_chunks::<3>()
        .0
        .iter()
        .map(|p| 0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2]))
        .collect()
}

pub fn detect_flicker_in(path: &Path, cut_frames: &[u64], sandbox: bool) -> Result<Option<u64>> {
    const W: usize = 160;
    const H: usize = 90;
    const CELL_W: usize = 10;
    const CELL_H: usize = 10;
    let lumas: Vec<Vec<f32>> = decode_rgb_frames(path, W, H, sandbox)?
        .into_iter()
        .map(|f| frame_luma(&f))
        .collect();
    if lumas.len() < 3 {
        return Ok(None);
    }
    for n in 1..(lumas.len() - 1) {
        if cut_frames.contains(&(n as u64)) || cut_frames.contains(&((n + 1) as u64)) {
            continue;
        }
        let prev = &lumas[n - 1];
        let curr = &lumas[n];
        let next = &lumas[n + 1];
        for cy in 0..9 {
            for cx in 0..16 {
                let mut agreed = 0_usize;
                let mut diverged = 0_usize;
                for dy in 0..CELL_H {
                    let row = (cy * CELL_H + dy) * W + cx * CELL_W;
                    for dx in 0..CELL_W {
                        let idx = row + dx;
                        if (prev[idx] - next[idx]).abs() <= 6.0 {
                            agreed += 1;
                            let mid = 0.5 * (prev[idx] + next[idx]);
                            if (curr[idx] - mid).abs() > 12.0 {
                                diverged += 1;
                            }
                        }
                    }
                }
                if agreed >= 60 && diverged > (CELL_W * CELL_H * 60) / 100 {
                    return Ok(Some(n as u64));
                }
            }
        }
    }
    Ok(None)
}

pub fn detect_flicker(path: &Path, cut_frames: &[u64]) -> Result<Option<u64>> {
    detect_flicker_in(path, cut_frames, cage::sandbox_enabled())
}

pub fn detect_frame_jump_in(path: &Path, cut_frames: &[u64], sandbox: bool) -> Result<Option<u64>> {
    const W: usize = 160;
    const H: usize = 90;
    let lumas: Vec<Vec<f32>> = decode_rgb_frames(path, W, H, sandbox)?
        .into_iter()
        .map(|f| frame_luma(&f))
        .collect();
    if lumas.len() < 4 {
        return Ok(None);
    }
    let diffs: Vec<f64> = lumas
        .windows(2)
        .map(|w| {
            let sum: f64 = w[0]
                .iter()
                .zip(&w[1])
                .map(|(a, b)| f64::from((a - b).abs()))
                .sum();
            sum / w[0].len() as f64
        })
        .collect();
    for (i, &m_i) in diffs.iter().enumerate() {
        let frame_idx = (i + 1) as u64;
        if cut_frames.contains(&frame_idx) {
            continue;
        }
        let lo = i.saturating_sub(8);
        let hi = (i + 8).min(diffs.len() - 1);
        let mut active: Vec<f64> = (lo..=hi)
            .filter(|&j| j != i)
            .map(|j| diffs[j])
            .filter(|&d| d > 0.1)
            .collect();
        if active.is_empty() {
            if m_i > 12.0 {
                return Ok(Some(frame_idx));
            }
            continue;
        }
        active.sort_by(f64::total_cmp);
        let base = active[active.len() / 2];
        if m_i > 4.0 * base + 2.0 && m_i > 6.0 {
            return Ok(Some(frame_idx));
        }
    }
    Ok(None)
}

pub fn detect_frame_jump(path: &Path, cut_frames: &[u64]) -> Result<Option<u64>> {
    detect_frame_jump_in(path, cut_frames, cage::sandbox_enabled())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CadenceCheck {
    Measured,
    Static(String),
    Violation(String),
}

pub fn check_cadence_in(path: &Path, cadence_step: u32, sandbox: bool) -> Result<CadenceCheck> {
    if cadence_step <= 1 {
        return Ok(CadenceCheck::Static(
            "cadence step <= 1 needs no multi-frame cadence check".to_owned(),
        ));
    }
    const W: usize = 160;
    const H: usize = 90;
    let lumas: Vec<Vec<f32>> = decode_rgb_frames(path, W, H, sandbox)?
        .into_iter()
        .map(|f| frame_luma(&f))
        .collect();
    if lumas.len() < (cadence_step as usize) * 2 {
        return Ok(CadenceCheck::Static(format!(
            "clip has only {} frames, too short to verify {cadence_step}-frame cadence",
            lumas.len()
        )));
    }
    let active: Vec<usize> = lumas
        .windows(2)
        .enumerate()
        .filter_map(|(i, w)| {
            let mean: f64 = w[0]
                .iter()
                .zip(&w[1])
                .map(|(a, b)| f64::from((a - b).abs()))
                .sum::<f64>()
                / w[0].len() as f64;
            (mean > 0.5).then_some(i + 1)
        })
        .collect();
    if active.len() < 2 {
        return Ok(CadenceCheck::Static(
            "video is static across frames; cadence unmeasured".to_owned(),
        ));
    }
    let short_gaps = active
        .windows(2)
        .filter(|w| (w[1] - w[0]) < cadence_step as usize)
        .count();
    let total_gaps = active.len() - 1;
    if short_gaps * 5 > total_gaps {
        return Ok(CadenceCheck::Violation(format!(
            "{short_gaps} of {total_gaps} active frame transitions moved faster than {cadence_step}-frame cadence"
        )));
    }
    Ok(CadenceCheck::Measured)
}

pub fn check_cadence(path: &Path, cadence_step: u32) -> Result<CadenceCheck> {
    check_cadence_in(path, cadence_step, cage::sandbox_enabled())
}

pub fn is_riff_wav(path: &Path) -> Result<bool> {
    let mut file = std::fs::File::open(path)
        .map_err(|e| Refusal::invalid(format!("open {}: {e}", path.display())))?;
    let mut head = [0_u8; 12];
    let n = file
        .read(&mut head)
        .map_err(|e| Refusal::invalid(format!("read {}: {e}", path.display())))?;
    Ok(n == 12 && &head[0..4] == b"RIFF" && &head[8..12] == b"WAVE")
}

pub fn decode_to_wav_in(path: &Path, formats: &str, out_wav: &Path, sandbox: bool) -> Result<()> {
    Ffmpeg::new()
        .sandbox(sandbox)
        .input(path, formats)
        .args([
            "-map",
            "0:a:0",
            "-vn",
            "-c:a",
            "pcm_f32le",
            "-ar",
            "48000",
            "-threads",
            "1",
            "-fflags",
            "+bitexact",
        ])
        .run_to("decoded.wav", out_wav)?;
    Ok(())
}

pub fn stereo_side_to_mid_ratio_in(path: &Path, sandbox: bool) -> Result<Option<f64>> {
    let wav_bytes = if is_riff_wav(path)? {
        std::fs::read(path)
            .map_err(|e| Refusal::unavailable(format!("reading {}: {e}", path.display())))?
    } else {
        if !has_audio_in(path, sandbox)? {
            return Ok(None);
        }
        let dir = TempDir::new("stereo")?;
        let wav = dir.path().join("audio.wav");
        decode_to_wav_in(path, FILM_FORMATS, &wav, sandbox)?;
        std::fs::read(&wav)
            .map_err(|e| Refusal::unavailable(format!("reading decoded audio: {e}")))?
    };
    let (info, samples) = cstt_cut::wav::decode_bytes(&wav_bytes)
        .map_err(|e| Refusal::invalid(format!("decode wav {}: {e}", path.display())))?;
    let (mut mid_sq, mut side_sq, mut count) = (0.0_f64, 0.0_f64, 0_u64);
    match info.channels {
        1 => {
            for &m in &samples {
                mid_sq += m * m;
                count += 1;
            }
        }
        2 => {
            for pair in samples.as_chunks::<2>().0 {
                let l = pair[0];
                let r = pair[1];
                let m = 0.5 * (l + r);
                let s = 0.5 * (l - r);
                mid_sq += m * m;
                side_sq += s * s;
                count += 1;
            }
        }
        other => {
            return Err(Refusal::invalid(format!(
                "unsupported channel count {other} in {}",
                path.display()
            )));
        }
    }
    if count == 0 || mid_sq <= 1e-12 {
        return Ok(None);
    }
    Ok(Some((side_sq / mid_sq).sqrt()))
}

pub fn stereo_side_to_mid_ratio(path: &Path) -> Result<Option<f64>> {
    stereo_side_to_mid_ratio_in(path, cage::sandbox_enabled())
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Loudness {
    pub integrated: Option<f64>,
    pub true_peak: Option<f64>,
}

pub fn has_audio_in(path: &Path, sandbox: bool) -> Result<bool> {
    let report = ffprobe_in(
        path,
        FILM_FORMATS,
        &["-select_streams", "a", "-show_entries", "stream=index"],
        sandbox,
    )?;
    Ok(report["streams"].as_array().is_some_and(|s| !s.is_empty()))
}

pub fn has_audio(path: &Path) -> Result<bool> {
    has_audio_in(path, cage::sandbox_enabled())
}

pub fn loudness_in(path: &Path, sandbox: bool) -> Result<Loudness> {
    let facts = if is_riff_wav(path)? {
        cstt_cut::measure_file(path)
            .map_err(|e| Refusal::invalid(format!("cstt-cut measure {}: {e}", path.display())))?
    } else {
        let dir = TempDir::new("loudness")?;
        let wav = dir.path().join("audio.wav");
        decode_to_wav_in(path, AUDIO_FORMATS, &wav, sandbox)?;
        cstt_cut::measure_file(&wav)
            .map_err(|e| Refusal::invalid(format!("cstt-cut measure {}: {e}", path.display())))?
    };
    Ok(Loudness {
        integrated: facts.integrated_lufs,
        true_peak: facts.true_peak_dbtp,
    })
}

pub fn loudness(path: &Path) -> Result<Loudness> {
    loudness_in(path, cage::sandbox_enabled())
}

fn timestamp(text: &str) -> Option<f64> {
    let (clock, millis) = text.split_once('.')?;
    let digits = |s: &str, n: std::ops::RangeInclusive<usize>| {
        (n.contains(&s.len()) && s.bytes().all(|c| c.is_ascii_digit()))
            .then(|| s.parse::<u32>().ok())
            .flatten()
    };
    let parts: Vec<&str> = clock.split(':').collect();
    let (hours, minutes, seconds) = match parts.as_slice() {
        [m, s] => (0, digits(m, 2..=2)?, digits(s, 2..=2)?),
        [h, m, s] => (digits(h, 2..=9)?, digits(m, 2..=2)?, digits(s, 2..=2)?),
        _ => return None,
    };
    let millis = digits(millis, 3..=3)?;
    (minutes < 60 && seconds < 60).then(|| {
        f64::from(hours) * 3600.0 + f64::from(minutes * 60 + seconds) + f64::from(millis) / 1000.0
    })
}

pub fn check_vtt(text: &str, seconds: f64) -> std::result::Result<(), String> {
    let text = text
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let mut blocks = text
        .split("\n\n")
        .map(|b| b.trim_matches('\n'))
        .filter(|b| !b.is_empty());
    let header = blocks.next().unwrap_or_default();
    let first = header.lines().next().unwrap_or_default();
    if !(first == "WEBVTT" || first.starts_with("WEBVTT ") || first.starts_with("WEBVTT\t")) {
        return Err("the first line is not WEBVTT".to_owned());
    }
    if header.contains("-->") {
        return Err("a blank line follows the header".to_owned());
    }
    let mut cues = 0;
    let mut last_start = 0.0;
    for block in blocks {
        if ["NOTE", "STYLE", "REGION"]
            .iter()
            .any(|w| block.starts_with(w))
        {
            continue;
        }
        let mut lines = block.lines();
        let mut timing = lines.next().unwrap_or_default();
        if !timing.contains("-->") {
            timing = lines.next().unwrap_or_default();
        }
        let (start, rest) = timing
            .split_once("-->")
            .ok_or_else(|| format!("a block without a cue timing: {timing:?}"))?;
        let start = timestamp(start.trim()).ok_or_else(|| format!("no time: {start:?}"))?;
        let end = rest.split_whitespace().next().unwrap_or_default();
        let end = timestamp(end).ok_or_else(|| format!("no time: {end:?}"))?;
        if end <= start || start < last_start {
            return Err(format!(
                "cue at {start} s: it ends after it starts, in order"
            ));
        }
        if end > seconds + 0.001 {
            return Err(format!("a cue ends at {end} s, the film at {seconds} s"));
        }
        if lines.next().is_none() {
            return Err(format!("cue at {start} s has no text"));
        }
        last_start = start;
        cues += 1;
    }
    if cues == 0 {
        return Err("no cue".to_owned());
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq)]
pub struct VttCue {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

pub fn parse_vtt_cues(text: &str) -> std::result::Result<Vec<VttCue>, String> {
    let text = text
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let mut blocks = text
        .split("\n\n")
        .map(|b| b.trim_matches('\n'))
        .filter(|b| !b.is_empty());
    let header = blocks.next().unwrap_or_default();
    let first = header.lines().next().unwrap_or_default();
    if !(first == "WEBVTT" || first.starts_with("WEBVTT ") || first.starts_with("WEBVTT\t")) {
        return Err("the first line is not WEBVTT".to_owned());
    }
    let mut cues = Vec::new();
    for block in blocks {
        if ["NOTE", "STYLE", "REGION"]
            .iter()
            .any(|w| block.starts_with(w))
        {
            continue;
        }
        let mut lines = block.lines();
        let mut timing = lines.next().unwrap_or_default();
        if !timing.contains("-->") {
            timing = lines.next().unwrap_or_default();
        }
        let (start_s, rest) = timing
            .split_once("-->")
            .ok_or_else(|| format!("a block without a cue timing: {timing:?}"))?;
        let start = timestamp(start_s.trim()).ok_or_else(|| format!("no time: {start_s:?}"))?;
        let end_s = rest.split_whitespace().next().unwrap_or_default();
        let end = timestamp(end_s).ok_or_else(|| format!("no time: {end_s:?}"))?;
        if end <= start {
            return Err(format!("cue at {start} s: ends before it starts"));
        }
        let body: Vec<&str> = lines.collect();
        if body.is_empty() {
            return Err(format!("cue at {start} s has no text"));
        }
        cues.push(VttCue {
            start,
            end,
            text: body.join("\n"),
        });
    }
    Ok(cues)
}

pub fn format_vtt_cues(cues: &[VttCue]) -> String {
    let stamp = |t: f64| {
        let ms = (t * 1000.0).round() as u64;
        format!(
            "{:02}:{:02}:{:02}.{:03}",
            ms / 3_600_000,
            ms / 60_000 % 60,
            ms / 1000 % 60,
            ms % 1000
        )
    };
    let mut out = "WEBVTT\n".to_owned();
    for c in cues {
        out.push_str(&format!(
            "\n{} --> {}\n{}\n",
            stamp(c.start),
            stamp(c.end),
            c.text
        ));
    }
    out
}
