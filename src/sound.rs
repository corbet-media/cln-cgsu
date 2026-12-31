//! Audio cue validation, stereo width conditioning, and `cstt-cut` timeline mixing.
//!
//! Reads WAV inputs directly with `cstt-cut` (falling back to caged `ffmpeg`/`ffprobe`
//! only for non-WAV formats and final MP4 container muxing), executes `cstt_cut::execute`
//! with sample-exact placement, fades, stereo width, and BS.1770 loudness normalization.

use std::path::{Path, PathBuf};

use cstt_cut::cutlist::{
    CONTRACT as CUTLIST_CONTRACT, CutList, FadeCurve, LoudnessTarget, Piece, RatePolicy, Time,
    Track, TrackKind, TrackRole,
};
use cstt_cut::wav::{SampleFormat, WavReader, decode_bytes, encode_bytes};
use serde::{Deserialize, Serialize};

use crate::brief::SoundEntry;
use crate::cage;
use crate::measure::{self, AUDIO_FORMATS, FILM_FORMATS, Ffmpeg, Loudness, WAV_FORMATS};
use crate::style::{ResolvedDemoStyle, StereoWidth};
use crate::{Refusal, Result};
use cgs::process::TempDir;

const TIMELINE_RATE: u32 = 48_000;

const FORMATS: [&str; 8] = [
    "wav", "mp3", "flac", "ogg", "mov", "aac", "aiff", "matroska",
];

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundReport {
    pub gain_db: f64,
    pub kept_peak: bool,
    pub loudness: Loudness,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundCue {
    pub role: String,
    pub from_s: f64,
    pub at_s: Vec<f64>,
    pub duration_s: f64,
    pub gain_db: f64,
    pub fade_in_s: f64,
    pub fade_out_s: f64,
    pub stereo_width: StereoWidth,
    pub target_lufs: f64,
}

fn length(path: &Path, role: &str, sandbox: bool) -> Result<f64> {
    let no = |why: &str| Refusal::invalid(format!("sound {role}: {why}"));
    if measure::is_riff_wav(path)? {
        let reader = WavReader::open(path).map_err(|e| no(&format!("unreadable WAV: {e}")))?;
        let info = reader.info();
        if info.channels == 0 || info.channels > 2 {
            return Err(no(&format!(
                "unsupported WAV channel count {} (expected 1 or 2)",
                info.channels
            )));
        }
        if info.sample_rate == 0 || info.total_frames == 0 {
            return Err(no("empty WAV audio stream"));
        }
        return Ok(info.total_frames as f64 / f64::from(info.sample_rate));
    }
    let report = measure::ffprobe_in(
        path,
        AUDIO_FORMATS,
        &[
            "-show_entries",
            "format=format_name,duration:stream=codec_type",
        ],
        sandbox,
    )
    .map_err(|_| {
        no("not a readable sound file; provide wav, mp3, flac, ogg, m4a, aac, aiff or webm")
    })?;
    let format = report["format"]["format_name"].as_str().unwrap_or_default();
    if !format.split(',').any(|f| FORMATS.contains(&f)) {
        return Err(no(
            "unsupported container; provide wav, mp3, flac, ogg, m4a, aac, aiff or webm",
        ));
    }
    if !report["streams"]
        .as_array()
        .is_some_and(|s| s.iter().any(|s| s["codec_type"] == "audio"))
    {
        return Err(no(
            "no audio stream found; provide an audio file with at least one audio stream",
        ));
    }
    report["format"]["duration"]
        .as_str()
        .and_then(|d| d.parse().ok())
        .ok_or_else(|| {
            no("duration is missing from container metadata; re-encode to wav or flac so length is known")
        })
}

/// Validates audio inputs (container readability and `from` bounds) before running paid parts.
pub fn validate_inputs_in(entries: &[(SoundEntry, PathBuf)], sandbox: bool) -> Result<()> {
    for (entry, path) in entries {
        let len = length(path, &entry.role, sandbox)?;
        if len - entry.from <= 0.0 {
            return Err(Refusal::invalid(format!(
                "sound {}: file is {len:.3} s long and ends before `from` ({} s); lower `from` below {len:.3}",
                entry.role, entry.from
            )));
        }
    }
    Ok(())
}

pub fn validate_inputs(entries: &[(SoundEntry, PathBuf)]) -> Result<()> {
    validate_inputs_in(entries, cage::sandbox_enabled())
}

/// Validates audio files and timestamps, resolving cut-list cues for `cstt-cut`.
pub fn prepare_cues_in(
    entries: &[(SoundEntry, PathBuf)],
    seconds: f64,
    target_lufs: f64,
    style: &ResolvedDemoStyle,
    sandbox: bool,
) -> Result<Vec<SoundCue>> {
    validate_inputs_in(entries, sandbox)?;
    let beat = (style.motion.audio_sync == "beat-locked")
        .then_some(style.sound.beat_seconds)
        .flatten()
        .filter(|b| b.is_finite() && *b > 0.0);

    let total_ms = ((seconds * 1000.0).round().max(1.0)) as u64;
    let mut cues = Vec::with_capacity(entries.len());
    for (entry, path) in entries {
        let len = length(path, &entry.role, sandbox)?;
        let avail = len - entry.from;
        let mut resolved_at = Vec::with_capacity(entry.at.len());
        for &raw_at in &entry.at {
            if !raw_at.is_finite() || raw_at < 0.0 || raw_at >= seconds {
                return Err(Refusal::invalid(format!(
                    "sound {}: cue timestamp {raw_at:.3} s is outside film duration 0..{seconds:.3} s",
                    entry.role
                )));
            }
            let snapped = match beat {
                Some(b) => {
                    let s = (raw_at / b).round() * b;
                    if s < seconds { s.max(0.0) } else { raw_at }
                }
                None => raw_at,
            };
            let rounded = (snapped * 1000.0).round() / 1000.0;
            let at_ms = (rounded * 1000.0).round().max(0.0) as u64;
            if at_ms >= total_ms {
                return Err(Refusal::invalid(format!(
                    "sound {}: cue timestamp {raw_at:.3} s rounds to film end ({:.3} s)",
                    entry.role,
                    total_ms as f64 / 1000.0
                )));
            }
            resolved_at.push(rounded);
        }
        cues.push(SoundCue {
            role: entry.role.clone(),
            from_s: entry.from,
            at_s: resolved_at,
            duration_s: avail,
            gain_db: entry.gain,
            fade_in_s: if entry.fade_in > 0.0 {
                entry.fade_in
            } else {
                style.sound.default_fade_in_s
            },
            fade_out_s: if entry.fade_out > 0.0 {
                entry.fade_out
            } else {
                style.sound.default_fade_out_s
            },
            stereo_width: style.sound.stereo_width,
            target_lufs,
        });
    }
    Ok(cues)
}

pub fn prepare_cues(
    entries: &[(SoundEntry, PathBuf)],
    seconds: f64,
    target_lufs: f64,
    style: &ResolvedDemoStyle,
) -> Result<Vec<SoundCue>> {
    prepare_cues_in(
        entries,
        seconds,
        target_lufs,
        style,
        cage::sandbox_enabled(),
    )
}

/// Mixes all ordered sound cues via `cstt-cut` and muxes the finished audio into `out`.
#[allow(clippy::too_many_arguments)]
pub fn mix_and_join_in(
    entries: &[(SoundEntry, PathBuf)],
    cues: &[SoundCue],
    total_seconds: f64,
    target_lufs: f64,
    stereo_width: StereoWidth,
    silent_film: &Path,
    out_film: &Path,
    sandbox: bool,
) -> Result<SoundReport> {
    let tmp = TempDir::outside_home("cstt-mix")?;
    let total_ms = ((total_seconds * 1000.0).round().max(1.0)) as u64;
    let mut tracks = Vec::with_capacity(cues.len() + 1);
    let mut pieces = Vec::new();
    let mut max_end_ms = 0_u64;

    for (i, ((entry, src_path), cue)) in entries.iter().zip(cues.iter()).enumerate() {
        let wav_path = if measure::is_riff_wav(src_path)? {
            src_path.clone()
        } else {
            let decoded = tmp.path().join(format!("decoded-{i}.wav"));
            measure::decode_to_wav_in(src_path, AUDIO_FORMATS, &decoded, sandbox)?;
            decoded
        };

        let prepared_wav = if stereo_width == StereoWidth::Mono {
            // Stereo-to-mono downmixing is performed in streaming mode by `cstt_cut::execute`.
            wav_path
        } else {
            let raw_bytes = std::fs::read(&wav_path)
                .map_err(|e| Refusal::unavailable(format!("read {}: {e}", wav_path.display())))?;
            let (winfo, samples) = decode_bytes(&raw_bytes)
                .map_err(|e| Refusal::invalid(format!("sound {}: invalid WAV: {e}", cue.role)))?;
            let (out_ch, out_samples, width_changed) =
                apply_stereo_width(samples, winfo.channels, stereo_width);
            if width_changed {
                let conditioned = tmp.path().join(format!("width-{i}.wav"));
                let encoded = encode_bytes(
                    winfo.sample_rate,
                    out_ch,
                    SampleFormat::Float32,
                    &out_samples,
                )
                .map_err(|e| Refusal::invalid(format!("encode conditioned WAV: {e}")))?;
                std::fs::write(&conditioned, encoded).map_err(|e| {
                    Refusal::unavailable(format!("write {}: {e}", conditioned.display()))
                })?;
                conditioned
            } else {
                wav_path
            }
        };

        let rinfo = WavReader::open(&prepared_wav)
            .map_err(|e| Refusal::invalid(format!("sound {}: invalid WAV: {e}", cue.role)))?
            .info()
            .clone();
        let wav_dur_ms = (rinfo.total_frames * 1000) / u64::from(rinfo.sample_rate.max(1));
        let from_ms = (entry.from * 1000.0).round().max(0.0) as u64;
        if from_ms >= wav_dur_ms {
            return Err(Refusal::invalid(format!(
                "sound {}: from ({:.3} s) >= clip duration ({:.3} s)",
                cue.role,
                entry.from,
                wav_dur_ms as f64 / 1000.0
            )));
        }
        let avail_ms = wav_dur_ms - from_ms;
        let track_id = format!("t{i}_{}", cue.role);
        tracks.push(Track {
            id: track_id.clone(),
            role: TrackRole::Sound,
            kind: TrackKind::Audio,
            gain_db: None,
        });

        for (pi, &at_s) in cue.at_s.iter().enumerate() {
            let at_ms = (at_s * 1000.0).round().max(0.0) as u64;
            if at_ms >= total_ms {
                return Err(Refusal::invalid(format!(
                    "sound {}: cue timestamp {at_s:.3} s reaches past film end ({:.3} s)",
                    cue.role,
                    total_ms as f64 / 1000.0
                )));
            }
            let remaining_ms = total_ms - at_ms;
            let play_ms = avail_ms.min(remaining_ms);
            if play_ms == 0 {
                continue;
            }
            max_end_ms = max_end_ms.max(at_ms + play_ms);
            let fade_in_ms = ((cue.fade_in_s * 1000.0).round().max(0.0) as u64).min(play_ms / 2);
            let fade_out_ms =
                ((cue.fade_out_s * 1000.0).round().max(0.0) as u64).min(play_ms - fade_in_ms);
            pieces.push(Piece {
                id: Some(format!("{track_id}_{pi}")),
                file: prepared_wav.clone(),
                track: track_id.clone(),
                from: Some(Time::ms(from_ms)),
                to: Some(Time::ms(from_ms + play_ms)),
                at: Some(Time::ms(at_ms)),
                gain_db: Some(cue.gain_db),
                fade_in: (fade_in_ms > 0).then(|| Time::ms(fade_in_ms)),
                fade_out: (fade_out_ms > 0).then(|| Time::ms(fade_out_ms)),
                fade_curve: Some(FadeCurve::RaisedCosine),
            });
        }
    }

    if pieces.is_empty() {
        return Err(Refusal::invalid(
            "no audio cue pieces fit within clip and film durations",
        ));
    }

    if max_end_ms < total_ms {
        let silence_wav = tmp.path().join("tail-silence.wav");
        let anchor_ms = total_ms.saturating_sub(10).max(max_end_ms);
        let tail_ms = (total_ms - anchor_ms).max(1);
        let tail_frames = ((u64::from(TIMELINE_RATE) * tail_ms) + 500) / 1000;
        let zeros = vec![0.0_f64; tail_frames as usize];
        let encoded = encode_bytes(TIMELINE_RATE, 1, SampleFormat::Pcm16, &zeros)
            .map_err(|e| Refusal::invalid(format!("encode tail silence: {e}")))?;
        std::fs::write(&silence_wav, encoded)
            .map_err(|e| Refusal::unavailable(format!("write {}: {e}", silence_wav.display())))?;
        tracks.push(Track {
            id: "t_tail_pad".to_owned(),
            role: TrackRole::Other,
            kind: TrackKind::Audio,
            gain_db: None,
        });
        pieces.push(Piece {
            id: Some("tail_pad".to_owned()),
            file: silence_wav,
            track: "t_tail_pad".to_owned(),
            from: Some(Time::samples(0)),
            to: Some(Time::samples(tail_frames)),
            at: Some(Time::ms(anchor_ms)),
            gain_db: None,
            fade_in: None,
            fade_out: None,
            fade_curve: None,
        });
    }

    let out_channels = if stereo_width == StereoWidth::Mono {
        1
    } else {
        2
    };
    let list = CutList {
        contract: CUTLIST_CONTRACT,
        sample_rate: TIMELINE_RATE,
        channels: out_channels,
        format: SampleFormat::Pcm24,
        rate_policy: RatePolicy::Convert,
        edge_fade: None,
        remove_dc: Some(false),
        tracks,
        pieces,
        ducking: Vec::new(),
        loudness: Some(LoudnessTarget {
            target_lufs,
            max_true_peak_dbtp: -1.0,
        }),
    };

    let mixed_wav = tmp.path().join("mixed.wav");
    let cut_result = cstt_cut::execute(&list, &mixed_wav)
        .map_err(|e| Refusal::invalid(format!("cstt-cut failed: {e}")))?;
    let (gain_db, kept_peak) = cut_result
        .loudness
        .map_or((0.0, false), |l| (l.applied_gain_db, l.peak_limited));

    let bitrate = if stereo_width == StereoWidth::Mono {
        "96k"
    } else {
        "192k"
    };
    Ffmpeg::new()
        .sandbox(sandbox)
        .input(silent_film, FILM_FORMATS)
        .input(&mixed_wav, WAV_FORMATS)
        .args([
            "-map",
            "0:v:0",
            "-map",
            "1:a:0",
            "-c:v",
            "copy",
            "-c:a",
            "aac",
            // ffmpeg's own search ("twoloop") never ends for some sounds: a voice in one channel at 96 to 192 kbit/s ran for eight
            // hours (ffmpeg 9.1), and it does not hear a stop signal then. "fast" is the better one from 64 kbit/s on.
            "-aac_coder",
            "fast",
            "-b:a",
            bitrate,
            "-ar",
            "48000",
            "-threads",
            "1",
            "-movflags",
            "+faststart",
            "-fflags",
            "+bitexact",
        ])
        .run_to("film.mp4", out_film)?;

    Ok(SoundReport {
        gain_db,
        kept_peak,
        loudness: Loudness {
            integrated: cut_result.facts.integrated_lufs,
            true_peak: cut_result.facts.true_peak_dbtp,
        },
    })
}

fn apply_stereo_width(
    samples: Vec<f64>,
    channels: u16,
    width: StereoWidth,
) -> (u16, Vec<f64>, bool) {
    match width {
        StereoWidth::Mono => (channels, samples, false),
        StereoWidth::Focused => {
            if channels != 2 {
                return (channels, samples, false);
            }
            let mut out = samples;
            for frame in out.as_chunks_mut::<2>().0 {
                let l = frame[0];
                let r = frame[1];
                let mid = 0.5 * (l + r);
                let side = 0.5 * (l - r) * 0.45;
                frame[0] = (mid + side).clamp(-0.99, 0.99);
                frame[1] = (mid - side).clamp(-0.99, 0.99);
            }
            (2, out, true)
        }
        StereoWidth::Wide => {
            let (base_l_r, mut out) = if channels == 1 {
                let mut stereo = Vec::with_capacity(samples.len() * 2);
                for &s in &samples {
                    stereo.push(s);
                    stereo.push(s);
                }
                (true, stereo)
            } else {
                (false, samples)
            };
            let mut mid_sq = 0.0_f64;
            let mut side_sq = 0.0_f64;
            for frame in out.as_chunks::<2>().0 {
                let mid = 0.5 * (frame[0] + frame[1]);
                let side = 0.5 * (frame[0] - frame[1]);
                mid_sq += mid * mid;
                side_sq += side * side;
            }
            let ratio = if mid_sq > 1e-12 {
                (side_sq / mid_sq).sqrt()
            } else {
                0.0
            };
            if base_l_r || ratio < 0.12 {
                let a = 0.65_f64;
                let mut x_prev = 0.0_f64;
                let mut y_prev = 0.0_f64;
                for frame in out.as_chunks_mut::<2>().0 {
                    let x = frame[1];
                    let y = -a * x + x_prev + a * y_prev;
                    x_prev = x;
                    y_prev = y;
                    frame[1] = y.clamp(-0.99, 0.99);
                }
                (2, out, true)
            } else {
                (2, out, false)
            }
        }
    }
}

/// Produces the video-only MP4 container when no sound cues are ordered.
pub fn join_video_only_in(film: &Path, out: &Path, sandbox: bool) -> Result<()> {
    Ffmpeg::new()
        .sandbox(sandbox)
        .input(film, FILM_FORMATS)
        .args([
            "-c:v",
            "copy",
            "-an",
            "-movflags",
            "+faststart",
            "-fflags",
            "+bitexact",
        ])
        .run_to("film.mp4", out)?;
    Ok(())
}

pub fn join_video_only(film: &Path, out: &Path) -> Result<()> {
    join_video_only_in(film, out, cage::sandbox_enabled())
}
