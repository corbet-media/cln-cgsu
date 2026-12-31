//! Integration test suite for `cgsu`.

mod briefs;
mod cage;
mod checks;
mod common;
mod conform;
mod flow;
mod parts;
mod parts_contract;
mod real;
mod real_door;
mod style;
mod tools;

/// The root answers it; this program chooses its commands itself and must pass the word on.
#[test]
fn the_program_says_its_version() {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_cgsu"))
        .arg("--version")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert!(
        String::from_utf8_lossy(&out.stdout).starts_with("cgsu "),
        "{out:?}"
    );
}
