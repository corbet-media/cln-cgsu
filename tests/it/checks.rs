//! Each `u.*` check against a round that must fail (or prove unproven) it, plus `cdsq` answers
//! and `evaluate_offered_entry_checks`.

use std::collections::BTreeMap;

use cgs::descriptions::{EntryCheck, EntryView};
use cgs::kit::{Finding, Made, MadeCaption, MadeOutput};
use cgs::noun::{By, Order, OrderId, Pixels, Rights};
use cgs::reason::{CheckStatus, Judged, ReasonCode};
use cgs::store::{OrderState, Store};
use cgsu::checks::{self, Notes};
use cgsu::judge::{Failed, Judged as SessionJudged, Private};
use cgsu::render::Problem;
use cgsu::timing::{Looked, Said, TargetSize};
use serde_json::{Map, json};

use crate::common::{
    Fault, StaticDoor, World, brief, bwrap_sandbox, demo, dir, entry_from_toml,
    entry_view_from_toml, ffmpeg, order, test_film_cadence,
};

fn run_check(
    id: &str,
    notes: Option<&Notes>,
    entries: &BTreeMap<String, EntryView>,
    film_bytes: Option<Vec<u8>>,
    captions: Vec<MadeCaption>,
) -> Finding {
    let order = order(brief(json!({})), json!([]));
    let mut settings = Map::new();
    if let Some(notes) = notes {
        settings.insert(checks::NOTES.to_owned(), json!(notes));
    }
    let outputs = match film_bytes {
        Some(bytes) => vec![MadeOutput {
            role: "film".to_owned(),
            bytes,
            media_type: "video/mp4".to_owned(),
            pixels: Some(Pixels {
                width: 320,
                height: 180,
            }),
            duration_ms: Some(1000),
        }],
        None => Vec::new(),
    };
    let made = Made {
        outputs,
        alt: BTreeMap::from([("en".to_owned(), "Alt".to_owned())]),
        captions,
        language: Some("en".to_owned()),
        rights: Rights {
            holder: "t".to_owned(),
            license: "t".to_owned(),
            territories: vec!["001".to_owned()],
            audience: "general".to_owned(),
            third_party: Vec::new(),
        },
        people: Vec::new(),
        settings,
        prompt: None,
        seed: None,
        by: By::CODE,
        used_fields: BTreeMap::new(),
        not_followed: Vec::new(),
        adjustments: Vec::new(),
        check_results: Vec::new(),
        marks: Vec::new(),
    };
    checks::evaluate_check_in(
        id,
        &made,
        &order.brief,
        entries,
        &[],
        order.rough,
        bwrap_sandbox(),
    )
}

fn fails(f: &Finding) -> bool {
    matches!(f, Finding::Fail { .. } | Finding::Faults(_))
}

