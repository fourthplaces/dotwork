//! Session `code/*` & `engines/*` management, JS/TS bundling, workspace validation, and portable-GPU preludes.

use super::*;

impl SessionStore {
    pub fn list_code_files(&self, session_id: &str) -> Result<BTreeMap<String, String>, String> {
        let guard = self.read_session(session_id)?;
        let s = &*guard;
        Ok(s.workspace.text_map_under("code/"))
    }

    pub fn read_code_file(&self, session_id: &str, rel_path: &str) -> Result<Option<String>, String> {
        let clean = crate::code_bundler::normalize_code_path(rel_path)?;
        let guard = self.read_session(session_id)?;
        let s = &*guard;
        Ok(s.workspace.read_text(&format!("code/{clean}")))
    }

    pub fn write_code_file(
        &self,
        session_id: &str,
        rel_path: &str,
        content: &str,
    ) -> Result<Value, String> {
        self.write_code_file_as_actor(session_id, rel_path, content, "designer")
    }

    /// M28 (`P1-15`): Write a code document attributed to a verified transport `actor_id` so
    /// FieldLock ownership checks and audit history honor the caller's real principal.
    pub fn write_code_file_as_actor(
        &self,
        session_id: &str,
        rel_path: &str,
        content: &str,
        actor_id: &str,
    ) -> Result<Value, String> {
        let clean = crate::code_bundler::normalize_code_path(rel_path)?;
        let clean_actor = if actor_id.trim().is_empty() {
            "designer"
        } else {
            actor_id.trim()
        };
        let mut tx =
            WorkspaceTransaction::new(clean_actor, "user", format!("Edited code/{clean}"));
        tx.actor_id = Some(clean_actor.to_string());
        tx.ops.push(DocOp::PutText {
            path: format!("code/{clean}"),
            content: content.to_string(),
            media_type: None,
            retention: Some(RetentionPolicy::Versioned),
        });
        let (commit, report, _snap) = self.apply_workspace_transaction(session_id, tx)?;
        Ok(json!({
            "path": clean,
            "rev": commit.rev,
            "checkpointId": commit.checkpoint_id,
            "bundleOk": report.bundle_ok,
            "bundler": report.bundler.unwrap_or_else(|| "passthrough".to_string()),
            "diagnostics": report.code_diagnostics,
        }))
    }

    pub fn bundle_code_file(
        &self,
        session_id: &str,
        rel_path: &str,
        target: crate::code_bundler::BundleTarget,
    ) -> Result<crate::code_bundler::BundleOutput, String> {
        let clean = crate::code_bundler::normalize_code_path(rel_path)?;
        let code_files = {
            let guard = self.read_session(session_id)?;
            let s = &*guard;
            s.workspace.text_map_under("code/")
        };
        Ok(crate::code_bundler::bundle_code_entry(&code_files, &clean, target))
    }

    /// Collect and bundle any `script(..., target: "behavior")` referenced by `.pc` files (or
    /// fallback `code/behavior.ts` / `code/behavior.js`) into a portable ES2020 `behavior.js`.
    pub fn bundle_session_behavior_js(&self, session_id: &str) -> Result<Option<String>, String> {
        let (pc_files, code_files) = {
            let guard = self.read_session(session_id)?;
            let s = &*guard;
            (
                s.workspace.text_map_under("pc/"),
                s.workspace.text_map_under("code/"),
            )
        };
        if code_files.is_empty() {
            return Ok(None);
        }

        // 1. Look for explicit `script(..., target: "behavior")` in any `.pc` file
        let mut behavior_entry: Option<String> = None;
        for (path, src) in &pc_files {
            if let Ok(doc) = paperclip::parse_document(src, path) {
                for comp in &doc.components {
                    for sdecl in &comp.scripts {
                        let mut src_val = None;
                        let mut target_val = None;
                        for (k, v) in &sdecl.args {
                            if let Some(text) = v.as_str_like() {
                                if k == "src" {
                                    src_val = Some(text.to_string());
                                } else if k == "target" {
                                    target_val = Some(text.to_string());
                                }
                            }
                        }
                        if target_val.as_deref() == Some("behavior") {
                            if let Some(raw_src) = src_val {
                                let normalized = raw_src
                                    .trim_start_matches("../")
                                    .trim_start_matches("./")
                                    .trim_start_matches("code/");
                                if code_files.contains_key(normalized) {
                                    behavior_entry = Some(normalized.to_string());
                                    break;
                                }
                            }
                        }
                    }
                    if behavior_entry.is_some() {
                        break;
                    }
                }
            }
            if behavior_entry.is_some() {
                break;
            }
        }

        // 2. Fallback to conventional `code/behavior.ts` or `code/behavior.js`
        if behavior_entry.is_none() {
            for candidate in ["behavior.ts", "behavior.js"] {
                if code_files.contains_key(candidate) {
                    behavior_entry = Some(candidate.to_string());
                    break;
                }
            }
        }

        let Some(entry) = behavior_entry else {
            return Ok(None);
        };
        let out = crate::code_bundler::bundle_code_entry(
            &code_files,
            &entry,
            crate::code_bundler::BundleTarget::PortableBehavior,
        );
        if !out.ok {
            let summary = out
                .diagnostics
                .iter()
                .map(|d| d.message.as_str())
                .collect::<Vec<_>>()
                .join("; ");
            return Err(format!("failed to bundle behavior.js from code/{entry}: {summary}"));
        }
        Ok(Some(out.js))
    }

