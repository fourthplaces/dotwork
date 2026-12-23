use super::super::*;

impl SessionStore {
    pub(super) fn apply_designer_patch_with_label(
        &self,
        session_id: &str,
        patch: &DesignerPatch,
        label: &str,
        author: &str,
    ) -> Result<(u64, Value, Option<String>), String> {
        let mut guard = self.write_session(session_id)?;
        let s = &mut *guard;
        let locked_params = s.focus.locked_params.clone();
        let filtered_params: Map<String, Value> = patch
            .set_params
            .iter()
            .filter(|(k, _)| !is_param_locked(k, &locked_params))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        let mutated = !filtered_params.is_empty()
            || !patch.set_roles.is_empty()
            || patch.set_scene.is_some()
            || patch.fire_cue.is_some();
        let mut cp_id = None;
        if mutated {
            if let Ok(d) = s.active_design_mut() {
                for (k, v) in &filtered_params {
                    d.params.insert(k.clone(), v.clone());
                }
                for (k, hex) in &patch.set_roles {
                    d.roles.insert(k.clone(), hex.clone());
                }
                if let Some(ref sc) = patch.set_scene {
                    d.scene = Some(sc.clone());
                    d.active_trigger = Some(sc.clone());
                }
                if let Some(ref cue) = patch.fire_cue {
                    d.active_trigger = Some(cue.clone());
                }
            }
            let mut tx = WorkspaceTransaction::new(author, "ai", label);
            tx.style_id = s.last_style_id.clone();
            tx.next_meta = Some(s.capture_meta());
            let commit = s.commit_workspace_preserving_provenance(tx)?;
            s.rev = commit.rev;
            cp_id = commit.checkpoint_id;
        }
        Ok((s.rev, s.snapshot_json(), cp_id))
    }

    pub async fn run_vision(
        &self,
        session_id: &str,
        op: VisionOp,
        image_bytes: &[u8],
        slot_id: Option<&str>,
    ) -> Result<VisionResult, String> {
        let result = self.vision.run(op, image_bytes).await?;

        let rev = {
            if let Some(mut s) = self.try_write_session(session_id) {
                let mut tx = WorkspaceTransaction::new("vision", "ai", "Vision lift");
                tx.record_history = false;
                if let Some(ref cutout) = result.cutout_png {
                    let hash = sha256_hex(cutout);
                    tx.ops.push(DocOp::PutBlob {
                        path: format!("assets/cutout-{}.png", &hash[..12]),
                        bytes: cutout.clone(),
                        media_type: Some("image/png".to_string()),
                        retention: Some(RetentionPolicy::Derived),
                    });
                    if let Ok(d) = s.active_design_mut() {
                        let target_slot = slot_id.filter(|id| !id.is_empty()).unwrap_or("source");
                        d.slot_assets
                            .insert(target_slot.to_string(), ("image/png".to_string(), cutout.clone()));
                    }
                }
                if let Some(ref mask) = result.mask_png {
                    let hash = sha256_hex(mask);
                    tx.ops.push(DocOp::PutBlob {
                        path: format!("assets/mask-{}.png", &hash[..12]),
                        bytes: mask.clone(),
                        media_type: Some("image/png".to_string()),
                        retention: Some(RetentionPolicy::Derived),
                    });
                    if let Ok(d) = s.active_design_mut() {
                        d.slot_assets
                            .insert("mask".to_string(), ("image/png".to_string(), mask.clone()));
                    }
                }
                if let Ok(c) = s.commit_workspace_preserving_provenance(tx) {
                    s.rev = c.rev;
                }
                Some(s.rev)
            } else {
                None
            }
        };

        if let Some(rev) = rev {
            self.emit(
                session_id,
                "vision_completed",
                rev,
                json!({ "provider": result.provider, "slotId": slot_id, "layers": result.layers.len() }),
            );
        }
        Ok(result)
    }
}