#[test]
fn each_of_our_checks_can_fail_or_report_unproven() {
    let d = dir("checks");
    let good_mp4 = d.join("good.mp4");
    test_film_cadence(&good_mp4, 320, 180, 30, 1.0, false, 1);
    let good_bytes = std::fs::read(&good_mp4).unwrap();

    let empty_mp4 = d.join("empty.mp4");
    test_film_cadence(&empty_mp4, 320, 180, 30, 1.0, true, 1);
    let empty_bytes = std::fs::read(&empty_mp4).unwrap();

    let wrong_mp4 = d.join("wrong.mp4");
    test_film_cadence(&wrong_mp4, 160, 180, 30, 0.5, false, 1);
    let wrong_bytes = std::fs::read(&wrong_mp4).unwrap();

    let good_notes = Notes {
        judged: SessionJudged::default(),
        withheld: false,
        said: vec![Said {
            step: "a".to_owned(),
            words: 4,
            seconds: 1.4,
        }],
        looked: vec![Looked {
            step: "a".to_owned(),
            px: 26.0,
        }],
        target_sizes: vec![TargetSize {
            step: "a".to_owned(),
            min_px: 32.0,
        }],
        page: Vec::new(),
        seconds: 1.0,
        width: 320,
        height: 180,
        fps: 30,
        has_sound: false,
        target_lufs: -14.0,
        readable_px: 26.0,
        sentences: vec!["Clear sentence.".to_owned()],
        ..Notes::default()
    };
    let empty_entries = BTreeMap::new();
    let good_vtt = vec![MadeCaption {
        language: "en".to_owned(),
        bytes: b"WEBVTT\n\n00:00.000 --> 00:00.800\nHello\n".to_vec(),
    }];

    let pass_on_good = [
        "u.expect",
        "u.private",
        "u.readable",
        "u.time",
        "u.page",
        "u.picture",
        "u.duration",
        "u.empty",
        "u.flicker",
        "u.frame_jump",
        "u.captions",
    ];
    for (id, _) in checks::CHECKS {
        let f = run_check(
            id,
            Some(&good_notes),
            &empty_entries,
            Some(good_bytes.clone()),
            good_vtt.clone(),
        );
        if pass_on_good.contains(&id) {
            assert_eq!(
                f,
                Finding::Pass,
                "{id} expected Finding::Pass on good round, got {f:?}"
            );
        } else {
            assert!(!fails(&f), "{id} failed on good round: {f:?}");
        }
        assert!(
            fails(&run_check(
                id,
                None,
                &empty_entries,
                Some(good_bytes.clone()),
                good_vtt.clone(),
            )),
            "{id} passed without notes"
        );
    }

    assert!(fails(&run_check(
        "u.expect",
        Some(&Notes {
            judged: SessionJudged {
                expect: vec![Failed {
                    step: "a".to_owned(),
                    note: "expected x".to_owned(),
                }],
                private: Vec::new(),
            },
            ..good_notes.clone()
        }),
        &empty_entries,
        None,
        Vec::new(),
    )));

    assert!(fails(&run_check(
        "u.private",
        Some(&Notes {
            judged: SessionJudged {
                expect: Vec::new(),
                private: vec![Private {
                    step: "a".to_owned(),
                    what: "a home folder".to_owned(),
                }],
            },
            ..good_notes.clone()
        }),
        &empty_entries,
        None,
        Vec::new(),
    )));

    let mut small = good_notes.clone();
    small.looked[0].px = 20.0;
    assert!(fails(&run_check(
        "u.readable",
        Some(&small),
        &empty_entries,
        Some(good_bytes.clone()),
        Vec::new(),
    )));

    let mut hurried = good_notes.clone();
    hurried.said[0].seconds = 1.0;
    assert!(fails(&run_check(
        "u.time",
        Some(&hurried),
        &empty_entries,
        Some(good_bytes.clone()),
        Vec::new(),
    )));

    let mut ui_entries = BTreeMap::new();
    ui_entries.insert(
        "ui".to_owned(),
        entry_view_from_toml(
            "cdsu",
            "ui",
            "strict-target",
            "contract = 1\nabout = \"t\"\n[fields]\ntarget-size = 44\n",
        ),
    );
    assert!(fails(&run_check(
        "u.target_size",
        Some(&good_notes),
        &ui_entries,
        Some(good_bytes.clone()),
        Vec::new(),
    )));

    let mut outline_entries = BTreeMap::new();
    outline_entries.insert(
        "outline".to_owned(),
        entry_view_from_toml(
            "cdso",
            "outline",
            "long-only",
            "contract = 1\nabout = \"o\"\n[fields]\nunit = \"seconds\"\nsize = [5.0, 10.0]\n",
        ),
    );
    assert!(fails(&run_check(
        "u.outline_size",
        Some(&good_notes),
        &outline_entries,
        Some(good_bytes.clone()),
        Vec::new(),
    )));

    let mut tone_entries = BTreeMap::new();
    tone_entries.insert(
        "tone".to_owned(),
        entry_view_from_toml(
            "cdst",
            "tone",
            "no-exclaim",
            "contract = 1\nabout = \"tone\"\n[fields]\nexclamation-marks = \"never\"\n",
        ),
    );
    let mut loud_notes = good_notes.clone();
    loud_notes.sentences = vec!["Look at this!".to_owned()];
    assert!(fails(&run_check(
        "u.exclamation_marks",
        Some(&loud_notes),
        &tone_entries,
        Some(good_bytes.clone()),
        Vec::new(),
    )));

    // Rare emoji with a single emoji returns Unproven (editorial judgement); rare exclamation-marks allows 1 and fails at 2.
    let mut tone_unproven = BTreeMap::new();
    tone_unproven.insert(
        "tone".to_owned(),
        entry_view_from_toml(
            "cdst",
            "tone",
            "rare-emoji",
            "contract = 1\nabout = \"tone\"\n[fields]\nemoji = \"rare\"\n",
        ),
    );
    let mut rare_emoji_notes = good_notes.clone();
    rare_emoji_notes.sentences = vec!["Look at \u{231A}.".to_owned()];
    let rare_finding = run_check(
        "u.emoji",
        Some(&rare_emoji_notes),
        &tone_unproven,
        Some(good_bytes.clone()),
        Vec::new(),
    );
    assert!(
        matches!(&rare_finding, Finding::Unproven { .. }),
        "expected Unproven for emoji=rare with hit, got {rare_finding:?}"
    );
    let mut tone_rare_exclaim = BTreeMap::new();
    tone_rare_exclaim.insert(
        "tone".to_owned(),
        entry_view_from_toml(
            "cdst",
            "tone",
            "rare-exclaim",
            "contract = 1\nabout = \"tone\"\n[fields]\nexclamation-marks = \"rare\"\n",
        ),
    );
    let mut two_exclaim_notes = good_notes.clone();
    two_exclaim_notes.sentences = vec!["One! Two!".to_owned()];
    assert!(fails(&run_check(
        "u.exclamation_marks",
        Some(&two_exclaim_notes),
        &tone_rare_exclaim,
        Some(good_bytes.clone()),
        Vec::new(),
    )));
    let mut tone_lang_only = BTreeMap::new();
    tone_lang_only.insert(
        "tone".to_owned(),
        entry_view_from_toml(
            "cdst",
            "tone",
            "lang-only",
            "contract = 1\nabout = \"tone\"\n[fields]\nlanguage-tag = \"en\"\n",
        ),
    );
    assert!(matches!(
        run_check(
            "u.tone",
            Some(&good_notes),
            &tone_lang_only,
            Some(good_bytes.clone()),
            Vec::new(),
        ),
        Finding::Unproven { .. }
    ));

    let mut page_bad = good_notes.clone();
    page_bad.page.push(Problem {
        area: "contrast".to_owned(),
        code: "low".to_owned(),
        message: "too dim".to_owned(),
        selector: None,
        second: None,
    });
    assert!(fails(&run_check(
        "u.page",
        Some(&page_bad),
        &empty_entries,
        Some(good_bytes.clone()),
        Vec::new(),
    )));

    assert!(fails(&run_check(
        "u.picture",
        Some(&good_notes),
        &empty_entries,
        Some(wrong_bytes.clone()),
        Vec::new(),
    )));
    assert!(fails(&run_check(
        "u.duration",
        Some(&good_notes),
        &empty_entries,
        Some(wrong_bytes),
        Vec::new(),
    )));
    assert!(fails(&run_check(
        "u.empty",
        Some(&good_notes),
        &empty_entries,
        Some(empty_bytes),
        Vec::new(),
    )));

    let mut with_sound = good_notes.clone();
    with_sound.has_sound = true;
    assert!(fails(&run_check(
        "u.silence",
        Some(&with_sound),
        &empty_entries,
        Some(good_bytes.clone()),
        Vec::new(),
    )));

    // Silent muxed audio fails u.silence and u.loudness.
    let silent_mp4 = d.join("silent-audio.mp4");
    ffmpeg(&[
        "-i",
        good_mp4.to_str().unwrap(),
        "-f",
        "lavfi",
        "-i",
        "anullsrc=r=48000:cl=stereo:d=1",
        "-c:v",
        "copy",
        "-c:a",
        "aac",
        "-shortest",
        silent_mp4.to_str().unwrap(),
    ]);
    let silent_bytes = std::fs::read(&silent_mp4).unwrap();
    assert!(fails(&run_check(
        "u.silence",
        Some(&with_sound),
        &empty_entries,
        Some(silent_bytes.clone()),
        Vec::new(),
    )));
    assert!(fails(&run_check(
        "u.loudness",
        Some(&with_sound),
        &empty_entries,
        Some(silent_bytes),
        Vec::new(),
    )));

    // Wide stereo audio fails u.stereo_width when mono is requested.
    let wide_mp4 = d.join("wide.mp4");
    ffmpeg(&[
        "-i",
        good_mp4.to_str().unwrap(),
        "-f",
        "lavfi",
        "-i",
        "aevalsrc=0.4*sin(2*PI*440*t)|-0.4*sin(2*PI*440*t):s=48000:d=1",
        "-c:v",
        "copy",
        "-c:a",
        "aac",
        "-shortest",
        wide_mp4.to_str().unwrap(),
    ]);
    let wide_bytes = std::fs::read(&wide_mp4).unwrap();
    let mut sound_entries = BTreeMap::new();
    sound_entries.insert(
        "sound".to_owned(),
        entry_view_from_toml(
            "cdsz",
            "sound",
            "mono",
            "contract = 1\nabout = \"mono\"\n[fields]\nstereo-width = \"mono\"\n",
        ),
    );
    assert!(fails(&run_check(
        "u.stereo_width",
        Some(&with_sound),
        &sound_entries,
        Some(wide_bytes),
        Vec::new(),
    )));

    // Invalid WebVTT fails u.captions.
    let bad_vtt = vec![MadeCaption {
        language: "en".to_owned(),
        bytes: b"WEBVTT\n\n00:00.000 --> 00:05.000\nToo long\n".to_vec(),
    }];
    assert!(fails(&run_check(
        "u.captions",
        Some(&good_notes),
        &empty_entries,
        Some(good_bytes),
        bad_vtt,
    )));
}

