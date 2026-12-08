// `WasmStudioProject`: the web designer's project editor, the original pkg-studio class
// (libs/render-host/wasm/pkg-studio/runtime_wasm.d.ts):
//
//   constructor(project_json: string);
//   snapshotJson(): string;
//   executeJson(cmd_json: string): string;
//   evaluateTimelineJson(t_secs: number): string;
//
// Every behaviour is dotwork_studio::render_project::ProjectSession's; this file only crosses the
// wasm-bindgen boundary. Errors cross as JS strings, as the original threw them: the constructor's
// start with "Invalid RenderProject JSON: ", executeJson's with "Invalid ProjectCommand JSON: ".
// A command that can't apply is not an error but a `rejected` outcome.
//
// The exported items carry `//` comments only: a `///` comment would add JSDoc the original .d.ts
// doesn't have.
//
// The `#[wasm_bindgen]` expansion (`#[no_mangle]` exports, `unsafe fn` ABI conversions) is unsafe
// code; this module allows it so the crate can deny `unsafe_code` everywhere else. (Under a crate
// `forbid(unsafe_code)` no bindgen export compiles, this one or lib.rs's.)
#![allow(unsafe_code)]

use wasm_bindgen::prelude::*;

use dotwork_studio::render_project::ProjectSession;

#[wasm_bindgen]
pub struct WasmStudioProject {
    session: ProjectSession,
}

#[wasm_bindgen]
impl WasmStudioProject {
    // A `render-project/v2` project (what `upgradeProjectJson` returns), a Dotwork board, or an
    // older project with no schema. Revision 1, the first canvas selected.
    #[wasm_bindgen(constructor)]
    pub fn new(project_json: &str) -> Result<WasmStudioProject, JsValue> {
        Self::from_json(project_json).map_err(|error| JsValue::from_str(&error))
    }

    // `{revision, selected_canvas, can_undo, can_redo, project}`.
    #[wasm_bindgen(js_name = snapshotJson)]
    pub fn snapshot_json(&self) -> Result<String, JsValue> {
        Ok(self.session.snapshot_json())
    }

    // `{"cmd": ...}` to `{"outcome": "applied" | "no_op" | "rejected", ...}`.
    #[wasm_bindgen(js_name = executeJson)]
    pub fn execute_json(&mut self, cmd_json: &str) -> Result<String, JsValue> {
        self.execute_text(cmd_json).map_err(|error| JsValue::from_str(&error))
    }

    // The project's `SequenceFrame` at `t_secs` (dotwork-eval's timeline).
    #[wasm_bindgen(js_name = evaluateTimelineJson)]
    pub fn evaluate_timeline_json(&self, t_secs: f64) -> Result<String, JsValue> {
        Ok(self.session.evaluate_timeline_json(t_secs))
    }
}

// The same surface with plain-Rust errors, for native callers and tests (a `JsValue` can only be
// made on wasm32).
impl WasmStudioProject {
    pub fn from_json(project_json: &str) -> Result<Self, String> {
        ProjectSession::from_json(project_json).map(|session| Self { session })
    }

    pub fn execute_text(&mut self, cmd_json: &str) -> Result<String, String> {
        self.session.execute_json(cmd_json)
    }

    pub fn session(&self) -> &ProjectSession {
        &self.session
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Number, Value};

    const EXAMPLES: &str = include_str!("../../dotwork-runtime/tests/golden/project/examples.json");
    const GOLDEN: &str = include_str!("../../../render-host/test/fixtures/wasm-contract.golden.json");

    /// libs/render-host/test/wasmContract.test.ts's `stable`: sorted keys, JSON.stringify's numbers.
    fn stable(value: &Value) -> String {
        match value {
            Value::Array(items) => format!("[{}]", items.iter().map(stable).collect::<Vec<_>>().join(",")),
            Value::Object(fields) => {
                let mut keys: Vec<&String> = fields.keys().collect();
                keys.sort();
                let parts: Vec<String> = keys
                    .into_iter()
                    .map(|key| format!("{}:{}", serde_json::to_string(key).unwrap(), stable(&fields[key])))
                    .collect();
                format!("{{{}}}", parts.join(","))
            }
            Value::Number(number) => js_number(number),
            other => serde_json::to_string(other).unwrap(),
        }
    }

    fn js_number(number: &Number) -> String {
        match (number.as_i64(), number.as_u64(), number.as_f64()) {
            (Some(n), _, _) => n.to_string(),
            (_, Some(n), _) => n.to_string(),
            // Display drops a whole float's ".0" and prints the shortest round trip, as JS does for
            // every number this contract holds.
            (_, _, Some(n)) => format!("{n}"),
            _ => "null".to_string(),
        }
    }

