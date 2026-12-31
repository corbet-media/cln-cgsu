//! What the session says about `expect` and about private things. A pure function of the brief
//! and the session, so that a session given again is judged again.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::Result;
use crate::brief::{Brief, Do, Expect, Show};
use crate::screen::{Emulator, plain};
use crate::session::{Recording, Session};

/// A step that did not hold. `note` may quote the program; it is only there when nothing in
/// the session is private.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Failed {
    pub step: String,
    pub note: String,
}

/// A step whose recording holds something private. It names the kind, never the text.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Private {
    pub step: String,
    pub what: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Judged {
    pub expect: Vec<Failed>,
    pub private: Vec<Private>,
}

impl Judged {
    pub fn ok(&self) -> bool {
        self.expect.is_empty() && self.private.is_empty()
    }

    /// One line a finding, each naming its step.
    pub fn lines(&self) -> Vec<String> {
        let private = self
            .private
            .iter()
            .map(|p| format!("step {}: the recording holds {}", p.step, p.what));
        let expect = self
            .expect
            .iter()
            .map(|f| format!("step {}: {}", f.step, f.note));
        private.chain(expect).collect()
    }
}

/// Prefixes under which well-known services issue keys.
const KEY_PREFIXES: [&str; 12] = [
    "sk-",
    "sk_live_",
    "ghp_",
    "gho_",
    "ghs_",
    "github_pat_",
    "glpat-",
    "xoxb-",
    "xoxp-",
    "AKIA",
    "AIza",
    "eyJ",
];

fn is_key_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || "-_+=.".contains(c)
}

/// A word that looks like a key: a known prefix with enough behind it, or a long mix of
/// capitals, small letters and digits.
fn looks_like_key(word: &str) -> bool {
    let prefixed = KEY_PREFIXES
        .iter()
        .any(|p| word.strip_prefix(p).is_some_and(|rest| rest.len() >= 12));
    let mixed = word.len() >= 32
        && word.chars().any(|c| c.is_ascii_uppercase())
        && word.chars().any(|c| c.is_ascii_lowercase())
        && word.chars().filter(char::is_ascii_digit).count() >= 4
        && !word.contains('.');
    prefixed || mixed
}

/// Whether `domain` is one that is reserved for examples.
fn is_example(domain: &str) -> bool {
    let domain = domain.to_ascii_lowercase();
    let mut labels = domain.rsplit('.');
    let top = labels.next().unwrap_or_default();
    top == "example" || top == "test" || top == "invalid" || labels.next() == Some("example")
}

fn has_address(text: &str) -> bool {
    let local = |c: char| c.is_ascii_alphanumeric() || "._%+-".contains(c);
    let host = |c: char| c.is_ascii_alphanumeric() || ".-".contains(c);
    text.match_indices('@').any(|(at, _)| {
        let before = text[..at].chars().next_back().is_some_and(local);
        let domain: String = text[at + 1..].chars().take_while(|c| host(*c)).collect();
        let domain = domain.trim_end_matches('.');
        let dotted = domain
            .rsplit_once('.')
            .is_some_and(|(_, top)| top.len() >= 2 && top.chars().all(|c| c.is_ascii_alphabetic()));
        before && dotted && !is_example(domain)
    })
}

/// A home folder of some machine. The cage's own, `/tmp/demo`, is none.
fn has_home(text: &str) -> bool {
    ["/home/", "/Users/", "/root/", "\\Users\\"]
        .iter()
        .any(|mark| {
            text.match_indices(mark)
                .any(|(at, _)| text[at + mark.len()..].starts_with(char::is_alphanumeric))
        })
}

/// What private thing a text holds, if any.
pub fn private(text: &str) -> Option<&'static str> {
    if text.contains("PRIVATE KEY-----") || text.split(|c| !is_key_char(c)).any(looks_like_key) {
        Some("what looks like a key or a token")
    } else if has_address(text) {
        Some("an e-mail address outside example domains")
    } else if has_home(text) {
        Some("a home folder")
    } else {
        None
    }
}

/// The end of a text, for a person who has to see what was there instead.
fn tail(text: &str) -> String {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let from = lines.len().saturating_sub(8);
    lines[from..].join(" | ").chars().take(600).collect()
}