#[test]
fn standin_faults_trigger_expected_abandon_reasons() {
    for (fault, code) in [
        (Fault::PageProblem, ReasonCode::TextUnreadable),
        (Fault::WrongSize, ReasonCode::Dimensions),
        (Fault::Short, ReasonCode::Duration),
        (Fault::Empty, ReasonCode::Defect),
    ] {
        let world = World::new("fault");
        let mut ord = order(
            brief(json!({
                "files": [],
                "steps": [{ "id": "hello", "do": "type", "text": "echo hi", "expect": "hi" }]
            })),
            json!([]),
        );
        ord.rough = true;
        let out = world.run_fault(fault, &ord).unwrap();
        assert_eq!(out.state, OrderState::Abandoned);
        let reasons = world.reasons(&ord);
        assert!(
            reasons.iter().any(|(_, c)| *c == code),
            "fault {fault:?} got {reasons:?}"
        );
    }
}

#[test]
fn cdsq_answers_and_offered_loudness_check_are_reported() {
    let decls = checks::declared();
    let ans = |id: &str| {
        decls
            .iter()
            .find(|c| c.id == id)
            .unwrap()
            .answers
            .iter()
            .map(|a| format!("{}.{}:{:?}", a.category, a.field, a.measure))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        ans("u.target_size"),
        ["ui.target-size:Some(\"layout.target_size\")"]
    );
    assert_eq!(
        ans("u.outline_size"),
        ["outline.size:Some(\"structure.total_size\")"]
    );
    assert_eq!(ans("u.cadence"), ["motion.cadence:Some(\"video.cadence\")"]);
    assert_eq!(
        ans("u.loudness"),
        ["sound.whole:Some(\"audio.level_safety\")"]
    );
    assert_eq!(
        ans("u.stereo_width"),
        ["sound.stereo-width:Some(\"audio.stereo_width\")"]
    );
    assert_eq!(
        ans("u.language_tag"),
        ["tone.language-tag:Some(\"text.language_tag\")"]
    );
    assert_eq!(
        ans("u.exclamation_marks"),
        ["tone.exclamation-marks:Some(\"text.exclamation_marks\")"]
    );
    assert_eq!(ans("u.emoji"), ["tone.emoji:Some(\"text.emoji\")"]);

    let ec = EntryCheck {
        category: "sound".to_owned(),
        field: "loudness".to_owned(),
        who: Judged::Code,
        how: "LUFS".to_owned(),
        measure: Some("audio.loudness".to_owned()),
        tool: Some("cgsq measure".to_owned()),
        ask: None,
        kept: "within 0.5 LU".to_owned(),
        reason: Some(ReasonCode::Loudness),
        open: false,
    };
    let report = cgsu::sound::SoundReport {
        gain_db: 0.0,
        kept_peak: false,
        loudness: cgsu::measure::Loudness {
            integrated: Some(-14.1),
            true_peak: Some(-1.5),
        },
    };
    let passed =
        checks::evaluate_offered_entry_checks(std::slice::from_ref(&ec), Some(&report), -14.0);
    assert_eq!(passed.len(), 1);
    assert_eq!(passed[0].finding, Finding::Pass);

    let failed =
        checks::evaluate_offered_entry_checks(std::slice::from_ref(&ec), Some(&report), -16.0);
    assert!(matches!(failed[0].finding, Finding::Fail { .. }));

    let unproven = checks::evaluate_offered_entry_checks(&[ec], None, -14.0);
    assert!(matches!(unproven[0].finding, Finding::Unproven { .. }));
}

