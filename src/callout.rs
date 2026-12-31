//! What a part draws on the film's own window (`graphic.markup`).
//!
//! The part is given a picture of the window in the middle of the time it stands for. Its `layer`,
//! which holds only what was drawn, is laid over the film: the text underneath stays sharp and
//! goes on moving.

use cgs::faces::Fonts;
use std::collections::BTreeMap;
use std::path::Path;

use serde_json::Value;

use crate::brief::{Brief, PartSpec, is_visual_part_kind};
use crate::measure::{Ffmpeg, PICTURE_FORMATS};
use crate::render::{RenderPlan, RenderQuality, RenderResult};
use crate::session::Session;
use crate::timing::{Plan, Window};
use crate::{Refusal, Result, scene};

/// A place in the film, in its pixels: left, top, width, height.
pub type Place = [u32; 4];

/// The output that holds what a part drew without the picture it drew on.
pub const LAYER: &str = "layer";

/// A picture of the window, taken for one part.
#[derive(Clone, Debug)]
pub struct Ground {
    /// PNG.
    pub bytes: Vec<u8>,
    pub place: Place,
}

/// A part that draws and was given no picture of its own to draw on.
pub fn draws_on_the_film(spec: &PartSpec) -> bool {
    is_visual_part_kind(&spec.kind) && spec.inputs.is_empty()
}

/// From when to when a part stands: its step, or from its click or its second to the end of the step
/// it falls into. `None`: it belongs to no moment and stands all the time.
pub fn span_of(spec: &PartSpec, plan: &Plan) -> Option<(f64, f64)> {
    if let Some(id) = &spec.on_step {
        let step = plan.step_marks.iter().find(|s| s.id == *id)?;
        return Some((step.from, step.to));
    }
    let from = match (&spec.at, &spec.on_click) {
        (Some(at), _) => *at.first()?,
        (None, Some(id)) => plan.click_marks.iter().find(|c| c.id == *id)?.at,
        (None, None) => return None,
    };
    let step = plan
        .step_marks
        .iter()
        .find(|s| from >= s.from && from < s.to);
    Some((from, step.map_or(plan.seconds, |s| s.to)))
}

/// What a film is drawn from.
#[derive(Clone, Copy)]
pub struct Film<'a> {
    pub brief: &'a Brief,
    pub plan: &'a Plan,
    pub session: &'a Session,
    pub design: &'a Value,
    pub fonts: &'a Fonts,
}

/// Pictures of the bare window for these parts, by role: no pointer, no zoom, no part on it.
pub fn grounds(
    tool: &cgs::tools::ToolCall<'_>,
    specs: &[&PartSpec],
    film: Film<'_>,
    dir: &Path,
    sandbox: bool,
) -> Result<BTreeMap<String, Ground>> {
    let Film {
        brief,
        plan,
        session,
        design,
        fonts,
    } = film;
    let wanted: Vec<(&str, f64)> = specs
        .iter()
        .filter(|spec| draws_on_the_film(spec))
        .map(|spec| {
            let middle = span_of(spec, plan).map_or(plan.poster, |(from, to)| (from + to) / 2.0);
            // Whole milliseconds, since the name of a picture is written from its second.
            (spec.role.as_str(), (middle * 1000.0).round() / 1000.0)
        })
        .collect();
    let (false, Some(window)) = (wanted.is_empty(), &plan.window) else {
        return Ok(BTreeMap::new());
    };
    let place = inside(window);

    let mut bare = plan.clone();
    bare.camera.clear();
    bare.pointer.clear();
    bare.clicks.clear();
    bare.keys.clear();
    bare.cuts.clear();
    let scene_dir = dir.join("bare");
    scene::materialize(
        &scene_dir,
        brief,
        &bare,
        session,
        design,
        &BTreeMap::new(),
        fonts,
    )?;
    let mut stills_at: Vec<f64> = wanted.iter().map(|(_, at)| *at).collect();
    stills_at.sort_by(f64::total_cmp);
    stills_at.dedup();
    let built = tool.build(
        &RenderPlan {
            scene_dir,
            width: plan.width,
            height: plan.height,
            fps: brief.fps,
            seconds: plan.seconds,
            cadence_step: 1,
            quality: RenderQuality::Draft,
            span: None,
            stills_at: stills_at.clone(),
        },
        &dir.join("bare-tool"),
    )?;
    let stills = built.parse_result::<RenderResult>()?.stills;

    let mut pictures = BTreeMap::new();
    for (at, name) in stills_at.iter().zip(&stills) {
        let still = dir.join("bare.png");
        write(&still, &built.read_file(name)?)?;
        let cut = dir.join("window.png");
        let [x, y, w, h] = place;
        Ffmpeg::new()
            .sandbox(sandbox)
            .input(&still, PICTURE_FORMATS)
            .args(["-vf", &format!("crop={w}:{h}:{x}:{y}:exact=1,format=rgb24")])
            .args(["-frames:v", "1", "-update", "1"])
            .run_to("window.png", &cut)?;
        pictures.insert(at.to_bits(), read(&cut)?);
    }
    wanted
        .into_iter()
        .map(|(role, at)| {
            let bytes = pictures.get(&at.to_bits()).cloned().ok_or_else(|| {
                Refusal::unavailable(format!("the tool gave no picture of second {at}"))
            })?;
            Ok((role.to_owned(), Ground { bytes, place }))
        })
        .collect()
}

/// The part of the window that shows the page or the terminal.
fn inside(window: &Window) -> Place {
    let px = |v: f64| v.round().max(0.0) as u32;
    [
        px(window.x + window.pad),
        px(window.y + window.title + window.pad),
        px(window.w - 2.0 * window.pad),
        px(window.h - window.title - 2.0 * window.pad),
    ]
}

fn read(path: &Path) -> Result<Vec<u8>> {
    std::fs::read(path).map_err(|e| Refusal::unavailable(format!("{}: {e}", path.display())))
}

fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    std::fs::write(path, bytes)
        .map_err(|e| Refusal::unavailable(format!("{}: {e}", path.display())))
}
