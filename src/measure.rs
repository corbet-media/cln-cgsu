//! What this kitchen holds against a finished film: that its frames follow each other, what counts
//! as a jump or as the wrong cadence, and how its sound is decoded. The calls of `ffmpeg` and
//! `ffprobe` and what every maker of films measures are [`cgs::film`].

use std::path::Path;

pub use cgs::film::{
    AUDIO_FORMATS, FFMPEG_LIMIT, FILM_FORMATS, Ffmpeg, FrameProbe, Loudness, PICTURE_FORMATS,
    Picture, WAV_FORMATS, detect_flicker_in, ffmpeg_version_in, ffprobe_in, has_audio_in,
    is_riff_wav, longest_empty_in, picture_in,
};
use cgs::film::{frame_steps, lumas_in, side_to_mid, video_pts_in};
use cgs::process::TempDir;

use crate::{Refusal, Result};

/// Whether the video packets have timestamps, each later than the one before.
pub fn pts_monotonic_in(path: &Path, sandbox: bool) -> Result<bool> {
    let pts = video_pts_in(path, sandbox)?;
    Ok(pts.is_some_and(|pts| !pts.is_empty() && pts.windows(2).all(|w| w[0] < w[1])))
}

pub fn detect_frame_jump_in(path: &Path, cut_frames: &[u64], sandbox: bool) -> Result<Option<u64>> {
    const W: usize = 160;
    const H: usize = 90;
    let lumas = lumas_in(path, W, H, sandbox)?;
    if lumas.len() < 4 {
        return Ok(None);
    }
    let diffs = frame_steps(&lumas);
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
    let lumas = lumas_in(path, W, H, sandbox)?;
    if lumas.len() < (cadence_step as usize) * 2 {
        return Ok(CadenceCheck::Static(format!(
            "clip has only {} frames, too short to verify {cadence_step}-frame cadence",
            lumas.len()
        )));
    }
    let active: Vec<usize> = frame_steps(&lumas)
        .into_iter()
        .enumerate()
        .filter_map(|(i, mean)| (mean > 0.5).then_some(i + 1))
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
        let dir = TempDir::outside_home("stereo")?;
        let wav = dir.path().join("audio.wav");
        decode_to_wav_in(path, FILM_FORMATS, &wav, sandbox)?;
        std::fs::read(&wav)
            .map_err(|e| Refusal::unavailable(format!("reading decoded audio: {e}")))?
    };
    let (info, samples) = cstt_cut::wav::decode_bytes(&wav_bytes)
        .map_err(|e| Refusal::invalid(format!("decode wav {}: {e}", path.display())))?;
    side_to_mid(path, info.channels, &samples)
}

pub fn loudness_in(path: &Path, sandbox: bool) -> Result<Loudness> {
    let facts = if is_riff_wav(path)? {
        cstt_cut::measure_file(path)
            .map_err(|e| Refusal::invalid(format!("cstt-cut measure {}: {e}", path.display())))?
    } else {
        let dir = TempDir::outside_home("loudness")?;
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
