//! Stages the HTML/CSS/JS demo scene program, `words.js`, `design.js`, session frame PNGs,
//! and any contracted visual part assets (`graphic.markup`).

use std::collections::BTreeMap;
use std::path::Path;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use cgs::faces::Fonts;
use serde_json::{Map, Value, json};

use crate::brief::Brief;
use crate::session::{Recording, Session};
use crate::timing::{self, Plan};
use crate::{Refusal, Result};

const INDEX: &str = include_str!("../scene/index.html");
const STYLE: &str = include_str!("../scene/scene.css");
const SCRIPT: &str = include_str!("../scene/scene.js");

fn pictures(session: &Session) -> Vec<&str> {
    match &session.recording {
        Recording::Terminal { .. } => Vec::new(),
        Recording::Web { steps } => steps
            .iter()
            .flat_map(|s| {
                [s.before.as_str(), s.after.as_str()]
                    .into_iter()
                    .chain(s.typed.iter().map(String::as_str))
            })
            .collect(),
    }
}

/// Generates WebVTT captions keyed by language when `plan.sentences` is non-empty.
pub fn captions_for(
    brief: &Brief,
    plan: &Plan,
    language: Option<&str>,
) -> BTreeMap<String, String> {
    let caption_language = plan
        .language
        .as_deref()
        .or(language)
        .or_else(|| brief.alt.keys().next().map(String::as_str))
        .unwrap_or("en");
    if plan.sentences.is_empty() {
        BTreeMap::new()
    } else {
        BTreeMap::from([(
            caption_language.to_owned(),
            timing::captions(&plan.sentences),
        )])
    }
}

/// Materializes the scene folder for `Engine`: `index.html`, `scene.css`, `scene.js`,
/// `words.js`, `design.js`, `assets/p*.png`, the design's faces (`faces.css`, `design-fonts/`),
/// and any contracted visual part files.
pub fn materialize(
    dir: &Path,
    brief: &Brief,
    plan: &Plan,
    session: &Session,
    design: &Value,
    visual_parts: &BTreeMap<String, Vec<u8>>,
    fonts: &Fonts,
) -> Result<()> {
    std::fs::create_dir_all(dir)
        .map_err(|e| Refusal::unavailable(format!("{}: {e}", dir.display())))?;

    let write_file = |rel: &str, bytes: &[u8]| -> Result<()> {
        let dest = dir.join(rel);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| Refusal::unavailable(format!("{}: {e}", parent.display())))?;
        }
        std::fs::write(&dest, bytes)
            .map_err(|e| Refusal::unavailable(format!("{}: {e}", dest.display())))
    };

    write_file("index.html", INDEX.as_bytes())?;
    write_file("scene.css", STYLE.as_bytes())?;
    write_file("scene.js", SCRIPT.as_bytes())?;
    write_file("faces.css", fonts.css("design-fonts").as_bytes())?;
    fonts.write_into(&dir.join("design-fonts"))?;

    for (i, picture) in pictures(session).into_iter().enumerate() {
        let bytes = BASE64
            .decode(picture)
            .map_err(|e| Refusal::invalid(format!("session picture p{i}: {e}")))?;
        write_file(&format!("assets/p{i}.png"), &bytes)?;
    }

    for (rel, bytes) in visual_parts {
        if !rel.starts_with("assets/parts/") || rel.len() <= "assets/parts/".len() {
            return Err(Refusal::invalid(format!(
                "visual part path {rel:?} must live under `assets/parts/`"
            )));
        }
        write_file(rel, bytes)?;
    }

    let mut words = Map::new();
    words.insert("title".to_owned(), json!(brief.title));
    words.insert(
        "plan".to_owned(),
        serde_json::to_value(plan).map_err(|e| Refusal::unavailable(e.to_string()))?,
    );
    let words_js = format!(
        "window.WORDS = {};\n",
        serde_json::to_string(&Value::Object(words))
            .map_err(|e| Refusal::unavailable(e.to_string()))?
    );
    write_file("words.js", words_js.as_bytes())?;

    let design_js = format!(
        "window.DESIGN = {};\n",
        serde_json::to_string(design).map_err(|e| Refusal::unavailable(e.to_string()))?
    );
    write_file("design.js", design_js.as_bytes())?;

    Ok(())
}