    /// Single-call AI validation endpoint: validates every `.pc` file against the active
    /// `TargetSchemaRegistry`, optionally checks `code/` bundling, and returns structured
    /// diagnostics + schemas so an AI can self-correct in one turn.
    pub fn validate_pc_workspace(
        &self,
        session_id: &str,
        check_code: bool,
    ) -> Result<Value, String> {
        let (pc_files, code_files, engine_files, project_root) = {
            let guard = self.read_session(session_id)?;
            let s = &*guard;
            (
                s.workspace.text_map_under("pc/"),
                s.workspace.text_map_under("code/"),
                s.workspace.text_map_under("engines/"),
                s.project_root.clone(),
            )
        };

        let reg = session_engine_registry(&engine_files);
        let schemas = reg.schema_registry();

        let mut loader = paperclip::MemoryFileLoader::default();
        for (k, v) in &pc_files {
            loader = loader.with_file(k.clone(), v.clone());
        }

        let linters = dotwork_paperclip::dotwork_linter_registry();
        let lint_cfg = project_root
            .as_deref()
            .map(|r| paperclip::DotworkProjectConfig::load(r).paperclip.lint)
            .unwrap_or_default();
        let mut pc_diagnostics = Vec::new();
        let mut all_ok = true;
        for path in pc_files.keys() {
            match paperclip::PcGraph::load(path, &loader) {
                Ok(graph) => {
                    let report =
                        paperclip::validate_graph_with_lint(&graph, &schemas, &linters, &lint_cfg);
                    for d in report.compiler_diagnostics {
                        if matches!(d.severity, paperclip::DiagnosticSeverity::Error) {
                            all_ok = false;
                        }
                        pc_diagnostics.push(json!({
                            "file": d.file,
                            "severity": d.severity,
                            "code": d.code,
                            "message": d.message,
                            "hint": d.hint,
                            "line": d.line,
                            "col": d.col,
                        }));
                    }
                    for f in report.lint.findings {
                        let d = f.diagnostic;
                        if matches!(d.severity, paperclip::DiagnosticSeverity::Error) {
                            all_ok = false;
                        }
                        pc_diagnostics.push(json!({
                            "file": d.file,
                            "severity": d.severity,
                            "code": d.code,
                            "ruleId": f.rule_id,
                            "message": d.message,
                            "hint": d.hint,
                            "related": f.related,
                            "fixContext": f.fix_context,
                            "line": d.line,
                            "col": d.col,
                        }));
                    }
                }
                Err(err) => {
                    all_ok = false;
                    pc_diagnostics.push(json!({
                        "file": path,
                        "severity": "error",
                        "code": "pc.parse",
                        "message": err,
                    }));
                }
            }
        }

        let mut code_diagnostics = Vec::new();
        if check_code {
            for path in code_files.keys() {
                let res = crate::code_bundler::bundle_code_entry(
                    &code_files,
                    path,
                    crate::code_bundler::BundleTarget::WebEsm,
                );
                if !res.ok {
                    all_ok = false;
                }
                for d in res.diagnostics {
                    code_diagnostics.push(d);
                }
            }
        }

        Ok(json!({
            "ok": all_ok,
            "pcFiles": pc_files.keys().cloned().collect::<Vec<_>>(),
            "codeFiles": code_files.keys().cloned().collect::<Vec<_>>(),
            "pcDiagnostics": pc_diagnostics,
            "codeDiagnostics": code_diagnostics,
            "schemas": schemas.list(),
        }))
    }
}

