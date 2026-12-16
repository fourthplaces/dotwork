#ifndef DOTWORK_PLAYER_FFI_H
#define DOTWORK_PLAYER_FFI_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct DotworkPlayerHandle DotworkPlayerHandle;

typedef struct {
    uint8_t params_changed;
    uint8_t feedback_clear;
    uint8_t feedback_warmup_frames;
    uint8_t feedback_resample;
    uint32_t width_px;
    uint32_t height_px;
} DotworkPassFrameFlags;

void dotwork_player_string_free(char *ptr);
const char *dotwork_player_last_error(void);

char *dotwork_player_preflight_json(const uint8_t *bytes, size_t len);
DotworkPlayerHandle *dotwork_player_create_from_json(
    const uint8_t *bytes,
    size_t len,
    const char *options_json_or_null
);
void dotwork_player_destroy(DotworkPlayerHandle *handle);

char *dotwork_player_interface_json(const DotworkPlayerHandle *handle);
char *dotwork_player_passes_json(const DotworkPlayerHandle *handle);
char *dotwork_player_media_json(const DotworkPlayerHandle *handle);

int32_t dotwork_player_set_param_json(
    DotworkPlayerHandle *handle,
    const char *id,
    const char *value_json
);
int32_t dotwork_player_clear_param(DotworkPlayerHandle *handle, const char *id);
int32_t dotwork_player_set_role(
    DotworkPlayerHandle *handle,
    const char *role,
    const char *hex
);
int32_t dotwork_player_go_to_scene_json(
    DotworkPlayerHandle *handle,
    const char *scene_id,
    const char *transition_json_or_null
);
int32_t dotwork_player_set_states_json(
    DotworkPlayerHandle *handle,
    const char *pins_json
);
int32_t dotwork_player_set_driver(
    DotworkPlayerHandle *handle,
    const char *id,
    double value
);
int32_t dotwork_player_fire_cue(DotworkPlayerHandle *handle, const char *id);
char *dotwork_player_roll_json(
    DotworkPlayerHandle *handle,
    const char *seed_or_null,
    const char *mode
);
char *dotwork_player_take_events_json(DotworkPlayerHandle *handle);

void dotwork_player_set_surface(
    DotworkPlayerHandle *handle,
    double width_pts,
    double height_pts,
    double scale,
    double mm_per_point
);
void dotwork_player_advance(DotworkPlayerHandle *handle, double dt_secs);
void dotwork_player_set_time(DotworkPlayerHandle *handle, double secs);
void dotwork_player_set_playing(DotworkPlayerHandle *handle, bool playing);
void dotwork_player_set_calm(DotworkPlayerHandle *handle, bool calm);

int32_t dotwork_player_open_frame_plan(
    DotworkPlayerHandle *handle,
    float y_sign,
    size_t offset_alignment,
    size_t *out_arena_len,
    size_t *out_pass_count
);
int32_t dotwork_player_eval_frame_into(
    DotworkPlayerHandle *handle,
    uint8_t *arena_ptr,
    size_t arena_len,
    DotworkPassFrameFlags *out_flags,
    size_t max_passes,
    uint32_t *out_frame_rate_hz
);

/* Single-source Rust Brushwork engine C ABI (shared across Apple Metal & Android). */
typedef struct DotworkBrushworkHandle DotworkBrushworkHandle;

DotworkBrushworkHandle *dotwork_brushwork_create_from_json(
    const uint8_t *book_bytes,
    size_t book_len,
    size_t max_instances
);
void dotwork_brushwork_destroy(DotworkBrushworkHandle *handle);
char *dotwork_brushwork_scenes_json(const DotworkBrushworkHandle *handle);
size_t dotwork_brushwork_total_dots(const DotworkBrushworkHandle *handle);
void dotwork_brushwork_set_pointer(
    DotworkBrushworkHandle *handle,
    double x_norm,
    double y_norm,
    bool active,
    bool down
);

