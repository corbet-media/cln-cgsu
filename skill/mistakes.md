# Typical mistakes with software demos

Handed to a fresh blind critic only (`cgs` `docs/LAYOUT.md`). Every entry reports what goes wrong, how to spot it, and what to do.

## 1. Private secrets, real emails, or host paths in the recording
- **what goes wrong**: Recorded commands or sample data print API tokens (`sk-...`, `ghp_...`), real user email addresses, or `/home/<user>` paths (`u.private`).
- **how to spot it**: Inspect `poster` and terminal/web output frames (`cgsu stills`) for personal home folders, real domains outside `.example` / `.test` / `.invalid`, or token-shaped strings.
- **what to do**: Flag the exact step (`defect`, `u.private`) and replace sample data with `@example.org` and `/tmp/demo` paths before recording again.

## 2. Unreadable small UI or terminal text when zoomed out
- **what goes wrong**: Looked-at program text stays below `26 px` in the rendered film (or `480 px` phone width), making CLI output or form labels unreadable (`u.readable`).
- **how to spot it**: View `film` frames (`cgsu stills`) and `poster` at `480 px` width without zooming; check whether the `look` target box fills enough of the frame and whether caption text clears `4.5:1` contrast.
- **what to do**: Set `look` on the step to focus on the exact output line or UI control, raise film resolution, or shrink terminal columns/rows so cells scale up cleanly.

## 3. Hurried captions that vanish before a viewer finishes reading
- **what goes wrong**: Caption sentences stand shorter than `max(1.2 s, words * 0.35 s)` or overlap step transitions (`u.time`, `u.captions`).
- **how to spot it**: Compare sentence word count against step duration and check WebVTT timestamps for overlaps or overrun past `seconds`.
- **what to do**: Shorten `say` copy to concise plain clauses or increase `hold` seconds on the step.

## 4. Tiny pointer targets or missing click focus cues
- **what goes wrong**: Recorded web buttons/inputs fall below `ui.target-size` (`< 24 px` WCAG minimum, `u.target_size`) or the pointer clicks without a clear visual target ring.
- **how to spot it**: Check click frames via `cgsu stills` and verify target bounding boxes against `ui.target-size` and `ui.focus-indicator`.
- **what to do**: Enlarge the control hit area in the demo page (`>= 24x24 px`, `>= 44x44 px` for touch) and keep `look` pointed at the changed element.

## 5. Missing or wrong program expectations (`expect` / `wait` drift)
- **what goes wrong**: The demo script types a command or clicks a button that fails or shows different output than promised (`u.expect`), or waits silently past `LONGEST_WAIT` without a cut indicator.
- **how to spot it**: Check `u.expect` findings and watch whether the recorded UI actually displays the state described in `say` and `alt`.
- **what to do**: Fix the demo fixture or `expect` assertion; never leave a failing step or stale `alt` text.

## 6. One-frame flicker, unscripted jumps, or frozen holds
- **what goes wrong**: Web overlays toggle abruptly for one frame (`u.flicker`), camera pans jump without easing (`u.frame_jump`), or static holds exceed `0.5 s` of a single solid colour (`u.empty`).
- **how to spot it**: Scrub consecutive frames around typing overlays and camera moves via `cgsu stills`.
- **what to do**: Keep pure `seek(t)` transitions continuous, honour `ui.reduced-motion`, and verify overlay bounds match target boxes.

## 7. Off-beat audio cues, silent tracks, or clipped loudness
- **what goes wrong**: Contracted `sound.effect` hits miss the `click` frame, voiceover collides with `say` captions or exceeds `-1.0 dBTP` / drifts from target LUFS (`u.loudness`, `u.silence`, `u.stereo_width`).
- **how to spot it**: Listen with audio on and compare sound hit timestamps against `click:<id>` / `step:<id>` marks.
- **what to do**: Bind SFX parts with `onClick` / `onStep` rather than guessed seconds, and keep mix loudness within `±1.0 LU` of target.
