//! Whole orders through the kit, with the real cage and a stand-in engine.

use cgs::reason::ReasonCode;
use cgs::store::{OrderState, Store, VersionQuery};
use serde_json::{Value, json};

use crate::common::{World, brief, order};

#[test]
fn a_demo_is_made_and_made_again_from_its_session() {
    let world = World::new("good");
    let first = order(brief(json!({})), json!([world.greet()]));
    let outcome = world.run(&first).unwrap();
    assert_eq!(
        outcome.state,
        OrderState::Made,
        "{:?}",
        world.store.rounds(first.order)
    );
    let outputs = world.outputs(&outcome);
    let roles: Vec<&str> = outputs.iter().map(|o| o.0.as_str()).collect();
    assert_eq!(roles, ["film", "poster"]);

    // Record the session once and replay it in German without running the program again.
    let session = serde_json::to_string(
        &cgsu::generator::record(
            &crate::common::recording_cage(),
            &cgsu::brief::Brief::from_map(&brief(json!({}))).unwrap(),
            &[crate::common::program("bin/greet")],
        )
        .unwrap(),
    )
    .unwrap();

    // Again, in German and without the program: the session is all it takes.
    let mut again = order(
        brief(json!({ "title": "gruss" })),
        json!([world.input("session", &session)]),
    );
    again.language = Some("de".to_owned());
    let outcome = world.run(&again).unwrap();
    assert_eq!(
        outcome.state,
        OrderState::Made,
        "{:?}",
        world.store.rounds(again.order)
    );
    let at = outcome.creations[0];
    let info = world
        .store
        .info(at.creation, VersionQuery::Version(at.version))
        .unwrap();
    assert_eq!(info.captions[0].language, "de");
    assert_eq!(info.language.as_deref(), Some("de"));

    // Ordering a language that `say` does not have is refused, never answered in English.
    let mut missing_lang = order(
        brief(json!({ "title": "salut" })),
        json!([world.input("session", &session)]),
    );
    missing_lang.language = Some("fr".to_owned());
    assert!(world.run(&missing_lang).is_err());

    // Rights stated in the brief reach the creation's info.
    let stated = order(
        brief(json!({
            "rights": {
                "holder": "Example Works",
                "license": "LicenseRef-Example",
                "territories": ["001"],
                "audience": "general"
            }
        })),
        json!([world.input("session", &session)]),
    );
    let outcome = world.run(&stated).unwrap();
    let at = outcome.creations[0];
    let info = world
        .store
        .info(at.creation, VersionQuery::Version(at.version))
        .unwrap();
    assert_eq!(info.rights.holder, "Example Works");
    assert_eq!(info.rights.license, "LicenseRef-Example");
}

fn refused(name: &str, over: Value) -> (Vec<(String, ReasonCode)>, String) {
    let world = World::new(name);
    let order = order(brief(over), json!([world.greet()]));
    let outcome = world.run(&order).unwrap();
    assert_eq!(outcome.state, OrderState::Abandoned);
    assert!(outcome.creations.is_empty());
    let recipe = world.store.rounds(order.order).unwrap().unwrap();
    assert!(recipe.rounds[0].outputs.is_empty(), "nothing of it leaves");
    let notes = recipe.rounds[0].made.settings["demo"].to_string();
    (world.reasons(&order), notes)
}

#[test]
fn a_program_that_changed_fails_the_order_loudly() {
    let (reasons, notes) = refused(
        "expect",
        json!({ "steps": [{ "id": "hello", "do": "type", "text": "greet hello Ada", "expect": "Hi, Ada" }] }),
    );
    assert_eq!(
        reasons,
        [
            ("cgs.format".to_owned(), ReasonCode::Format),
            ("u.expect".to_owned(), ReasonCode::Defect),
        ]
    );
    assert!(notes.contains("Hello, Ada."), "{notes}");
}

