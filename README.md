# cgsu: demos

**Software shown in use, drawn from a real recording of the session.**

Records interactive terminal programs (in a caged PTY) or local web pages (in a caged headless browser), checks expectations and privacy before anything leaves, computes camera pan/zoom, pointer paths, reading holds, and WebVTT captions, composes contracted parts (`text.script`, `audio.voiceover`, `graphic.markup`, `sound.effect`), and renders `demo.film` (`film`, `poster`, `step` and `click` marks) through an external scene-rendering engine port.

## What `cgsu` makes — and where the border is

- **Makes**: `demo.film` (`Determinism::Repeatable`, `rough: true`) — recorded software walkthroughs (`video/mp4` H.264/yuv420p/BT.709, `image/png` poster, `text/vtt` captions, and `step` / `click` `MarkKind::Time` marks). CLI maker subcommands (`record`, `stills`, `film`) can also save replayable `session.json` files and contact sheets for local workflows. Audio mixing (`cstt-cut`) and prose tone checks (`cgs-tone`) run through those shared crates.
- **Composes from sibling generators**: `text.script` (`cgst`), `audio.voiceover` (`cgsa`), `graphic.markup` (`cgsg`), and `sound.effect` (`cgsz`) via `cgs` part assembly (`brief.parts`), aligning audio hits and captions to demo step/click marks.
- **Does NOT make**:
  - Live-action or AI-generated video clips (`cgsf`).
  - General motion graphics or kinetic typography not driven by a software recording (`cgsm`).
  - Standalone charts, diagrams, icons, or cards (`cgsg`), standalone speech/music (`cgsa`, `cgsz`), or live deployed web apps (`cgsw`).

## Layout

| Path | Holds |
|---|---|
| [skill/README.md](skill/README.md) | How to look at `works/` first, choose terminal vs web, write a brief, and respect borders |
| [skill/mistakes.md](skill/mistakes.md) | Typical demo defects (critic only, never maker) |
| [uses.toml](uses.toml) | Every `cds` field followed by `cgsu` (`brand`, `ui`, `journey`, `outline`, `motion`, `sound`, `page`, `tone`, `look`) and how |
| [orders/](orders/) | 8 ordinary self-contained orders verified with stand-in engine and parts |
| [line/](line/) | Integration line orders, answers, draft `cds` entries, and stand-in engine |
| [schema/](schema/) | JSON Schemas (`demo.film.brief.json`, `session.schema.json`) |
| [src/](src/) | Generator library, CLI, cages, recorders, timing/layout, scene, sound/measure, checks, tool render types |
| [tools/](tools/) | Tool catalog (`default.toml`) and tool binaries such as `hyperframes/` (`cgsu-hyperframes`) |
| [scene/](scene/) | Pure `seek(t)` HTML/CSS/JS scene program rendered through the active tool |
| [recorder/](recorder/) | Headless browser recording script (`web.mjs`) |
| [works/README.md](works/README.md) | Works made by this generator with their whole chain |

## Tools (`tools/`)

[tools/hyperframes/](tools/hyperframes/) provides `cgsu-hyperframes` (`facts` and `build --plan <plan.json> --out <dir>`) behind `cgs::tools::ToolsPort`, using `CGSU_ENGINE` (or `CGSM_ENGINE` for compatibility); without an engine configured, runs return `Refusal::unavailable` naming `CGSU_ENGINE` / `CGSM_ENGINE`. Web recording ([src/web.rs](src/web.rs)) receives `webRuntime` from the active tool's `ToolFacts` and requires `node`. `ffmpeg` and `ffprobe` run inside `bwrap` (`CGSU_SANDBOX=none` or `CGSM_SANDBOX=none` only inside an outer cage).

## Build and test

```sh
cargo build --locked
cargo test --locked
```

## Licence

The tools are licensed under LGPL-3.0-only WITH LGPL-3.0-linking-exception; see [LICENSE.md](LICENSE.md).
