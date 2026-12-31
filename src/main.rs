//! The `cgsu` program: demo commands, `schema`, `cgs` root store commands, and `run`/`declaration`.

#![forbid(unsafe_code)]

use std::path::Path;
use std::process::ExitCode;

use cgsu::cage::RecordingCage;
use cgsu::commands;
use cgsu::generator::{Demo, KIND};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["schema", "--write"] => {
            if let Err(e) = std::fs::create_dir_all("schema") {
                eprintln!("schema: {e}");
                return ExitCode::FAILURE;
            }
            for (name, text) in cgsu::brief::schema_files() {
                let path = Path::new("schema").join(name);
                if let Err(e) = std::fs::write(&path, text) {
                    eprintln!("{}: {e}", path.display());
                    return ExitCode::FAILURE;
                }
            }
            ExitCode::SUCCESS
        }
        ["schema", "--check"] => {
            for (name, expected) in cgsu::brief::schema_files() {
                let path = Path::new("schema").join(name);
                match std::fs::read_to_string(&path) {
                    Ok(actual) if actual == expected => {}
                    Ok(_) => {
                        eprintln!("stale schema: {}", path.display());
                        return ExitCode::from(3);
                    }
                    Err(e) => {
                        eprintln!("{}: {e}", path.display());
                        return ExitCode::FAILURE;
                    }
                }
            }
            ExitCode::SUCCESS
        }
        ["schema", kind] if *kind == KIND => {
            println!("{:#}", cgsu::brief::brief_schema());
            ExitCode::SUCCESS
        }
        ["schema", other] => {
            eprintln!("unknown kind {other:?}; expected {KIND}");
            ExitCode::FAILURE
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
