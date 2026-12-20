use super::*;

pub(super) fn extract_last_component_name(chunk: &str) -> Option<String> {
    let mut last = None;
    for line in chunk.lines() {
        let trimmed = line.trim();
        let rest = trimmed
            .strip_prefix("public component ")
            .or_else(|| trimmed.strip_prefix("component "));
        if let Some(after) = rest {
            let ident: String = after
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
                .collect();
            if !ident.is_empty() {
                last = Some(ident);
            }
        }
    }
    last
}

pub(super) fn extract_first_op_target(ops: &Value) -> Option<String> {
    let first = ops.as_array()?.first()?.as_object()?;
    for key in ["targetId", "elementId", "nodeId", "component", "parentId", "instanceId"] {
        if let Some(s) = first.get(key).and_then(Value::as_str).filter(|s| !s.is_empty()) {
            return Some(s.to_string());
        }
    }
    None
}

pub(super) async fn handle_paperclip_verify(
    store: &SessionStore,
    ctx: &CallContext,
    args: Value,
    read_only: bool,
) -> Result<ToolReply, String> {
    let session_id = args
        .get("sessionId")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            let sessions = store.list_sessions();
            if sessions.len() == 1 {
                Some(sessions[0].session_id.clone())
            } else {
                None
            }
        });
    let requested_path = args
        .get("path")
        .and_then(Value::as_str)
        .map(|s| s.trim().trim_start_matches('/').trim_start_matches("pc/"))
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    if let Some(ref p) = requested_path {
        if p.contains("..") {
            return Err(format!("Invalid .pc path \"{p}\"."));
        }
    }
    let stage_requested = !read_only && args.get("stage").and_then(Value::as_bool).unwrap_or(false);
    if stage_requested && session_id.is_none() {
        return Err("paperclip_verify with `stage: true` requires \"sessionId\".".to_string());
    }
    let capture_visual = args
        .get("visual")
        .or_else(|| args.get("captureVisual"))
        .and_then(Value::as_bool)
        .unwrap_or(!read_only);

    // 1. Assemble virtual multi-file workspace (session pc/* + optional inline `files` + candidate `source`).
    let mut workspace_files: std::collections::BTreeMap<String, String> =
        std::collections::BTreeMap::new();
    let mut session_default_path: Option<String> = None;
    let mut session_files: std::collections::BTreeMap<String, String> =
        std::collections::BTreeMap::new();
    let mut extra_schema_jsons: std::collections::BTreeMap<String, String> =
        std::collections::BTreeMap::new();
    let mut lint_cfg = paperclip::LintConfig::default();

    if let Some(ref sid) = session_id {
        let (entries, pc_files) = store.list_pc_files(sid)?;
        session_default_path = entries
            .iter()
            .find(|e| e.active)
            .or_else(|| entries.first())
            .map(|e| e.path.clone());
        for (rel, content) in pc_files {
            workspace_files.insert(rel.clone(), content.clone());
            session_files.insert(rel, content);
        }
        if let Ok((_, snap)) = store.snapshot(sid) {
            if let Some(src_path) = snap.get("sourcePath").and_then(Value::as_str) {
                let root = std::path::Path::new(src_path);
                let anchor = if root.is_file() {
                    root.parent().unwrap_or(root)
                } else {
                    root
                };
                lint_cfg = paperclip::DotworkProjectConfig::load(anchor).paperclip.lint;
                let allowed_roots: Vec<std::path::PathBuf> = store
                    .allowed_roots()
                    .into_iter()
                    .map(|r| std::fs::canonicalize(&r).unwrap_or(r))
                    .collect();
                for dir in anchor.ancestors().take(4) {
                    if !allowed_roots.is_empty() {
                        let canon = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
                        if !allowed_roots.iter().any(|root| canon.starts_with(root)) {
                            break;
                        }
                    }
                    let engines_dir = dir.join("engines");
                    if let Ok(read_dir) = std::fs::read_dir(&engines_dir) {
                        for entry in read_dir.flatten() {
                            let schema_path = entry.path().join("schema.json");
                            if let Ok(raw) = std::fs::read_to_string(&schema_path) {
                                if let Ok(rel) = schema_path.strip_prefix(dir) {
                                    extra_schema_jsons
                                        .entry(rel.to_string_lossy().replace('\\', "/"))
                                        .or_insert(raw);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    if let Some(preset_str) = args.get("preset").and_then(Value::as_str) {
        match preset_str {
            "off" => lint_cfg.preset = paperclip::LintPreset::Off,
            "relaxed" => lint_cfg.preset = paperclip::LintPreset::Relaxed,
            "recommended" => lint_cfg.preset = paperclip::LintPreset::Recommended,
            "strict" => lint_cfg.preset = paperclip::LintPreset::Strict,
            _ => {}
        }
    }
    if let Some(extra) = args.get("files").and_then(Value::as_object) {
        for (k, v) in extra {
            if let Some(text) = v.as_str() {
                let rel = k.trim_start_matches('/').trim_start_matches("pc/");
                if !rel.is_empty() && !rel.contains("..") {
                    workspace_files.insert(rel.to_string(), text.to_string());
                }
            }
        }
    }

    let clean_path = requested_path
        .or(session_default_path)
        .unwrap_or_else(|| "main.pc".to_string());
    let before_pc = session_files.get(&clean_path).cloned();
    let candidate_source = match args.get("source").and_then(Value::as_str) {
        Some(src) => src.to_string(),
        None => before_pc.clone().ok_or_else(|| {
            format!(
                "paperclip_verify requires \"source\" (or an existing pc/{clean_path} in session)."
            )
        })?,
    };
    let auto_fix = args.get("autoFix").and_then(Value::as_bool).unwrap_or(false)
        || args.get("computeHeal").and_then(Value::as_bool).unwrap_or(false);
    let requested_variants: Vec<String> = args
        .get("variants")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();

    // 2-6. Delegate parse, workspace graph, multi-target lint, bounded autoFix, lowering,
    //      Design System Report Card, and host call-site generation to shared `dotwork_paperclip::verify`.
    let verified = dotwork_paperclip::verify_pc_workspace(&dotwork_paperclip::VerifyRequest {
        path: clean_path.clone(),
        source: candidate_source.clone(),
        files: workspace_files,
        extra_schema_jsons,
        lint_config: lint_cfg,
        auto_fix,
        variants: requested_variants,
    });

    let stall_scope = match session_id.as_deref() {
        Some(sid) => format!("{sid}:{clean_path}"),
        None => clean_path.clone(),
    };

    if !verified.valid {
        let diag_sig = verified
            .diagnostics
            .iter()
            .take(3)
            .map(|d| format!("{}:{}", d.code, d.message))
            .collect::<Vec<_>>()
            .join("|");
        let stall_directive = store.record_verify_failure(&stall_scope, &diag_sig);
        let receipt = dotwork_mcp_schema::VerificationReceipt::for_source(
            &clean_path,
            verified.target.as_deref().unwrap_or("html"),
            verified.fixed_source.as_deref().unwrap_or(&candidate_source),
            false,
            verified.error_count,
            verified.warning_count,
            None,
        );
        let mut err_val = serde_json::to_value(&verified).unwrap_or_else(|_| json!({ "ok": false, "valid": false }));
        if let Some(obj) = err_val.as_object_mut() {
            obj.insert("staged".to_string(), json!(false));
            obj.insert(
                "verificationReceipt".to_string(),
                serde_json::to_value(&receipt).unwrap_or(Value::Null),
            );
            if let Some(dir) = stall_directive {
                obj.insert("stallDirective".to_string(), json!(dir));
            }
        }
        return Ok(ToolReply::json(&err_val));
    }

    store.record_verify_success(&stall_scope);

    let effective_source = verified
        .fixed_source
        .clone()
        .unwrap_or_else(|| candidate_source.clone());
    let target = verified.target.clone().unwrap_or_else(|| "html".to_string());
    let lower_summary = verified.lower.clone().unwrap_or(Value::Null);
    let variant_evals = verified.variants.clone();
    let warning_count = verified.warning_count;
    let diagnostics = verified.diagnostics.clone();
    let components: Vec<String> = verified
        .host_usage
        .iter()
        .map(|h| h.component.clone())
        .collect();

    // 7. Optional visual capture via CapturePlan / FrameRenderer (graceful headless fallback).
    // Invariant I3: NEVER return stale pre-edit pixels when candidate `source` differs from the
    // committed session document (preventing false-positive visual verification).
    let mut captured_png: Option<Vec<u8>> = None;
    let mut image_source = "none".to_string();
    let mut capture_metrics: Option<Value> = None;
    let mut layout_report: Option<Value> = None;
    let mut visual_skipped_stale_candidate = false;
    if capture_visual {
        if let Some(ref sid) = session_id {
            let committed_source = store.read_pc_file(sid, &clean_path).ok().flatten();
            let candidate_differs_from_committed = args
                .get("source")
                .and_then(Value::as_str)
                .is_some()
                && committed_source.as_deref() != Some(effective_source.as_str());

            let times: Vec<f32> = args
                .get("times")
                .and_then(Value::as_array)
                .map(|arr| arr.iter().filter_map(Value::as_f64).map(|v| v as f32).collect())
                .unwrap_or_default();
            let mut pc_overrides = std::collections::BTreeMap::new();
            if candidate_differs_from_committed {
                pc_overrides.insert(clean_path.clone(), effective_source.clone());
                if let Some(extra) = args.get("files").and_then(Value::as_object) {
                    for (k, v) in extra {
                        if let Some(text) = v.as_str() {
                            let rel = k.trim_start_matches('/').trim_start_matches("pc/");
                            if !rel.is_empty() && !rel.contains("..") {
                                pc_overrides.insert(rel.to_string(), text.to_string());
                            }
                        }
                    }
                }
            }
            let plan = if !times.is_empty() {
                CapturePlan::Filmstrip {
                    times,
                    cue: None,
                    from_state: None,
                    to_state: None,
                    loop_period_secs: None,
                    preview_patch: None,
                    pc_overrides,
                }
            } else {
                CapturePlan::Single {
                    at_secs: None,
                    preview_patch: None,
                    pc_overrides,
                }
            };
            if let Ok(cap) = store
                .capture_visual_for_window(sid, ctx.window_id.as_deref(), &plan)
                .await
            {
                let is_stale_live_canvas =
                    candidate_differs_from_committed && cap.source.starts_with("live");
                if is_stale_live_canvas {
                    image_source = "candidate-uncommitted-skipped".to_string();
                    visual_skipped_stale_candidate = true;
                } else {
                    capture_metrics = serde_json::to_value(&cap.metrics).ok();
                    layout_report = cap.layout_report;
                    if let Some(png) = cap.contact_sheet_png {
                        captured_png = Some(png);
                        image_source = cap.source;
                    }
                }
            }
            if captured_png.is_none() && !candidate_differs_from_committed {
                if let Ok(obs) = store.observe(sid) {
                    if let Some(png) = obs.preview_png {
                        captured_png = Some(png);
                        image_source = "cached-preview".to_string();
                    }
                }
            } else if captured_png.is_none() && candidate_differs_from_committed {
                image_source = "candidate-uncommitted-skipped".to_string();
                visual_skipped_stale_candidate = true;
            }
        }
    }
    let _ = visual_skipped_stale_candidate;

    // 8. Optional non-destructive staging into `StagingSet` for Studio preview & 1-click approval.
    let mut staged_variation_id: Option<String> = None;
    let mut staging_state: Value = Value::Null;
    if stage_requested {
        if let Some(ref sid) = session_id {
            let vid = format!(
                "pc-verify-{}",
                clean_path.replace(['/', '.'], "-")
            );
            let label = args
                .get("label")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("Verified pc/{clean_path}"));
            let rationale = args
                .get("rationale")
                .and_then(Value::as_str)
                .unwrap_or("Validated by paperclip_verify with zero compiler errors.")
                .to_string();
            let op_val = serde_json::to_value(crate::reconciler::StateOp::PcReplace {
                path: clean_path.clone(),
                content: effective_source.clone(),
            })
            .map_err(|e| format!("failed to serialize PcReplace op: {e}"))?;
            let proposal = json!({
                "id": vid,
                "label": label,
                "rationale": rationale,
                "targetScope": format!("pc/{clean_path}"),
                "pcOps": [op_val],
            });
            store.set_agent_focus_connection(
                sid,
                &ctx.actor.id,
                Some(ctx.connection_id.as_str()),
                &ctx.actor.name,
                Some(clean_path.clone()),
                Some(clean_path.clone()),
                Some(clean_path.clone()),
                ParticipantActivity {
                    status: ActivityStatus::Proposing,
                    label: Some(format!("Staged verified pc/{clean_path}")),
                    target_scope: Some(format!("pc/{clean_path}")),
                },
                Some(300_000),
            );
            let (_, snap) = store.dispatch_command(
                sid,
                "variations.propose",
                &json!({ "variations": [proposal] }),
                "mcp",
                None,
            )?;
            staged_variation_id = Some(vid);
            staging_state = snap.get("staging").cloned().unwrap_or(Value::Null);
        }
    }

    // 9. Opt-in trajectory logging (active only when DOTWORK_LOG_TRAJECTORIES=1 or explicit path).
    let explicit_traj = match args
        .get("trajectoryPath")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
    {
        Some(path) => Some(store.check_path_allowed(&path)?),
        None => None,
    };
    let request_text = args
        .get("request")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("paperclip_verify")
        .to_string();
    let layout_passed: Option<bool> = if image_source.starts_with("headless-chrome") {
        // Fail closed when headless Chrome ran without emitting `#dw-matrix-report`.
        Some(
            layout_report
                .as_ref()
                .and_then(|r| r.get("failedCount").and_then(Value::as_u64))
                .is_some_and(|n| n == 0),
        )
    } else {
        layout_report
            .as_ref()
            .and_then(|r| r.get("failedCount").and_then(Value::as_u64))
            .map(|n| n == 0)
    };
    let visual_passed = if capture_visual {
        Some(captured_png.is_some() && layout_passed.unwrap_or(true))
    } else {
        None
    };
    let receipt = dotwork_mcp_schema::VerificationReceipt::for_source(
        &clean_path,
        &target,
        &effective_source,
        true,
        0,
        warning_count,
        visual_passed,
    );
    let trajectory_logged = crate::trajectory::maybe_log_trajectory(
        explicit_traj.as_deref(),
        session_id.clone(),
        Some(clean_path.clone()),
        request_text,
        before_pc,
        effective_source,
        captured_png.as_deref(),
    )
    .ok()
    .flatten()
    .map(|p| p.to_string_lossy().to_string());

    let payload = json!({
        "ok": layout_passed.unwrap_or(true),
        "valid": true,
        "stage": "verified",
        "path": clean_path,
        "target": target,
        "components": components,
        "errorCount": 0,
        "warningCount": warning_count,
        "autoFixableCount": verified.auto_fixable_count,
        "appliedFixCount": verified.applied_fix_count,
        "normalizedSlips": verified.normalized_slips,
        "fixedSource": verified.fixed_source,
        "diagnostics": diagnostics,
        "lintFindings": verified.lint_findings,
        "reportCard": verified.report_card,
        "hostUsage": verified.host_usage,
        "lowerSummary": lower_summary,
        "variantEvaluations": variant_evals,
        "visualAvailable": captured_png.is_some(),
        "imageSource": image_source,
        "captureMetrics": capture_metrics,
        "layoutReport": layout_report,
        "layoutPassed": layout_passed,
        "verificationReceipt": receipt,
        "staged": staged_variation_id.is_some(),
        "variationId": staged_variation_id,
        "staging": staging_state,
        "trajectoryLogged": trajectory_logged,
    });

    let mut reply = ToolReply::json(&payload);
    if let Some(ref png) = captured_png {
        reply = reply.with_png(png);
    }
    Ok(reply)
}

