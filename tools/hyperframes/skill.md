# HyperFrames (`cgsu-hyperframes`)

`cgsu-hyperframes` adapts the scene rendering stage of `demo.film` to the HyperFrames browser composition runner behind `cgs`'s `ToolsPort` (`facts` and `build --plan <file> --out <dir>`).

## Contract & staging

- The scene directory's `index.html` must contain `<div id="film">`. `cgsu-hyperframes` injects `data-composition-id="main"`, dimensions, fps, duration, and `data-no-timeline`, and wires `hf-seek` events to `window.film.seek(t)`.
- When `cadenceStep > 1`, `hf-seek` quantizes `e.detail.time` onto the stepped frame grid before calling `window.film.seek`, producing held frames (twos/threes/fours) deterministically.
- `CGSU_ENGINE` (or `CGSM_ENGINE`) names either the engine directory (`engine/node_modules/.bin/hyperframes` + `browser/chrome-headless-shell`) or an executable stand-in answering `facts` and `build`.

## Traps

- **Wall-clock time or CSS transitions**: scenes must derive every visual property solely from `t` passed to `window.film.seek(t)`; CSS animations/transitions and unseeded `Date.now()` cause nondeterministic frames or `u.flicker` faults.
- **Cage & sandbox**: under `bwrap`, `/proc` is mounted if supported and `HYPERFRAMES_CHROME_SANDBOX=1` stays set; telemetry and warm-update checks are disabled (`HYPERFRAMES_NO_TELEMETRY=1`, `DO_NOT_TRACK=1`). Only disable `CGSU_SANDBOX=none` when running inside an outer cage that forbids user namespaces.
- **CPU raster**: CI and verification pass `--no-browser-gpu`; never require GPU hardware rasterization in scene shaders or filters.
- **Silent vs muxed output**: `build` runs `hyperframes check` first and emits a silent H.264 MP4 (`silent.mp4`) or PNG stills (`stills[]`); `cgsu` mixes and measures WAV sound separately with `cstt-cut`.