pub fn judge(brief: &Brief, session: &Session) -> Result<Judged> {
    judge_with_scripts(brief, session, &BTreeMap::new())
}

pub fn judge_with_scripts(
    brief: &Brief,
    session: &Session,
    script_lines: &BTreeMap<String, String>,
) -> Result<Judged> {
    let mut judged = Judged::default();
    let mut scan = |step: &str, text: &str| {
        if let Some(what) = private(text)
            && !judged.private.iter().any(|p| p.step == step)
        {
            judged.private.push(Private {
                step: step.to_owned(),
                what: what.to_owned(),
            });
        }
    };
    scan("title", &brief.title);
    for (lang, text) in &brief.alt {
        scan(&format!("alt.{lang}"), text);
    }
    let mut failed = Vec::new();
    for step in &brief.steps {
        for said in brief.say.get(&step.id).into_iter().flat_map(|s| s.values()) {
            scan(&step.id, said);
        }
        scan(&step.id, step.text.as_deref().unwrap_or_default());
        scan(&step.id, step.look.as_deref().unwrap_or_default());
        if let Some(Expect::Text(expected)) = &step.expect {
            scan(&step.id, expected);
        }
        if let Some(line) = script_lines.get(&step.id) {
            scan(&step.id, line);
        }
    }
    for (k, line) in script_lines {
        if !brief.steps.iter().any(|s| s.id == *k) {
            scan(&format!("script.{k}"), line);
        }
    }
    match (&session.recording, &brief.show) {
        (Recording::Terminal { start, steps }, Show::Terminal(t)) => {
            let mut screen = Emulator::new(t.columns, t.rows)?;
            screen.feed(start);
            if let Some(first) = brief.steps.first() {
                scan(&first.id, &screen.text());
            }
            for (step, record) in brief.steps.iter().zip(steps) {
                record.typed.iter().for_each(|t| screen.feed(t));
                let mut output = String::new();
                for (_, text) in &record.output {
                    screen.feed(text);
                    output.push_str(text);
                }
                let output = plain(&output);
                scan(&step.id, &output);
                scan(&step.id, &screen.text());
                // What was typed is on screen but is not the program's answer.
                let answer = output.strip_prefix('\n').unwrap_or(&output);
                let held = match &step.expect {
                    None => true,
                    Some(Expect::Text(t)) => {
                        answer.contains(t) || (step.action != Do::Type && screen.find(t).is_some())
                    }
                    Some(Expect::Exit { exit }) => record.exit == Some(*exit),
                };
                let awaited = step.text.as_deref().filter(|_| step.action == Do::Wait);
                let came = awaited.is_none_or(|t| screen.find(t).is_some());
                if !held || !came {
                    let wanted = match (&step.expect, awaited) {
                        (_, Some(t)) if !came => format!("waited for {t:?}"),
                        (Some(Expect::Text(t)), _) => format!("expected {t:?}"),
                        (Some(Expect::Exit { exit }), _) => format!(
                            "expected exit code {exit}, got {}",
                            record.exit.map_or("none".to_owned(), |e| e.to_string())
                        ),
                        _ => String::new(),
                    };
                    failed.push(Failed {
                        step: step.id.clone(),
                        note: format!("{wanted}; there was: {}", tail(&screen.text())),
                    });
                }
            }
        }
        (Recording::Web { steps }, Show::Web(_)) => {
            for (step, record) in brief.steps.iter().zip(steps) {
                scan(&step.id, &record.page);
                if let Some(missing) = &record.missing {
                    failed.push(Failed {
                        step: step.id.clone(),
                        note: format!("{missing}; the page said: {}", tail(&record.page)),
                    });
                    // What follows was not reached.
                    break;
                } else if let Some(Expect::Text(t)) = &step.expect
                    && !record.page.contains(t.as_str())
                {
                    failed.push(Failed {
                        step: step.id.clone(),
                        note: format!("expected {t:?}; the page said: {}", tail(&record.page)),
                    });
                }
            }
        }
        _ => {}
    }
    // A note quotes the program; with anything private in the session it must not.
    if !judged.private.is_empty() {
        for f in &mut failed {
            f.note = "did not hold (not quoted: the recording holds private text)".to_owned();
        }
    }
    judged.expect = failed;
    Ok(judged)
}
