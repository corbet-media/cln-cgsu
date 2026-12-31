//! The `cgsu` program: demo commands, `schema`, `cgs` root store commands, and `run`/`declaration`.

#![forbid(unsafe_code)]

use std::process::ExitCode;

use cgsu::cage::RecordingCage;
use cgsu::commands;
use cgsu::generator::{Demo, KIND};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["schema", what] => {
            cgs::cli::schema_command(what, cgsu::brief::schema_files, |kind| match kind {
                KIND => Ok(cgsu::brief::brief_schema()),
                other => Err(format!("unknown kind {other:?}; expected {KIND}")),
            })
        }
        [
            "info" | "read" | "list" | "find" | "parts" | "note" | "offer" | "pick" | "plan"
            | "heard" | "returns" | "send" | "approve" | "manifest" | "reasons" | "propose"
            | "conform",
            ..,
        ] => ExitCode::from(cgs::cli::run_root(
            &args,
            &mut std::io::stdout(),
            &mut std::io::stderr(),
        )),
        _ => {
            let demo = Demo::new(RecordingCage::from_env());
            ExitCode::from(commands::main(
                &demo,
                &args,
                &mut std::io::stdout(),
                &mut std::io::stderr(),
            ))
        }
    }
}