#[test]
fn video_cadence_flicker_jump_colour_tone_and_unproven_semantics() {
    let d = dir("checks-extra");
    let order = order(
        brief(json!({ "alt": { "en": "Pure hype demo." } })),
        json!([]),
    );

    // 1. Withheld recording leaves all non-expect/private checks Unproven, NEVER Pass!
    let withheld_notes = Notes {
        withheld: true,
        judged: SessionJudged {
            expect: vec![Failed {
                step: "a".to_owned(),
                note: "wrong".to_owned(),
            }],
            private: Vec::new(),
        },
        ..Notes::default()
    };
    assert!(matches!(
        run_check(
            "u.readable",
            Some(&withheld_notes),
            &BTreeMap::new(),
            None,
            Vec::new()
        ),
        Finding::Unproven { .. }
    ));
    assert!(matches!(
        run_check(
            "u.expect",
            Some(&withheld_notes),
            &BTreeMap::new(),
            None,
            Vec::new()
        ),
        Finding::Fail { .. }
    ));

    // 2. Without ordered sound, loudness/silence/stereo_width MUST be Unproven, not Pass.
    let no_sound_notes = Notes {
        seconds: 1.0,
        width: 320,
        height: 180,
        fps: 30,
        has_sound: false,
        ..Notes::default()
    };
    for id in ["u.loudness", "u.silence", "u.stereo_width"] {
        assert!(
            matches!(
                run_check(
                    id,
                    Some(&no_sound_notes),
                    &BTreeMap::new(),
                    None,
                    Vec::new()
                ),
                Finding::Unproven { .. }
            ),
            "{id} should be Unproven without sound"
        );
    }

    // 3. Rough session must mark u.target_size Unproven even when ui.target-size is set.
    let rough_notes = Notes {
        rough: true,
        target_sizes: vec![TargetSize {
            step: "a".to_owned(),
            min_px: 48.0,
        }],
        ..no_sound_notes.clone()
    };
    let mut ui_entries = BTreeMap::new();
    ui_entries.insert(
        "ui".to_owned(),
        entry_view_from_toml(
            "cdsu",
            "ui",
            "strict",
            "contract = 1\nabout = \"t\"\n[fields]\ntarget-size = 44\n",
        ),
    );
    assert!(matches!(
        run_check(
            "u.target_size",
            Some(&rough_notes),
            &ui_entries,
            None,
            Vec::new()
        ),
        Finding::Unproven { .. }
    ));

    // 4. u.flicker fails on a 1-frame flash clip.
    let flicker_mp4 = d.join("flicker.mp4");
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "color=c=0x101010:s=320x180:r=30:d=1",
        "-vf",
        "drawbox=c=white:t=fill:enable='eq(n,12)',setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709,format=yuv420p",
        "-c:v",
        "libx264",
        "-preset",
        "ultrafast",
        flicker_mp4.to_str().unwrap(),
    ]);
    assert!(fails(&run_check(
        "u.flicker",
        Some(&no_sound_notes),
        &BTreeMap::new(),
        Some(std::fs::read(&flicker_mp4).unwrap()),
        Vec::new(),
    )));

    // 5. u.frame_jump fails on unscripted jump, passes when listed in cut_frames, and is Unproven when non-continuous.
    let jump_mp4 = d.join("jump.mp4");
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "color=c=black:s=320x180:r=30:d=1",
        "-vf",
        "drawbox=c=white:t=fill:enable='gte(n,15)',setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709,format=yuv420p",
        "-c:v",
        "libx264",
        "-preset",
        "ultrafast",
        jump_mp4.to_str().unwrap(),
    ]);
    let jump_bytes = std::fs::read(&jump_mp4).unwrap();
    assert!(fails(&run_check(
        "u.frame_jump",
        Some(&no_sound_notes),
        &BTreeMap::new(),
        Some(jump_bytes.clone()),
        Vec::new(),
    )));
    let mut with_cut = no_sound_notes.clone();
    with_cut.cut_frames = vec![15];
    assert_eq!(
        run_check(
            "u.frame_jump",
            Some(&with_cut),
            &BTreeMap::new(),
            Some(jump_bytes.clone()),
            Vec::new()
        ),
        Finding::Pass
    );
    let mut non_cont = BTreeMap::new();
    non_cont.insert(
        "motion".to_owned(),
        entry_view_from_toml(
            "cdsm",
            "motion",
            "jump",
            "contract = 1\nabout = \"m\"\n[fields]\ncut-rhythm = \"rhythmic\"\n",
        ),
    );
    assert!(matches!(
        run_check(
            "u.frame_jump",
            Some(&no_sound_notes),
            &non_cont,
            Some(jump_bytes),
            Vec::new()
        ),
        Finding::Unproven { .. }
    ));

    // 6. u.cadence fails on smooth moving clip under cadence="twos", and is Unproven on static video.
    let smooth_mp4 = d.join("smooth.mp4");
    test_film_cadence(&smooth_mp4, 320, 180, 30, 1.0, false, 1);
    let mut twos = BTreeMap::new();
    twos.insert(
        "motion".to_owned(),
        entry_view_from_toml(
            "cdsm",
            "motion",
            "twos",
            "contract = 1\nabout = \"m\"\n[fields]\ncadence = \"twos\"\n",
        ),
    );
    assert!(fails(&run_check(
        "u.cadence",
        Some(&no_sound_notes),
        &twos,
        Some(std::fs::read(&smooth_mp4).unwrap()),
        Vec::new(),
    )));
    let static_mp4 = d.join("static.mp4");
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "color=c=0x202020:s=320x180:r=30:d=1",
        "-vf",
        "setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709,format=yuv420p",
        "-c:v",
        "libx264",
        "-preset",
        "ultrafast",
        static_mp4.to_str().unwrap(),
    ]);
    assert!(matches!(
        run_check(
            "u.cadence",
            Some(&no_sound_notes),
            &twos,
            Some(std::fs::read(&static_mp4).unwrap()),
            Vec::new()
        ),
        Finding::Unproven { .. }
    ));

    // 7. u.picture fails when color space is BT.601 (smpte170m) instead of bt709.
    let bt601_mp4 = d.join("bt601.mp4");
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "testsrc2=size=320x180:rate=30:duration=1",
        "-vf",
        "setparams=color_primaries=smpte170m:color_trc=smpte170m:colorspace=smpte170m,format=yuv420p",
        "-c:v",
        "libx264",
        "-preset",
        "ultrafast",
        bt601_mp4.to_str().unwrap(),
    ]);
    assert!(fails(&run_check(
        "u.picture",
        Some(&no_sound_notes),
        &BTreeMap::new(),
        Some(std::fs::read(&bt601_mp4).unwrap()),
        Vec::new(),
    )));

    // 8. u.tone checks `brief.alt`, Unicode case folding (`Ä` / `ä`), and BMP emojis (`⌚`, `‼`).
    let mut tone_alt = BTreeMap::new();
    tone_alt.insert(
        "tone".to_owned(),
        entry_view_from_toml("cdst", "tone", "de", "contract = 1\nabout = \"t\"\n[fields]\nnever = [\"hype\", \"ärger\"]\nemoji = \"never\"\n"),
    );
    let mut settings_alt = Map::new();
    settings_alt.insert(checks::NOTES.to_owned(), json!(no_sound_notes));
    let made_alt = Made {
        outputs: Vec::new(),
        alt: order
            .brief
            .get("alt")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default(),
        captions: Vec::new(),
        language: Some("en".to_owned()),
        rights: Rights {
            holder: "t".to_owned(),
            license: "t".to_owned(),
            territories: vec!["001".to_owned()],
            audience: "general".to_owned(),
            third_party: Vec::new(),
        },
        people: Vec::new(),
        settings: settings_alt,
        prompt: None,
        seed: None,
        by: By::CODE,
        used_fields: BTreeMap::new(),
        not_followed: Vec::new(),
        adjustments: Vec::new(),
        check_results: Vec::new(),
        marks: Vec::new(),
    };
    assert!(
        fails(&checks::evaluate_check_in(
            "u.tone",
            &made_alt,
            &order.brief,
            &tone_alt,
            &[],
            false,
            bwrap_sandbox(),
        )),
        "tone.never in brief.alt must fail u.tone"
    );
    let mut emoji_brief = order.brief.clone();
    emoji_brief.insert("title".to_owned(), json!("Time \u{231A}"));
    assert!(
        fails(&checks::evaluate_check_in(
            "u.emoji",
            &made_alt,
            &emoji_brief,
            &tone_alt,
            &[],
            false,
            bwrap_sandbox(),
        )),
        "emoji=never must fail u.emoji"
    );

    // 9. u.loudness rejects 0.8 LU error (> 0.5 LU tolerance aligned with cdsq).
    let loud_mp4 = d.join("loud148.mp4");
    ffmpeg(&[
        "-i",
        smooth_mp4.to_str().unwrap(),
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=440:sample_rate=48000:duration=1",
        "-af",
        "volume=+6.95dB",
        "-c:v",
        "copy",
        "-c:a",
        "aac",
        "-shortest",
        loud_mp4.to_str().unwrap(),
    ]);
    let mut sound_notes = no_sound_notes;
    sound_notes.has_sound = true;
    sound_notes.target_lufs = -14.0;
    let i = cgsu::measure::loudness_in(&loud_mp4, bwrap_sandbox())
        .unwrap()
        .integrated
        .unwrap();
    assert!((0.5..1.0).contains(&(i - (-14.0)).abs()), "got {i} LUFS");
    assert!(fails(&run_check(
        "u.loudness",
        Some(&sound_notes),
        &BTreeMap::new(),
        Some(std::fs::read(&loud_mp4).unwrap()),
        Vec::new(),
    )));
}