pub(in crate::sessions) fn custom_engines_summary(engine_files: &BTreeMap<String, String>) -> Vec<Value> {
    // Group custom engines by folder (`<name>/schema.json`, `<name>/engine.ts`)
    let mut custom = Vec::new();
    let mut folders: BTreeMap<String, (Option<String>, Option<String>)> = BTreeMap::new();
    for path in engine_files.keys() {
        if let Some((folder, file)) = path.split_once('/') {
            let entry = folders.entry(folder.to_string()).or_insert((None, None));
            if file == "schema.json" {
                entry.0 = Some(path.clone());
            } else if file == "engine.ts" || file == "engine.tsx" || file == "engine.js" {
                entry.1 = Some(path.clone());
            }
        }
    }
    for (folder, (schema_path, entry_path)) in folders {
        let parsed_schema = schema_path
            .as_ref()
            .and_then(|p| engine_files.get(p))
            .and_then(|raw| serde_json::from_str::<Value>(raw).ok());
        let target_id = parsed_schema
            .as_ref()
            .and_then(|v| v.get("id").and_then(Value::as_str).map(str::to_string))
            .unwrap_or_else(|| format!("custom/{folder}"));
        let label = parsed_schema
            .as_ref()
            .and_then(|v| v.get("label").and_then(Value::as_str).map(str::to_string))
            .unwrap_or_else(|| folder.clone());
        custom.push(json!({
            "folder": folder,
            "targetId": target_id,
            "label": label,
            "schemaPath": schema_path,
            "entryPath": entry_path,
        }));
    }
    custom
}

impl SessionStore {
    pub fn list_engine_files(&self, session_id: &str) -> Result<Value, String> {
        let engine_files = {
            let guard = self.read_session(session_id)?;
            let s = &*guard;
            s.workspace.text_map_under("engines/")
        };
        let reg = session_engine_registry(&engine_files);
        let custom = custom_engines_summary(&engine_files);
        Ok(json!({
            "files": engine_files,
            "customEngines": custom,
            "capabilities": reg.capabilities_list(),
        }))
    }

    pub fn read_engine_file(&self, session_id: &str, rel_path: &str) -> Result<Option<String>, String> {
        let clean = normalize_engine_path(rel_path)?;
        let guard = self.read_session(session_id)?;
        let s = &*guard;
        Ok(s.workspace.read_text(&format!("engines/{clean}")))
    }

    pub fn write_engine_file(
        &self,
        session_id: &str,
        rel_path: &str,
        content: &str,
    ) -> Result<Value, String> {
        self.write_engine_file_as_actor(session_id, rel_path, content, "designer")
    }

    /// M28 (`P1-15`): Write an engine document attributed to a verified transport `actor_id` so
    /// FieldLock ownership checks and audit history honor the caller's real principal.
    pub fn write_engine_file_as_actor(
        &self,
        session_id: &str,
        rel_path: &str,
        content: &str,
        actor_id: &str,
    ) -> Result<Value, String> {
        let clean = normalize_engine_path(rel_path)?;
        if clean.ends_with("schema.json") {
            let _: paperclip::TargetSchema = serde_json::from_str(content)
                .map_err(|e| format!("invalid TargetSchema JSON in engines/{clean}: {e}"))?;
        }
        let clean_actor = if actor_id.trim().is_empty() {
            "designer"
        } else {
            actor_id.trim()
        };
        let mut tx =
            WorkspaceTransaction::new(clean_actor, "user", format!("Edited engines/{clean}"));
        tx.actor_id = Some(clean_actor.to_string());
        tx.ops.push(DocOp::PutText {
            path: format!("engines/{clean}"),
            content: content.to_string(),
            media_type: None,
            retention: Some(RetentionPolicy::Versioned),
        });
        let (commit, report, _snap) = self.apply_workspace_transaction(session_id, tx)?;
        Ok(json!({
            "path": clean,
            "rev": commit.rev,
            "checkpointId": commit.checkpoint_id,
            "bundleOk": report.bundle_ok,
            "diagnostics": report.code_diagnostics,
        }))
    }