int32_t dotwork_brushwork_step(
    DotworkBrushworkHandle *handle,
    double time_secs,
    double dt_secs,
    double width_px,
    double height_px,
    const char *scene_id_or_null,
    bool has_storyboard,
    double storyboard,
    bool calm,
    size_t *out_instance_count,
    size_t *out_scene_index
);

const uint8_t *dotwork_brushwork_instances_ptr(
    const DotworkBrushworkHandle *handle,
    size_t *out_byte_len
);
const float *dotwork_brushwork_params_ptr(
    const DotworkBrushworkHandle *handle,
    size_t *out_float_count
);

typedef struct DotworkBrushworkEntityBounds {
    uint32_t entity_index;
    uint32_t visible;
    float min_x;
    float min_y;
    float max_x;
    float max_y;
    float depth;
    float presence;
} DotworkBrushworkEntityBounds;

char *dotwork_brushwork_entities_json(const DotworkBrushworkHandle *handle);
const DotworkBrushworkEntityBounds *dotwork_brushwork_entity_bounds_ptr(
    const DotworkBrushworkHandle *handle,
    size_t *out_count
);
int32_t dotwork_brushwork_set_entity_override(
    DotworkBrushworkHandle *handle,
    size_t entity_index,
    float scale_mul,
    float alpha_mul,
    float offset_x,
    float offset_y
);
int32_t dotwork_brushwork_clear_entity_override(
    DotworkBrushworkHandle *handle,
    size_t entity_index
);
typedef struct DotworkAssetEntry {
    const char *key;
    const uint8_t *bytes;
    size_t len;
} DotworkAssetEntry;

typedef struct DotworkBrushworkEntityRange {
    uint32_t entity_index;
    uint32_t first;
    uint32_t count;
} DotworkBrushworkEntityRange;

DotworkBrushworkHandle *dotwork_brushwork_create_with_assets(
    const uint8_t *book_bytes,
    size_t book_len,
    const DotworkAssetEntry *assets,
    size_t asset_count,
    size_t max_instances
);
size_t dotwork_brushwork_instance_stride_bytes(void);
size_t dotwork_brushwork_params_f32_count(void);
int32_t dotwork_brushwork_step_between(
    DotworkBrushworkHandle *handle,
    double time_secs,
    double dt_secs,
    double width_px,
    double height_px,
    size_t from,
    size_t to,
    double progress,
    bool calm,
    size_t *out_instance_count,
    size_t *out_scene_index
);
bool dotwork_brushwork_set_transition(
    DotworkBrushworkHandle *handle,
    const char *mode,
    double strength,
    double fade,
    uint32_t seed
);
double dotwork_brushwork_transition_duration(
    const DotworkBrushworkHandle *handle,
    size_t from,
    size_t to
);
int32_t dotwork_brushwork_pick_entity(
    const DotworkBrushworkHandle *handle,
    float x_px,
    float y_px,
    float tolerance_px
);
const DotworkBrushworkEntityRange *dotwork_brushwork_entity_ranges_ptr(
    const DotworkBrushworkHandle *handle,
    size_t *out_count
);
void dotwork_brushwork_set_stroke_controls(
    DotworkBrushworkHandle *handle,
    float life,
    float length,
    float size
);
bool dotwork_brushwork_set_swirl(
    DotworkBrushworkHandle *handle,
    size_t scene,
    const char *id,
    size_t arrow_index,
    double speed,
    double width,
    double time
);
void dotwork_brushwork_clear_all_entity_overrides(
    DotworkBrushworkHandle *handle
);
bool dotwork_brushwork_set_role_override(
    DotworkBrushworkHandle *handle,
    const char *role,
    const char *hex
);
void dotwork_brushwork_clear_role_overrides(
    DotworkBrushworkHandle *handle
);
bool dotwork_brushwork_apply_preview_patch_json(
    DotworkBrushworkHandle *handle,
    const uint8_t *json_bytes,
    size_t json_len
);
void dotwork_brushwork_clear_preview_patch(
    DotworkBrushworkHandle *handle
);

#ifdef __cplusplus
}
#endif

#endif /* DOTWORK_PLAYER_FFI_H */
