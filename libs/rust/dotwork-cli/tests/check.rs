//! `layerthing check`, run as the binary: an authored skin's diagnostics each appear once (the skin
//! is validated once, and lowered only when it has no problems), its warnings don't fail it, and a
//! LayerThing look folder is still checked the way the app reads it, alone or beside a skin.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{json, Value};

/// A fresh scratch folder under Cargo's per-crate test directory.
fn scratch(name: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("dotwork-cli-check").join(name);
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("scratch folder");
    folder
}

/// `layerthing check <path>`: its exit code and the JSON it prints.
fn check(path: &Path) -> (i32, Value) {
    let output = Command::new(env!("CARGO_BIN_EXE_layerthing")).arg("check").arg(path).output().expect("run layerthing");
    let result: Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
        panic!("{error}: {}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
    });
    (output.status.code().expect("an exit code"), result)
}

fn strings(value: &Value) -> Vec<String> {
    value.as_array().expect("a list").iter().map(|item| item.as_str().expect("text").to_string()).collect()
}

/// How many of `lines` contain `text`.
fn count(lines: &[String], text: &str) -> usize {
    lines.iter().filter(|line| line.contains(text)).count()
}

/// A skin that reads strictly; `params`, `passes` and `tail` are its JSON members.
fn write_skin(folder: &Path, params: &str, passes: &str, tail: &str) {
    let skin = format!(
        r#"{{
  "format": "dotwork.skin",
  "version": 1,
  "id": "check",
  "name": "Check",
  "runtimeClass": "sandboxed-gpu",
  "temporal": "continuous",
  "params": [{params}],
  "passes": [{passes}]{tail}
}}"#
    );
    std::fs::write(folder.join("skin.json"), skin).expect("skin.json");
}

/// The look `look_check` reads (dotwork-schema's look-check fixture); `dial_extra` lands in its dial.
fn write_look(folder: &Path, dial_extra: &str) {
    let look = format!(
        r#"{{
  "name": "Look",
  "outputs": [{{"kind": "web", "entry": "index.html"}}],
  "dials": [{{"id": "size", "type": "number", "min": 0, "max": 1, "default": 0.5{dial_extra}}}]
}}"#
    );
    std::fs::write(folder.join("look.json"), look).expect("look.json");
}

/// 0.55 isn't on a 0.1 step from 0: a warning, never a problem.
const OFF_STEP: &str = r#"{ "id": "level", "type": "number", "min": 0, "max": 1, "step": 0.1, "default": 0.55 }"#;
const OFF_STEP_WARNING: &str = "Param \"level\": default 0.55 isn't on its step";

#[test]
fn a_broken_skin_reports_each_problem_once() {
    let folder = scratch("broken");
    // Three problems of its own: a backwards range, a wgsl pass with no entry, an output nothing draws.
    let backwards = r#"{ "id": "gain", "type": "number", "min": 1, "max": 0, "default": 1 }"#;
    let no_entry = r#"{ "id": "main", "kind": "wgsl" }"#;
    write_skin(&folder, &format!("{backwards}, {OFF_STEP}"), no_entry, r#", "output": "glow.out""#);
    let (code, result) = check(&folder);
    assert_eq!(code, 1, "{result}");
    assert_eq!(result["ok"], json!(false));
    assert_eq!(result["name"], json!("Check"));
    let problems = strings(&result["problems"]);
    for problem in [
        "Param \"gain\": min 1 is above max 0.",
        "Pass \"main\" is a wgsl pass with no entry file.",
        "The skin's output is pass \"glow\", which isn't in the skin.",
    ] {
        assert_eq!(count(&problems, problem), 1, "{problem} in {problems:#?}");
    }
    let mut distinct = problems.clone();
    distinct.sort();
    distinct.dedup();
    assert_eq!(distinct.len(), problems.len(), "{problems:#?}");
    // The warnings come from the same validation, beside the problems.
    let warnings = strings(&result["warnings"]);
    assert_eq!(count(&warnings, OFF_STEP_WARNING), 1, "{warnings:#?}");
    assert_eq!(count(&problems, OFF_STEP_WARNING), 0, "{problems:#?}");

    // The same file named directly.
    let (code, direct) = check(&folder.join("skin.json"));
    assert_eq!(code, 1);
    assert_eq!(direct["problems"], result["problems"]);
}

#[test]
fn a_sound_skin_passes_with_its_warnings() {
    let folder = scratch("sound");
    write_skin(&folder, OFF_STEP, r#"{ "id": "main", "kind": "wgsl", "entry": "shader.wgsl" }"#, "");
    let (code, result) = check(&folder);
    assert_eq!(code, 0, "{result}");
    assert_eq!(result["ok"], json!(true));
    assert_eq!(result["problems"], json!([]));
    assert_eq!(count(&strings(&result["warnings"]), OFF_STEP_WARNING), 1, "{result}");
    assert!(result.get("look").is_none(), "{result}");
}

#[test]
fn a_look_folder_is_still_checked_as_before() {
    let good = scratch("good-look");
    write_look(&good, r#", "label": "Size""#);
    let (code, result) = check(&good);
    assert_eq!(code, 0, "{result}");
    assert_eq!(result["ok"], json!(true));
    assert_eq!(result["name"], json!("Look"));
    assert_eq!(result["problems"], json!([]));
    assert_eq!(result["unknownKeys"], json!([]));
    assert!(result.get("warnings").is_none(), "a look's result is look_check's: {result}");
    // A path to look.json means its folder.
    let (code, direct) = check(&good.join("look.json"));
    assert_eq!(code, 0);
    assert_eq!(direct, result);

    let typo = scratch("typo-look");
    write_look(&typo, r#", "lable": "Size""#);
    let (code, result) = check(&typo);
    assert_eq!(code, 1, "{result}");
    assert_eq!(result["ok"], json!(false));
    assert_eq!(strings(&result["unknownKeys"]), ["look.json: dials[0].lable"]);

    // A skin folder that is also a look keeps its look check, and both must pass.
    let both = scratch("skin-and-look");
    write_skin(&both, OFF_STEP, r#"{ "id": "main", "kind": "wgsl", "entry": "shader.wgsl" }"#, "");
    write_look(&both, r#", "label": "Size""#);
    let (code, result) = check(&both);
    assert_eq!(code, 0, "{result}");
    assert_eq!(result["ok"], json!(true));
    assert_eq!(result["look"]["ok"], json!(true));
    write_look(&both, r#", "lable": "Size""#);
    let (code, result) = check(&both);
    assert_eq!(code, 1, "{result}");
    assert_eq!(result["ok"], json!(false));
    assert_eq!(result["problems"], json!([]), "the skin itself is sound");
    assert_eq!(strings(&result["look"]["unknownKeys"]), ["look.json: dials[0].lable"]);
}
