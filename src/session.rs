//! A recorded session: everything a film is drawn from (`cgsu record` saves `session.json`
//! so the film can be made again without re-running the program).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::brief::{Brief, Show};
use crate::{Refusal, Result};

/// The media type and output role of a session.
pub const ROLE: &str = "session";

/// What a terminal wrote at a time, as in the lines of an asciicast v2 file, in milliseconds
/// since the step's action.
pub type Event = (u32, String);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TerminalStep {
    pub id: String,
    /// `type`: what the terminal showed after each typed character.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub typed: Vec<String>,
    pub output: Vec<Event>,
    /// The exit code, where a command ended in this step.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit: Option<i32>,
}

/// A box in CSS pixels of the page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// A part of the page and the height of its smallest text (CSS pixels).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Spot {
    pub rect: Rect,
    pub text: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WebStep {
    pub id: String,
    /// The page before the action, with the thing in view: PNG, base64, twice the size.
    pub before: String,
    pub after: String,
    /// The thing clicked or typed into.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<Rect>,
    /// The thing after each typed character.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub typed: Vec<String>,
    /// Where to look afterwards.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<Spot>,
    /// The page's visible text and the values of its fields, for `expect` and the privacy scan.
    pub page: String,
    /// The text of a `look` or `expect` that was not found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub missing: Option<String>,
    /// Waited this long for what came, in milliseconds.
    pub waited: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum Recording {
    Terminal {
        /// What stood there before the first step.
        start: String,
        steps: Vec<TerminalStep>,
    },
    Web {
        steps: Vec<WebStep>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Session {
    pub recording: Recording,
}

impl Session {
    /// A session given as an input has to be of this brief.
    pub fn fits(&self, brief: &Brief) -> Result<()> {
        let ids: Vec<&str> = match &self.recording {
            Recording::Terminal { steps, .. } => steps.iter().map(|s| s.id.as_str()).collect(),
            Recording::Web { steps } => steps.iter().map(|s| s.id.as_str()).collect(),
        };
        let kind = matches!(
            (&self.recording, &brief.show),
            (Recording::Terminal { .. }, Show::Terminal(_)) | (Recording::Web { .. }, Show::Web(_))
        );
        if kind
            && ids
                .into_iter()
                .eq(brief.steps.iter().map(|s| s.id.as_str()))
        {
            Ok(())
        } else {
            Err(Refusal::invalid(
                "the session is not of this brief: its steps differ",
            ))
        }
    }

    pub fn to_json(&self) -> Result<Vec<u8>> {
        serde_json::to_vec(self).map_err(|e| Refusal::unavailable(e.to_string()))
    }

    pub fn from_json(bytes: &[u8]) -> Result<Session> {
        serde_json::from_slice(bytes).map_err(|e| Refusal::invalid(format!("session: {e}")))
    }
}