#[test]
fn full_chain_runs_with_sound_entry_and_cds_entries() {
    let world = World::new("sound-chain");
    let mut entries = Map::new();
    entries.insert(
        "sound".to_owned(),
        entry_from_toml(
            "cdsz",
            "sound",
            "clean-mono",
            "contract = 1\nabout = \"mono\"\n[fields]\nloudness = -16.0\nstereo-width = \"mono\"\n",
        ),
    );
    let door = StaticDoor(json!({
        "contract": 1,
        "query": { "kind": "demo.film" },
        "loading": { "piece": "cdsa", "commit": "1111111111111111111111111111111111111111" },
        "layers": [{ "kind": "own", "source": "cdsz", "commit": "2222222222222222222222222222222222222222" }],
        "pieces": [{ "piece": "cdsz", "commit": "2222222222222222222222222222222222222222" }],
        "rules": {},
        "provenance": {},
        "entries": entries
    }));
    let ord: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": "demo.film",
        "rough": true,
        "entries": { "sound": "clean-mono" },
        "brief": {
            "title": "Sound check",
            "alt": { "en": "Rough demo with contracted SFX and mono -16 LUFS sound entry." },
            "width": 640,
            "height": 360,
            "fps": 30,
            "show": { "terminal": { "columns": 40, "rows": 10, "prompt": "$ " } },
            "steps": [{ "id": "hi", "do": "type", "text": "echo hi", "expect": "hi" }],
            "say": { "hi": { "en": "Say hello." } },
            "parts": [{ "role": "chime", "kind": "sound.effect", "onStep": "hi", "brief": { "title": "Chime" } }]
        },
        "requestedAt": "2026-12-29T02:00:00.000Z[UTC]"
    }))
    .unwrap();
    let out = world.run_with_door(&door, &ord).unwrap();
    assert_eq!(out.state, OrderState::Made);
    let chain = world
        .store
        .chain_of(out.creations[0].creation, out.creations[0].version)
        .unwrap()
        .unwrap();
    let recipe = chain.to_recipe();
    let cues = recipe.rounds[0].made.settings["soundCues"]
        .as_array()
        .unwrap();
    assert_eq!(cues.len(), 1);
    assert_eq!(cues[0]["role"], json!("chime"));
    assert_eq!(cues[0]["stereoWidth"], json!("mono"));
    assert_eq!(cues[0]["targetLufs"], json!(-16.0));
    assert!(chain.step.iter().any(|s| {
        matches!(
            s,
            cgs::chain::Step::Check { checks, .. }
                if checks
                    .iter()
                    .any(|c| c.check == "u.stereo_width" && c.effective_status() == CheckStatus::Passed)
                    && checks
                        .iter()
                        .any(|c| c.check == "u.loudness" && c.effective_status() == CheckStatus::Passed)
                    && checks
                        .iter()
                        .any(|c| c.check == "u.silence" && c.effective_status() == CheckStatus::Passed)
        )
    }));
}

#[test]
fn kit_run_with_cdsq_sound_loudness_does_not_conflict_with_tool() {
    let world = World::new("cdsq-loudness");
    let cdsq_dir = dir("cdsq-dir");
    let checks_dir = cdsq_dir.join("checks");
    std::fs::create_dir_all(&checks_dir).unwrap();
    std::fs::write(
        checks_dir.join("sound.toml"),
        "contract = 1\ncategory = \"sound\"\n[[check]]\nfield = \"loudness\"\nwho = \"code\"\nhow = \"cgsq\"\nmeasure = \"audio.loudness\"\ntool = \"cgsq measure\"\nkept = \"within 0.5 LU\"\nreason = \"loudness\"\n[[check]]\nfield = \"whole\"\nwho = \"code\"\nhow = \"level\"\nmeasure = \"audio.level_safety\"\ntool = \"\"\nkept = \"safe\"\nreason = \"clipping\"\n",
    )
    .unwrap();

    let mut entries = Map::new();
    entries.insert(
        "sound".to_owned(),
        entry_from_toml(
            "cdsz",
            "sound",
            "loud14",
            "contract = 1\nabout = \"loud14\"\n[fields]\nloudness = -14.0\n",
        ),
    );
    let door = StaticDoor(json!({
        "contract": 1,
        "query": { "kind": "demo.film" },
        "loading": { "piece": "cdsa", "commit": "1111111111111111111111111111111111111111" },
        "layers": [{ "kind": "own", "source": "cdsz", "commit": "2222222222222222222222222222222222222222" }],
        "pieces": [{ "piece": "cdsz", "commit": "2222222222222222222222222222222222222222" }],
        "rules": {},
        "provenance": {},
        "entries": entries
    }));
    let ord: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": "demo.film",
        "rough": true,
        "entries": { "sound": "loud14" },
        "brief": {
            "title": "cdsq sound loudness",
            "alt": { "en": "Rough demo run with env.cdsq enabled and sound.loudness set." },
            "width": 640,
            "height": 360,
            "fps": 30,
            "show": { "terminal": { "columns": 40, "rows": 10, "prompt": "$ " } },
            "steps": [{ "id": "hi", "do": "type", "text": "echo hi", "expect": "hi" }],
            "say": { "hi": { "en": "Say hi." } }
        },
        "requestedAt": "2026-12-29T02:00:00.000Z[UTC]"
    }))
    .unwrap();

    let ctx = cgs::cal::convention::agent::Context {
        actor: cgs::cal::convention::envelope::Actor::rule("cgs.u.test"),
        cause: cgs::cal::convention::envelope::Cause::Outside(
            cgs::cal::convention::external::External::new("test", "cdsq", "loudness").unwrap(),
        ),
        run: None,
        key: cgs::cal::convention::agent::IdempotencyKey::new("test/cdsq-loudness").unwrap(),
    };
    let parts = crate::common::default_parts(&dir("cdsq-parts"));
    let sink = cgs::sink::MemorySink::default();
    let mut env = cgs::kit::Env::new(&world.store, &sink, &door, ctx);
    let tools = crate::common::stand_in_tools(crate::common::Fault::None);
    env.parts = Some(&parts);
    env.tools = Some(&tools);
    env.cdsq = Some(cdsq_dir);
    let demo = demo();
    let out = cgs::kit::run(&demo, &ord, &env).unwrap();
    assert_eq!(out.state, OrderState::Made);
}

