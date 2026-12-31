---
name: cgsu
description: Make software demos (MP4 film, poster PNG, WebVTT captions, and step/click marks; plus local CLI session.json recording) from real caged terminal or web recordings.
---

# cgsu: software demos

1. **Look at `works/` first.** Run `cgsu list --store .` and `cgsu find --store . <words>` to inspect similar demos and `works/<name>/notes.md`. When derived `cds` entry fields disagree with the person's verbatim `words`, the person's words win.
2. **Code-made (`repeatable`) through recording cages and `tools/`.** No video or image model is asked. `cgsu` records real software inside a network-isolated cage (`RecordingCage`), judges expectations and privacy before anything leaves, computes camera/pointer/caption timing (`Plan`), and renders through `ToolsPort` (`tools/hyperframes/`, configured by `CGSU_ENGINE` / `CGSM_ENGINE`). Without a configured tool runtime, `cgsu run` refuses cleanly with `unavailable`.

## Kind & borders

| Order here (`demo.film`) | Send elsewhere instead |
|---|---|
| Real terminal CLI/TUI workflows (`show.terminal`) and local web app interactions (`show.web`) shown step by step with camera focus, pointer/key cues, and synced captions/audio | Kinetic typography or abstract motion without a recorded app (`cgsm`), live/AI camera clips (`cgsf`), static diagrams/markups (`cgsg`), slide decks (`cgsd`), live web pages (`cgsw`) |

`cgsu` composes `text.script` (`cgst`), `audio.voiceover` (`cgsa`), `graphic.markup` (`cgsg`), and `sound.effect` (`cgsz`) via `brief.parts` instead of synthesizing narration, callout graphics, or sound effects itself.

## Brief, `cds`, `parts`, and `rough`

- **Schema**: `schema/demo.film.brief.json` (`cgsu schema demo.film`).
- **Mandatory fields**: `title`, `alt` (`{ "<lang>": "..." }`), `show` (`terminal` or `web`), and `steps` (at least one non-hidden step). `rights` (`holder`, SPDX `license`, `territories`, `audience`) should be stated explicitly.
- **Dimensions & cadence**: `width` and `height` are even pixels `>= 16` (or omitted to follow `page.orientation` / `1920x1080`), `fps` in `{24, 25, 30, 50, 60}` (default `30`).
- **Program files & sessions**: pass program files in `order.inputs` with role `file` matching `brief.files` order, or pass a session saved via `cgsu record` with role `session` to re-render in another language/look without re-running the program.
- **Expectations & privacy**: `u.expect` fails loudly if any `expect` or `wait` fails; `u.private` scans all text and screen output for keys/tokens, real emails (use `@example.org`), and real home paths (`/tmp/demo` is allowed) and withholds the entire film and session if anything private leaks.
- **`cds` categories (`uses.toml`)**: supply `entries` across `brand`, `ui`, `journey`, `outline`, `motion`, `sound`, `page`, `tone`, `look`. Unfollowed fields are reported via `notFollowed`; person `words` override derived entry fields.
- **Faces**: the scene carries the design's faces as files (`faces.css`, `design-fonts/`) and sets the window bar, the captions and the terminal in `look.display-face`, `body-face` and `mono-face`. A family without a file is replaced and told in `adjustments`.
- **Parts (`brief.parts`)**: contract `text.script`, `audio.voiceover`, `graphic.markup`, or `sound.effect`. Use `onClick: "<stepId>"` or `onStep: "<stepId>"` on sound/voiceover parts to lock audio cues to demo `click`/`step` marks.
- **`rough: true`**: synthesizes a placeholder session with full `step` and `click` marks when `files` and `session` are omitted, forwards `rough` to contracted parts, and renders draft quality without running live software.

## Maker commands

- `cgsu record <brief.json> --out <dir>`: run the program in the cage and save `session.json`, `steps.jsonl`, and `session.cast` / PNG screenshots.
- `cgsu stills <brief.json> --at 0.5,2.0 --out <dir>` / `cgsu film <brief.json> --out draft.mp4`: inspect staged demo frames or draft MP4 from a session.
- `CGSU_ENGINE=<dir> cgsu run --order order.json --store <dir> --door <cds> [--routes <toml>]`: run `demo.film` through `cgs::kit` and evaluate all 21 `u.*` checks + `cdsq` `entry_checks`.

## Examples (`brief` payloads)

### Terminal demo (`show.terminal`)

```json
{
  "title": "todo",
  "alt": { "en": "A terminal: a task is added to a to-do list and listed." },
  "width": 1280,
  "height": 720,
  "fps": 30,
  "show": { "terminal": { "columns": 64, "rows": 16, "prompt": "$ " } },
  "files": ["bin/todo"],
  "steps": [
    { "id": "add", "do": "type", "text": "todo add Buy oat milk", "expect": "Added: Buy oat milk" }
  ],
  "say": { "add": { "en": "Add a task with one command." } },
  "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
}
```

### Web demo (`show.web`) with `sound.effect` on click

```json
{
  "title": "Notes",
  "alt": { "en": "A note is typed and saved on a web page." },
  "show": { "web": { "address": "notes.html", "width": 1280, "height": 720 } },
  "files": ["notes.html"],
  "steps": [
    { "id": "write", "do": "type", "on": "textbox \"Title\"", "text": "Water the plants" },
    { "id": "save", "do": "click", "on": "button \"Save\"", "expect": "Saved", "look": "Water the plants" }
  ],
  "say": {
    "write": { "en": "Type the note into the field." },
    "save": { "en": "Save adds it to the list immediately." }
  },
  "parts": [
    { "role": "click-sfx", "kind": "sound.effect", "onClick": "save", "brief": { "title": "Click", "event": "click" } }
  ],
  "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
}
```
