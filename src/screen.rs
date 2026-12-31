//! What a terminal shows after what it wrote: runs of cells with their colours.

use avt::{Color, Terminal};
use serde::{Deserialize, Serialize};

use crate::{Refusal, Result};

/// Neighbouring cells of one look. Colours are `c0`…`c15` (the design's) or `#rrggbb`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    /// The column where the run starts.
    pub x: u16,
    pub t: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fg: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bg: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub b: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Screen {
    pub rows: Vec<Vec<Run>>,
    /// Column and row of the cursor, where it shows.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cursor: Option<(u16, u16)>,
}

/// A box of cells: first column and row, width, height.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cells {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
}

pub struct Emulator(Terminal);

/// The six levels of the 256-colour cube.
const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];

fn colour(c: Color) -> String {
    let hex = |r: u8, g: u8, b: u8| format!("#{r:02x}{g:02x}{b:02x}");
    match c {
        Color::Indexed(i @ 0..=15) => format!("c{i}"),
        Color::Indexed(i @ 16..=231) => {
            let i = i - 16;
            let level = |n: u8| LEVELS[usize::from(n % 6)];
            hex(level(i / 36), level(i / 6), level(i))
        }
        Color::Indexed(i) => {
            let grey = 8 + (i - 232) * 10;
            hex(grey, grey, grey)
        }
        Color::RGB(c) => hex(c.r, c.g, c.b),
    }
}

impl Emulator {
    pub fn new(columns: u16, rows: u16) -> Result<Emulator> {
        Terminal::new(columns.into(), rows.into())
            .map(Emulator)
            .map_err(|e| Refusal::invalid(e.to_string()))
    }

    pub fn feed(&mut self, text: &str) {
        self.0.feed(text);
    }

    /// The characters of each row, one `char` a column; the second column of a wide character
    /// is a space.
    pub fn grid(&self) -> Vec<Vec<char>> {
        self.0
            .screen()
            .visible_rows()
            .map(|row| {
                row.cells()
                    .iter()
                    .map(|c| if c.width() == 0 { ' ' } else { c.char() })
                    .collect()
            })
            .collect()
    }

    /// The text on screen, one line a row, without trailing blanks.
    pub fn text(&self) -> String {
        let lines: Vec<String> = self
            .grid()
            .iter()
            .map(|row| row.iter().collect::<String>().trim_end().to_owned())
            .collect();
        lines.join("\n").trim_end().to_owned()
    }

    /// Where a text stands, the lowest place first: the newest output.
    pub fn find(&self, text: &str) -> Option<Cells> {
        let wanted: Vec<char> = text.chars().collect();
        if wanted.is_empty() {
            return None;
        }
        self.grid().iter().enumerate().rev().find_map(|(y, row)| {
            let x = row.windows(wanted.len()).position(|w| w == wanted)?;
            Some(Cells {
                x,
                y,
                w: wanted.len(),
                h: 1,
            })
        })
    }

    pub fn screen(&self) -> Screen {
        let rows = self
            .0
            .screen()
            .visible_rows()
            .map(|row| {
                let mut runs: Vec<Run> = Vec::new();
                for (x, cell) in row.cells().iter().enumerate() {
                    if cell.width() == 0 {
                        continue;
                    }
                    let pen = cell.pen();
                    let mut fg = pen.foreground().map(colour);
                    let mut bg = pen.background().map(colour);
                    if pen.is_inverse() {
                        (fg, bg) = (
                            Some(bg.unwrap_or_else(|| "ground".to_owned())),
                            Some(fg.unwrap_or_else(|| "ink".to_owned())),
                        );
                    }
                    let b = pen.is_bold();
                    let x = x as u16;
                    match runs.last_mut() {
                        // A wide character ends its run, so that what follows keeps its column.
                        Some(run)
                            if run.fg == fg
                                && run.bg == bg
                                && run.b == b
                                && usize::from(run.x) + run.t.chars().count() == usize::from(x)
                                && cell.width() == 1 =>
                        {
                            run.t.push(cell.char());
                        }
                        _ => runs.push(Run {
                            x,
                            t: cell.char().to_string(),
                            fg,
                            bg,
                            b,
                        }),
                    }
                }
                // Blank cells without a ground are nothing to draw.
                runs.retain(|r| r.bg.is_some() || !r.t.trim().is_empty());
                runs
            })
            .collect();
        let cursor = self
            .0
            .cursor()
            .position()
            .map(|(x, y)| (x as u16, y as u16));
        Screen { rows, cursor }
    }
}

/// The box around the cells that differ between two grids.
pub fn changed(before: &[Vec<char>], after: &[Vec<char>]) -> Option<Cells> {
    let mut found: Option<(usize, usize, usize, usize)> = None;
    for (y, row) in after.iter().enumerate() {
        for (x, c) in row.iter().enumerate() {
            let old = before.get(y).and_then(|r| r.get(x)).copied().unwrap_or(' ');
            if *c != old {
                let (x0, y0, x1, y1) = found.unwrap_or((x, y, x, y));
                found = Some((x0.min(x), y0.min(y), x1.max(x), y1.max(y)));
            }
        }
    }
    found.map(|(x0, y0, x1, y1)| Cells {
        x: x0,
        y: y0,
        w: x1 - x0 + 1,
        h: y1 - y0 + 1,
    })
}

/// Output without its control sequences, for looking for a text in it.
pub fn plain(output: &str) -> String {
    let mut out = String::with_capacity(output.len());
    let mut chars = output.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\x1b' => match chars.next() {
                Some('[') => {
                    while chars
                        .next()
                        .is_some_and(|c| !('\x40'..='\x7e').contains(&c))
                    {}
                }
                Some(']') => {
                    while let Some(c) = chars.next() {
                        if c == '\x07' || (c == '\x1b' && chars.next() == Some('\\')) {
                            break;
                        }
                    }
                }
                _ => {}
            },
            '\r' => {}
            '\n' | '\t' => out.push(c),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}