    pub fn bundle_engine_file(
        &self,
        session_id: &str,
        rel_path: &str,
    ) -> Result<crate::code_bundler::BundleOutput, String> {
        let clean = normalize_engine_path(rel_path)?;
        let engine_files = {
            let guard = self.read_session(session_id)?;
            let s = &*guard;
            s.workspace.text_map_under("engines/")
        };
        let mut out = crate::code_bundler::bundle_code_entry(
            &engine_files,
            &clean,
            crate::code_bundler::BundleTarget::WebEsm,
        );
        if out.ok {
            if let Some(prelude) = compile_portable_gpu_passes_prelude(&engine_files, &clean) {
                out.js = format!("{prelude}\n{}", out.js);
            }
        }
        Ok(out)
    }

}

/// When bundling a `portable-gpu` custom engine (`schema.json` declares `"runtime": "portable-gpu"`),
/// compiles its `passes/*.wgsl` through `dotwork_compiler::shader::portable_gpu` into GLSL ES 300
/// and returns a lightweight JS prelude hydrating `globalThis.__dotworkPortableGpuPasses[targetId]`.
fn compile_portable_gpu_passes_prelude(
    engine_files: &BTreeMap<String, String>,
    entry_rel: &str,
) -> Option<String> {
    let dir_prefix = match entry_rel.rsplit_once('/') {
        Some((dir, _)) if !dir.is_empty() => format!("{dir}/"),
        _ => String::new(),
    };
    let schema_key = format!("{dir_prefix}schema.json");
    let schema_raw = engine_files.get(&schema_key)?;
    let schema_val: Value = serde_json::from_str(schema_raw).ok()?;
    if schema_val.get("runtime").and_then(Value::as_str) != Some("portable-gpu") {
        return None;
    }
    let target_id = schema_val
        .get("id")
        .or_else(|| schema_val.get("target"))
        .and_then(Value::as_str)?
        .trim()
        .to_string();
    if target_id.is_empty() {
        return None;
    }

    let mut instance_fields: Vec<dotwork_compiler::shader::portable_gpu::InstanceFieldSpec> = Vec::new();
    if let Some(arr) = schema_val.get("instanceLayout").and_then(Value::as_array) {
        for item in arr {
            if let Ok(field) = serde_json::from_value(item.clone()) {
                instance_fields.push(field);
            }
        }
    }

    let passes_prefix = format!("{dir_prefix}passes/");
    let mut compiled_map = serde_json::Map::new();
    for (k, wgsl_src) in engine_files {
        let Some(pass_file) = k.strip_prefix(&passes_prefix) else {
            continue;
        };
        if !pass_file.ends_with(".wgsl") {
            continue;
        }
        let stem = pass_file.trim_end_matches(".wgsl");
        let is_present = stem == "present";
        let rel_wgsl = format!("passes/{pass_file}");
        let req = dotwork_compiler::shader::portable_gpu::PortableGpuPassRequest {
            id: stem.to_string(),
            file: rel_wgsl.clone(),
            wgsl_source: wgsl_src.clone(),
            blend: if is_present {
                dotwork_compiler::shader::portable_gpu::PortableBlendMode::None
            } else {
                dotwork_compiler::shader::portable_gpu::PortableBlendMode::PremultipliedAlpha
            },
            load_op: if is_present {
                dotwork_compiler::shader::portable_gpu::PortableLoadOp::Clear
            } else {
                dotwork_compiler::shader::portable_gpu::PortableLoadOp::Load
            },
            is_final_present: is_present,
            feedback_format: None,
            instance_layout: if is_present {
                Vec::new()
            } else {
                instance_fields.clone()
            },
            asset_textures: Vec::new(),
        };
        if let Ok(compiled) = dotwork_compiler::shader::portable_gpu::compile_portable_gpu_pass(&req) {
            let entry_json = json!({
                "glslEs300Vs": compiled.glsl_es300_vs,
                "glslEs300Fs": compiled.glsl_es300_fs,
                "glslVertexUboBlocks": compiled.glsl_vertex_ubo_blocks,
                "glslFragmentUboBlocks": compiled.glsl_fragment_ubo_blocks,
                "glslUsesFirstInstanceUniform": compiled.glsl_uses_first_instance_uniform,
            });
            compiled_map.insert(rel_wgsl, entry_json);
        }
    }

    if compiled_map.is_empty() {
        return None;
    }
    let id_json = serde_json::to_string(&target_id).ok()?;
    let passes_json = serde_json::to_string(&compiled_map).ok()?;
    Some(format!(
        "globalThis.__dotworkPortableGpuPasses = Object.assign(globalThis.__dotworkPortableGpuPasses || {{}}, {{ [{id_json}]: {passes_json} }});"
    ))
}