#[test]
fn brief_sound_input_respects_demo_sandbox_without_env() {
    let world = World::new("brief-sound-sandbox");
    let wav_dir = dir("brief-sound-wav");
    let wav = wav_dir.join("bed.wav");
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=440:sample_rate=48000:duration=1.5",
        "-c:a",
        "pcm_s16le",
        "-fflags",
        "+bitexact",
        wav.to_str().unwrap(),
    ]);
    let wav_bytes = std::fs::read(&wav).unwrap();

    struct AudioInput(Vec<u8>);
    impl cgs::kit::Generator for AudioInput {
        fn declaration(&self) -> cgs::noun::Declaration {
            cgs::noun::Declaration {
                contract: cgs::CONTRACT,
                letter: "z".to_owned(),
                version: "0.1.0".to_owned(),
                kinds: vec![cgs::noun::KindDecl {
                    kind: "audio.clip".to_owned(),
                    brief: json!({ "type": "object" }),
                    styles: cgs::noun::Styles::none(),
                    presets: BTreeMap::new(),
                    determinism: cgs::noun::Determinism::Repeatable,
                    needs: Vec::new(),
                    marks: Vec::new(),
                    rough: false,
                }],
                checks: Vec::new(),
            }
        }
        fn corrects_itself(&self) -> bool {
            false
        }
        fn checks(&self) -> Vec<Box<dyn cgs::kit::Check>> {
            Vec::new()
        }
        fn assemble(&self, _make: &cgs::kit::Make<'_>) -> cgsu::Result<cgs::kit::Made> {
            Ok(Made {
                outputs: vec![MadeOutput {
                    role: "audio".to_owned(),
                    bytes: self.0.clone(),
                    media_type: "audio/wav".to_owned(),
                    pixels: None,
                    duration_ms: Some(1500),
                }],
                alt: BTreeMap::new(),
                captions: Vec::new(),
                language: None,
                rights: Rights {
                    holder: "Test".to_owned(),
                    license: "LicenseRef-Test".to_owned(),
                    territories: vec!["001".to_owned()],
                    audience: "general".to_owned(),
                    third_party: Vec::new(),
                },
                people: Vec::new(),
                settings: Map::new(),
                prompt: None,
                seed: None,
                by: By::CODE,
                used_fields: BTreeMap::new(),
                not_followed: Vec::new(),
                adjustments: Vec::new(),
                check_results: Vec::new(),
                marks: Vec::new(),
            })
        }
    }

    let audio_order: Order = serde_json::from_value(json!({
        "contract": 1,
        "order": OrderId::mint().unwrap(),
        "kind": "audio.clip",
        "brief": {},
        "requestedAt": "2027-01-04T09:00:00.000Z[Europe/Zurich]"
    }))
    .unwrap();
    let audio_out = world
        .run_generator(&AudioInput(wav_bytes), &audio_order)
        .unwrap();
    let at = audio_out.creations[0];

    let make_ord = || {
        let mut ord = order(
            brief(json!({
                "files": [],
                "steps": [{ "id": "hello", "do": "type", "text": "echo hi", "expect": "hi" }],
                "say": { "hello": { "en": "Say hello." } },
                "sound": [{ "role": "music", "at": [0.1] }]
            })),
            json!([{ "role": "music", "creation": at.creation, "version": at.version }]),
        );
        ord.rough = true;
        ord
    };

    let out = world.run(&make_ord()).unwrap();
    assert_eq!(out.state, OrderState::Made, "reasons: {:?}", out.reasons);

    let uncaged_demo = cgsu::generator::Demo::new(cgsu::cage::RecordingCage::new(false, None));
    let out_uncaged = world.run_generator(&uncaged_demo, &make_ord()).unwrap();
    assert_eq!(
        out_uncaged.state,
        OrderState::Made,
        "reasons: {:?}",
        out_uncaged.reasons
    );
}