    fn sig(value: &Value) -> String {
        dotwork_studio::sha256_hex(stable(value).as_bytes())[..16].to_string()
    }

    fn parse(text: &str) -> Value {
        serde_json::from_str(text).expect("JSON")
    }

    /// The test's `snapshot()`.
    fn snapshot(project: &WasmStudioProject) -> Value {
        let s = parse(&project.session().snapshot_json());
        let canvases: Vec<Value> = s["project"]["canvases"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| Value::from(format!("{}:{}", c["id"].as_str().unwrap(), c["title"].as_str().unwrap())))
            .collect();
        json!({
            "sig": sig(&s), "revision": s["revision"], "selected": s["selected_canvas"],
            "can_undo": s["can_undo"], "can_redo": s["can_redo"], "canvases": canvases,
        })
    }

    /// The test's `exec()`.
    fn exec(project: &mut WasmStudioProject, command: Value) -> Value {
        let response = parse(&project.execute_text(&command.to_string()).expect("a command"));
        json!({
            "response": { "sig": sig(&response), "outcome": response["outcome"] },
            "snapshot": snapshot(project),
        })
    }

    #[test]
    fn the_project_section_of_the_wasm_contract_golden() {
        let upgraded = dotwork_runtime::schema::upgrade_project_json(EXAMPLES).expect("upgradeProjectJson");
        let mut project = WasmStudioProject::from_json(&upgraded).expect("constructor");
        let initial = snapshot(&project);
        let timeline: Vec<Value> = [json!(0), json!(1), json!(2.5), json!(6), json!(100)]
            .into_iter()
            .map(|t| {
                let f = parse(&project.session().evaluate_timeline_json(t.as_f64().unwrap()));
                json!({ "t": t, "sig": sig(&f), "total": f["total_secs"], "active": f["active"] })
            })
            .collect();
        let rename = exec(&mut project, json!({"cmd": "rename_canvas", "canvas_id": "pop", "title": "Draft"}));
        let undo = exec(&mut project, json!({"cmd": "undo"}));
        let redo = exec(&mut project, json!({"cmd": "redo"}));
        let rejected = exec(&mut project, json!({"cmd": "rename_canvas", "canvas_id": "missing-canvas", "title": "Nope"}));
        let actual = json!({
            "initial": initial, "timeline": timeline, "rename": rename, "undo": undo, "redo": redo, "rejected": rejected,
        });

        let golden = parse(GOLDEN);
        let expected = &golden["contract"]["project"];
        // Section by section first, so a failure names the part that moved.
        for key in ["initial", "timeline", "rename", "undo", "redo", "rejected"] {
            assert_eq!(actual[key], expected[key], "project.{key} differs from the golden");
        }
        assert_eq!(&actual, expected);
    }

    #[test]
    fn errors_and_outcomes_cross_as_the_original_did() {
        let mut project = WasmStudioProject::from_json(EXAMPLES).expect("an upgraded project");
        assert_eq!(
            parse(&project.execute_text(r#"{"cmd": "remove_canvas", "canvas_id": "absent"}"#).unwrap()),
            json!({"outcome": "rejected", "code": "project.unknown_canvas", "message": "Unknown canvas 'absent'"})
        );
        assert_eq!(
            parse(&project.execute_text(r#"{"cmd": "rename_canvas", "canvas_id": "pop", "title": "pop"}"#).unwrap()),
            json!({"outcome": "no_op", "reason": "Title unchanged"})
        );
        assert_eq!(
            parse(&project.execute_text(r#"{"cmd": "select_canvas", "canvas_id": "tide"}"#).unwrap()),
            json!({"outcome": "applied", "revision": 1})
        );
        let error = project.execute_text("{").unwrap_err();
        assert!(error.starts_with("Invalid ProjectCommand JSON: "), "{error}");
        let error = project.execute_text(r#"{"cmd": "launch"}"#).unwrap_err();
        assert!(error.starts_with("Invalid ProjectCommand JSON: unknown variant `launch`"), "{error}");
        let error = WasmStudioProject::from_json("{").err().expect("bad JSON");
        assert!(error.starts_with("Invalid RenderProject JSON: "), "{error}");
        let error = WasmStudioProject::from_json(r#"{"schema": "render-project/v2", "title": "No id"}"#).err().unwrap();
        assert!(error.starts_with("Invalid RenderProject JSON: "), "{error}");
        assert_eq!(project.session().revision(), 1);
    }
}
