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

#ifdef __cplusplus
}
#endif

#endif /* DOTWORK_PLAYER_FFI_H */