#[test]
fn a_private_recording_is_refused_and_not_quoted() {
    let (reasons, notes) = refused(
        "private",
        json!({ "steps": [{ "id": "hello", "do": "type", "text": "greet mail" }] }),
    );
    assert_eq!(
        reasons,
        [
            ("cgs.format".to_owned(), ReasonCode::Format),
            ("u.private".to_owned(), ReasonCode::Defect),
        ]
    );
    assert!(notes.contains("\"hello\""), "{notes}");
    assert!(!notes.contains("northline-post"), "{notes}");

    // Privacy scanning also catches leaks in `title`, `alt`, `step.look`, and `step.expect`.
    for leak in [
        json!({ "title": "Deploy /home/ada/prod" }),
        json!({ "alt": { "en": "Contact ada@northline-post.net for access" } }),
        json!({ "steps": [{ "id": "hello", "do": "type", "text": "greet hello Ada", "look": "/Users/ada/secret" }] }),
        json!({ "steps": [{ "id": "hello", "do": "type", "text": "greet hello Ada", "expect": "sk-1234567890abcdef" }] }),
    ] {
        let (_, n) = refused("private-fields", leak);
        assert!(n.contains("\"private\""), "{n}");
    }
}

#[test]
fn rough_session_honors_exit_expect_and_validates_rough_web_address() {
    let brief_val = brief(json!({
        "files": [],
        "steps": [{ "id": "bad", "do": "type", "text": "greet nothing", "expect": { "exit": 3 } }],
        "say": { "bad": { "en": "Fails." } }
    }));
    let b = cgsu::brief::Brief::from_map(&brief_val).unwrap();
    let sess = cgsu::timing::rough_session(&b);
    let judged = cgsu::judge::judge(&b, &sess).unwrap();
    assert!(judged.ok(), "{judged:?}");

    let mut bad_web = brief(json!({
        "files": [],
        "show": { "web": { "address": "../../etc/passwd", "width": 960, "height": 540 } },
        "steps": [{ "id": "open", "do": "open", "address": "notes.html" }],
        "say": {}
    }));
    assert!(cgsu::brief::Brief::from_map(&bad_web).is_err());
    bad_web.insert(
        "show".to_owned(),
        json!({ "web": { "address": "", "width": 960, "height": 540 } }),
    );
    assert!(cgsu::brief::Brief::from_map(&bad_web).is_err());
}

#[test]
fn a_film_too_small_to_read_is_refused() {
    let world = World::new("small");
    let order = order(
        brief(json!({ "width": 480, "height": 270 })),
        json!([world.greet()]),
    );
    assert_eq!(world.run(&order).unwrap().state, OrderState::Abandoned);
    assert_eq!(
        world.reasons(&order),
        [("u.readable".to_owned(), ReasonCode::TextUnreadable)]
    );
}

#[test]
fn a_program_without_its_files_is_refused() {
    let world = World::new("files");
    assert!(world.run(&order(brief(json!({})), json!([]))).is_err());
}

#[test]
fn record_film_and_declaration_commands_work() {
    use crate::common::{Fault, demo, dir, repository, stand_in_tools};
    use cgsu::commands;

    let demo = demo();
    let tools = stand_in_tools(Fault::None);
    let run = |args: &[&str]| {
        let args: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = commands::main_with_tools(&demo, &tools, &args, &mut out, &mut err);
        (
            code,
            String::from_utf8_lossy(&out).into_owned(),
            String::from_utf8_lossy(&err).into_owned(),
        )
    };

    let (code, decl, err) = run(&["declaration"]);
    assert_eq!(code, 0, "{err}");
    let decl: Value = serde_json::from_str(&decl).unwrap();
    assert_eq!(decl["letter"], "u");
    assert_eq!(decl["kinds"][0]["kind"], "demo.film");
    assert_eq!(decl["kinds"][0]["rough"], true);

    let out = dir("cli");
    let todo_brief = repository("examples/todo/brief.json");
    let rec_dir = out.join("recorded");
    let (code, _, err) = run(&[
        "record",
        todo_brief.to_str().unwrap(),
        "--out",
        rec_dir.to_str().unwrap(),
    ]);
    assert_eq!(code, 0, "{err}");
    assert!(rec_dir.join("session.json").is_file());
    assert!(rec_dir.join("steps.jsonl").is_file());
    let cast = std::fs::read_to_string(rec_dir.join("session.cast")).unwrap();
    assert!(cast.contains("\"version\":2"));
    assert!(cast.contains("Buy oat milk"), "{cast}");

    let draft = out.join("draft.mp4");
    let (code, _, err) = run(&[
        "film",
        todo_brief.to_str().unwrap(),
        "--session",
        rec_dir.join("session.json").to_str().unwrap(),
        "--language",
        "de",
        "--out",
        draft.to_str().unwrap(),
    ]);
    assert_eq!(code, 0, "{err}");
    assert!(draft.is_file());
}