#[test]
fn decode_mono_true_peak_and_equal_gain_wav_flac_mix() {
    use cgsu::brief::SoundEntry;
    use cgsu::sound::{mix_and_join_in, prepare_cues_in};
    use cgsu::style::{ResolvedDemoStyle, StereoWidth};
    use cstt_cut::wav::{SampleFormat, encode_bytes};

    let d = dir("mono-peak-and-mix");
    let sr = 48_000_u32;
    let frames = sr as usize; // 1.0 s

    // 1. Mono Float32 WAV peaking at amplitude 1.2 (~+1.58 dBFS, -14-ish integrated or above -1 dBTP)
    let mut hot = Vec::with_capacity(frames);
    for i in 0..frames {
        let t = i as f64 / f64::from(sr);
        let env = if i < 2400 { 1.2 } else { 0.25 };
        hot.push(env * (2.0 * std::f64::consts::PI * 440.0 * t).sin());
    }
    let hot_wav = d.join("hot.wav");
    std::fs::write(
        &hot_wav,
        encode_bytes(sr, 1, SampleFormat::Float32, &hot).unwrap(),
    )
    .unwrap();
    let hot_mp4 = d.join("hot.mp4");
    test_film_cadence(&d.join("vid.mp4"), 160, 120, 30, 1.0, false, 1);
    ffmpeg(&[
        "-i",
        d.join("vid.mp4").to_str().unwrap(),
        "-i",
        hot_wav.to_str().unwrap(),
        "-map",
        "0:v:0",
        "-map",
        "1:a:0",
        "-c:v",
        "copy",
        "-c:a",
        "aac",
        "-b:a",
        "96k",
        "-threads",
        "1",
        "-fflags",
        "+bitexact",
        hot_mp4.to_str().unwrap(),
    ]);
    let m = cgsu::measure::loudness_in(&hot_mp4, bwrap_sandbox()).unwrap();
    assert!(
        m.true_peak.is_some_and(|tp| tp > -1.0),
        "mono hot AAC peak must exceed -1.0 dBTP without -ac 2 / pcm_s16le loss, got {:?}",
        m.true_peak
    );
    let notes = Notes {
        has_sound: true,
        target_lufs: m.integrated.unwrap_or(-14.0),
        ..Default::default()
    };
    let finding = run_check(
        "u.loudness",
        Some(&notes),
        &BTreeMap::new(),
        Some(std::fs::read(&hot_mp4).unwrap()),
        Vec::new(),
    );
    assert!(
        fails(&finding),
        "u.loudness must fail on hot mono peak: {finding:?}"
    );

    // 2. Mix mono WAV (0..0.5 s) + mono FLAC (0.5..1.0 s) at equal amplitude & gain 0.0
    let mut eq = Vec::with_capacity(frames / 2);
    for i in 0..(frames / 2) {
        let t = i as f64 / f64::from(sr);
        eq.push(0.25 * (2.0 * std::f64::consts::PI * 440.0 * t).sin());
    }
    let eq_wav = d.join("eq.wav");
    std::fs::write(
        &eq_wav,
        encode_bytes(sr, 1, SampleFormat::Float32, &eq).unwrap(),
    )
    .unwrap();
    let eq_flac = d.join("eq.flac");
    ffmpeg(&[
        "-i",
        eq_wav.to_str().unwrap(),
        "-c:a",
        "flac",
        eq_flac.to_str().unwrap(),
    ]);
    let style = ResolvedDemoStyle::resolve(&BTreeMap::new(), &[], false).unwrap();
    let entries = vec![
        (
            SoundEntry {
                role: "w".to_owned(),
                from: 0.0,
                at: vec![0.0],
                gain: 0.0,
                fade_in: 0.01,
                fade_out: 0.01,
            },
            eq_wav,
        ),
        (
            SoundEntry {
                role: "f".to_owned(),
                from: 0.0,
                at: vec![0.5],
                gain: 0.0,
                fade_in: 0.01,
                fade_out: 0.01,
            },
            eq_flac,
        ),
    ];
    let cues = prepare_cues_in(&entries, 1.0, -16.0, &style, bwrap_sandbox()).unwrap();
    let out_mp4 = d.join("mixed.mp4");
    mix_and_join_in(
        &entries,
        &cues,
        1.0,
        -16.0,
        StereoWidth::Mono,
        &d.join("vid.mp4"),
        &out_mp4,
        bwrap_sandbox(),
    )
    .unwrap();
    let dec = d.join("dec.wav");
    cgsu::measure::decode_to_wav_in(&out_mp4, cgsu::measure::FILM_FORMATS, &dec, bwrap_sandbox())
        .unwrap();
    let (info, samples) = cstt_cut::wav::decode_bytes(&std::fs::read(&dec).unwrap()).unwrap();
    assert_eq!(info.channels, 1, "mono film decode must stay 1-channel");
    let rms = |lo: usize, hi: usize| -> f64 {
        let slice = &samples[lo..hi];
        (slice.iter().map(|s| s * s).sum::<f64>() / slice.len() as f64).sqrt()
    };
    let r1 = rms(sr as usize / 10, 4 * sr as usize / 10);
    let r2 = rms(6 * sr as usize / 10, 9 * sr as usize / 10);
    let diff_db = (20.0 * (r1 / r2).log10()).abs();
    assert!(
        diff_db < 0.5,
        "mono WAV vs mono FLAC at equal gain differed by {diff_db:.2} dB (r1={r1:.4}, r2={r2:.4})"
    );
}

#[test]
fn u_language_tag_rejects_mismatch_and_filters_alt_by_locale() {
    let gb_entry = entry_view_from_toml(
        "cdst",
        "tone",
        "gb",
        "contract = 1\nabout = \"t\"\n[fields]\nlanguage-tag = \"en-GB\"\n",
    );
    let ch_entry = entry_view_from_toml(
        "cdst",
        "tone",
        "ch",
        "contract = 1\nabout = \"t\"\n[fields]\nlanguage-tag = \"de-CH\"\n",
    );

    let make_ord_and_made = |lang: &str, title: &str, alts: BTreeMap<String, String>| {
        let mut ord = order(
            brief(json!({
                "title": title,
                "alt": alts,
            })),
            json!([]),
        );
        ord.language = Some(lang.to_owned());
        let mut alt_map = BTreeMap::new();
        for (k, v) in alts {
            alt_map.insert(k, v);
        }
        let notes = Notes {
            seconds: 1.0,
            ..Default::default()
        };
        let mut settings = Map::new();
        settings.insert(checks::NOTES.to_owned(), json!(notes));
        let made = Made {
            outputs: Vec::new(),
            alt: alt_map,
            captions: Vec::new(),
            language: Some(lang.to_owned()),
            rights: Rights {
                holder: "t".to_owned(),
                license: "t".to_owned(),
                territories: vec!["001".to_owned()],
                audience: "general".to_owned(),
                third_party: Vec::new(),
            },
            people: Vec::new(),
            settings,
            prompt: None,
            seed: None,
            by: By::CODE,
            used_fields: BTreeMap::new(),
            not_followed: Vec::new(),
            adjustments: Vec::new(),
            check_results: Vec::new(),
            marks: Vec::new(),
        };
        (ord, made)
    };

    // 1. Failing and passing spelling under en-GB
    let gb_map = BTreeMap::from([("tone".to_owned(), gb_entry)]);
    let (ord_us, made_us) = make_ord_and_made(
        "en-GB",
        "The color changed",
        BTreeMap::from([("en-GB".to_owned(), "Plain view.".to_owned())]),
    );
    let f_us = checks::evaluate_check_in(
        "u.language_tag",
        &made_us,
        &ord_us.brief,
        &gb_map,
        &[],
        false,
        bwrap_sandbox(),
    );
    assert!(fails(&f_us), "en-GB must fail on 'color': {f_us:?}");

    let (ord_gb, made_gb) = make_ord_and_made(
        "en-GB",
        "The colour changed",
        BTreeMap::from([("en-GB".to_owned(), "Plain view.".to_owned())]),
    );
    let f_gb = checks::evaluate_check_in(
        "u.language_tag",
        &made_gb,
        &ord_gb.brief,
        &gb_map,
        &[],
        false,
        bwrap_sandbox(),
    );
    assert!(!fails(&f_gb), "en-GB must not fail on 'colour': {f_gb:?}");

    // 2. Bilingual de-CH + de-DE alt: active de-CH must ignore de-DE alt, while still catching title in de-CH
    let ch_map = BTreeMap::from([("tone".to_owned(), ch_entry)]);
    let (ord_bilingual, made_bilingual) = make_ord_and_made(
        "de-CH",
        "Grosse Strasse",
        BTreeMap::from([
            ("de-CH".to_owned(), "Grosse Strasse im Test.".to_owned()),
            ("de-DE".to_owned(), "Große Straße im Test.".to_owned()),
        ]),
    );
    let f_bi = checks::evaluate_check_in(
        "u.language_tag",
        &made_bilingual,
        &ord_bilingual.brief,
        &ch_map,
        &[],
        false,
        bwrap_sandbox(),
    );
    assert!(
        !fails(&f_bi),
        "de-CH order must not fail on sibling de-DE alt: {f_bi:?}"
    );
}

