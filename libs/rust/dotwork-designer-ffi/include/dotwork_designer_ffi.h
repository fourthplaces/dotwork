#ifndef DOTWORK_DESIGNER_FFI_H
#define DOTWORK_DESIGNER_FFI_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

const char *dotwork_designer_last_error(void);
void dotwork_designer_string_free(char *ptr);

char *dotwork_designer_transition_selection_json(
    const char *state_json,
    const char *event_json,
    const char *ctx_json_or_null
);

char *dotwork_designer_decide_escape_json(const char *ctx_json);

char *dotwork_designer_transition_tool_json(
    const char *state_json,
    const char *event_json
);

/** Returns 1 if valid, 0 if stale/rejected, -1 on JSON error. */
int32_t dotwork_designer_validate_hit_fence_json(
    const char *expected_json,
    const char *incoming_json
);

/** Phase 2A: Pure portable EditSession transition (Begin -> Preview* -> Commit | Cancel). */
char *dotwork_designer_transition_edit_session_json(
    const char *state_json,
    const char *event_json
);

/** Phase 2B: Portable shortcut display label formatting (is_mac != 0, hold != 0). */
char *dotwork_designer_format_shortcut_label(
    const char *shortcut,
    int32_t is_mac,
    int32_t hold
);

/** Phase 2B: Portable command eligibility, keymap routing & spring-loaded hold tracking. */
char *dotwork_designer_transition_keymap_json(
    const char *active_holds_json,
    const char *commands_json,
    const char *env_json,
    const char *event_json
);

/** Phase 2B: Multi-word semantic concept-bucket Spotlight QuickFind ranking. */
char *dotwork_designer_search_quick_find_json(
    const char *items_json,
    const char *raw_query
);

/** Creative Exploration: Pure portable Exploration UI state transition (zero engine IDs). */
char *dotwork_designer_transition_exploration_json(
    const char *state_json,
    const char *event_json
);

/** Creative Exploration: Partition active engine-raised Chat knobs into live vs reroll. */
char *dotwork_designer_select_exploration_controls_json(
    const char *state_json
);

/** Creative Exploration: Build canonical StartExplorationRequest JSON (or "null" if no target). */
char *dotwork_designer_build_exploration_start_request_json(
    const char *state_json,
    const char *options_json_or_null
);

/**
 * Seam 2: Pure workspace shell transition (WorkspaceState + WorkspaceEvent ->
 * WorkspaceTransitionResult JSON `{ state, effects, changed, keyHandled }`).
 * An empty (non-null) `state_json` uses the default WorkspaceState.
 * Returns NULL on error (see dotwork_designer_last_error); free with dotwork_designer_string_free.
 */
char *dotwork_designer_transition_workspace_json(
    const char *state_json,
    const char *event_json
);

#ifdef __cplusplus
}
#endif

#endif /* DOTWORK_DESIGNER_FFI_H */
