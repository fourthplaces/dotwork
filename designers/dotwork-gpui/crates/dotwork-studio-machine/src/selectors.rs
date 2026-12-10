//! Pure selector projections turning `&DotworkState` into dumb UI view models.
//!
//! Mirrors `libs/studio/src/app/selectors.ts`.

use std::collections::BTreeMap;

use crate::look::DialModel;
use crate::state::{Artboard, DotworkState, GalleryProjectCard};

pub fn selected_board(state: &DotworkState) -> Option<&Artboard> {
    let id = state.selection.selected_board?;
    state.canvas.boards.iter().find(|b| b.id == id)
}

pub fn grouped_dials(board: &Artboard) -> BTreeMap<String, Vec<&DialModel>> {
    let mut groups: BTreeMap<String, Vec<&DialModel>> = BTreeMap::new();
    let Some(look) = &board.look else {
        return groups;
    };
    for dial in look.visible_dials() {
        groups.entry(dial.group.clone()).or_default().push(dial);
    }
    groups
}

pub fn filtered_gallery_projects(state: &DotworkState) -> Vec<&GalleryProjectCard> {
    let f = state.workspace.gallery_filter.as_str();
    state
        .workspace
        .gallery_projects
        .iter()
        .filter(|p| match f {
            "All" | "Recents" => true,
            "GPU" => matches!(
                p.engine,
                crate::state::EngineKind::GpuSkin | crate::state::EngineKind::Brushwork
            ),
            "SwiftUI" => p.engine == crate::state::EngineKind::SwiftUi,
            "HTML" => p.engine == crate::state::EngineKind::HtmlWeb,
            _ => true,
        })
        .collect()
}

pub fn zoom_percent(state: &DotworkState) -> u32 {
    (state.canvas.zoom * 100.0).round() as u32
}

pub fn can_undo(state: &DotworkState) -> bool {
    !state.undo_stack.is_empty()
}

pub fn can_redo(state: &DotworkState) -> bool {
    !state.redo_stack.is_empty()
}