#[test]
fn stereo_width_shapes_mono_focused_and_wide() {
    use cgsu::brief::SoundEntry;
    use cgsu::sound::{mix_and_join_in, prepare_cues_in};
    use cgsu::style::{ResolvedDemoStyle, StereoWidth};
    use cstt_cut::wav::{SampleFormat, encode_bytes};

    let d = dir("stereo-width-shaping");
    let sr = 48_000_u32;
    let frames = sr as usize;
    let mut stereo = Vec::with_capacity(frames * 2);
    for i in 0..frames {
        let t = i as f64 / f64::from(sr);
        let l = 0.25 * (2.0 * std::f64::consts::PI * 440.0 * t).sin();
        let r = 0.25 * (2.0 * std::f64::consts::PI * 660.0 * t).sin();
        stereo.push(l);
        stereo.push(r);
    }
    let wav = d.join("wide.wav");
    std::fs::write(
        &wav,
        encode_bytes(sr, 2, SampleFormat::Float32, &stereo).unwrap(),
    )
    .unwrap();
    let vid = d.join("vid.mp4");
    test_film_cadence(&vid, 160, 120, 30, 1.0, false, 1);

    let style = ResolvedDemoStyle::resolve(&BTreeMap::new(), &[], false).unwrap();
    let entries = vec![(
        SoundEntry {
            role: "fx".to_owned(),
            from: 0.0,
            at: vec![0.0],
            gain: 0.0,
            fade_in: 0.01,
            fade_out: 0.01,
        },
        wav,
    )];
    let cues = prepare_cues_in(&entries, 1.0, -16.0, &style, bwrap_sandbox()).unwrap();

    let run_width = |name: &str, w: StereoWidth| -> f64 {
        let out = d.join(format!("{name}.mp4"));
        mix_and_join_in(&entries, &cues, 1.0, -16.0, w, &vid, &out, bwrap_sandbox()).unwrap();
        cgsu::measure::stereo_side_to_mid_ratio_in(&out, bwrap_sandbox())
            .unwrap()
            .unwrap()
    };

    let ratio_mono = run_width("mono", StereoWidth::Mono);
    let ratio_focused = run_width("focused", StereoWidth::Focused);
    let ratio_wide = run_width("wide", StereoWidth::Wide);
    assert!(ratio_mono <= 0.03, "mono side/mid={ratio_mono}");
    assert!(
        ratio_focused < ratio_wide * 0.6,
        "focused ({ratio_focused}) must narrow side/mid vs wide ({ratio_wide})"
    );
    assert!(ratio_wide >= 0.5, "wide must stay wide: {ratio_wide}");

    // Also widen a 1-channel mono WAV under `StereoWidth::Wide` so the all-pass
    // mono-to-stereo widening path is exercised (`side/mid` must rise above 0.12).
    let mono_samples: Vec<f64> = (0..frames)
        .map(|i| {
            let t = i as f64 / f64::from(sr);
            0.25 * (2.0 * std::f64::consts::PI * 440.0 * t).sin()
        })
        .collect();
    let mono_wav = d.join("mono.wav");
    std::fs::write(
        &mono_wav,
        encode_bytes(sr, 1, SampleFormat::Float32, &mono_samples).unwrap(),
    )
    .unwrap();
    let mono_entries = vec![(
        SoundEntry {
            role: "fx".to_owned(),
            from: 0.0,
            at: vec![0.0],
            gain: 0.0,
            fade_in: 0.01,
            fade_out: 0.01,
        },
        mono_wav,
    )];
    let mono_cues = prepare_cues_in(&mono_entries, 1.0, -16.0, &style, bwrap_sandbox()).unwrap();
    let widened_out = d.join("widened-from-mono.mp4");
    mix_and_join_in(
        &mono_entries,
        &mono_cues,
        1.0,
        -16.0,
        StereoWidth::Wide,
        &vid,
        &widened_out,
        bwrap_sandbox(),
    )
    .unwrap();
    let widened_ratio = cgsu::measure::stereo_side_to_mid_ratio_in(&widened_out, bwrap_sandbox())
        .unwrap()
        .unwrap();
    assert!(
        widened_ratio > 0.12,
        "StereoWidth::Wide on 1-ch mono must raise side/mid > 0.12, got {widened_ratio}"
    );
}

#[test]
fn prepare_cues_refuses_cue_rounding_past_film_end() {
    use cgsu::brief::SoundEntry;
    use cgsu::sound::prepare_cues_in;
    use cgsu::style::ResolvedDemoStyle;

    let d = dir("cue-round-past-end");
    let wav = d.join("tone.wav");
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=440:sample_rate=48000:duration=0.5",
        "-c:a",
        "pcm_s16le",
        wav.to_str().unwrap(),
    ]);
    let style = ResolvedDemoStyle::resolve(&BTreeMap::new(), &[], false).unwrap();
    let entries = vec![(
        SoundEntry {
            role: "chime".to_owned(),
            from: 0.0,
            at: vec![1.9996],
            gain: 0.0,
            fade_in: 0.0,
            fade_out: 0.0,
        },
        wav,
    )];
    let err = prepare_cues_in(&entries, 2.0, -16.0, &style, bwrap_sandbox()).unwrap_err();
    assert_eq!(err.code, cgs::Code::Invalid, "{err}");
}
