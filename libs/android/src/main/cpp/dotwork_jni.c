/*
 * Thin JNI bridge for Dotwork's single-source Rust player & Brushwork engines (`dotwork-player-ffi`).
 *
 * Zero simulation or expression-evaluation logic lives in C or Kotlin:
 *   - `DotworkNativeSession` wraps `dotwork_player_*` for multi-pass `dotwork/skin` bundles
 *     (zero-allocation `dotwork_player_eval_frame_into` directly into a direct ByteBuffer arena).
 *   - `DotworkNativeBrushwork` wraps `dotwork_brushwork_*` for painterly `dotwork/brushwork` bundles.
 *
 * Shares the exact same `dotwork_player_ffi.h` C ABI header as Apple Metal (`libs/swift/`).
 */

#include <jni.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#include "dotwork_player_ffi.h"

/* ============================================================================
 * Helpers
 * ============================================================================ */

static DotworkPlayerHandle *player_from_jlong(jlong raw) {
    return (DotworkPlayerHandle *)(uintptr_t)raw;
}

static DotworkBrushworkHandle *brushwork_from_jlong(jlong raw) {
    return (DotworkBrushworkHandle *)(uintptr_t)raw;
}

static jstring take_rust_string(JNIEnv *env, char *ptr, const char *fallback) {
    if (ptr == NULL) {
        return (*env)->NewStringUTF(env, fallback);
    }
    jstring out = (*env)->NewStringUTF(env, ptr);
    dotwork_player_string_free(ptr);
    return out;
}

/* ============================================================================
 * DotworkNativeSession (`dotwork/skin` multi-pass Rust Player C ABI)
 * ============================================================================ */

JNIEXPORT jstring JNICALL
Java_com_dotwork_player_DotworkNativeSession_nativeLastError(
    JNIEnv *env,
    jclass clazz
) {
    (void)clazz;
    const char *err = dotwork_player_last_error();
    return (*env)->NewStringUTF(env, err != NULL ? err : "");
}

JNIEXPORT jlong JNICALL
Java_com_dotwork_player_DotworkNativeSession_nativeCreate(
    JNIEnv *env,
    jclass clazz,
    jbyteArray bundle_json_bytes,
    jstring options_json_or_null
) {
    (void)clazz;
    if (bundle_json_bytes == NULL) {
        return 0;
    }
    jsize len = (*env)->GetArrayLength(env, bundle_json_bytes);
    if (len <= 0) {
        return 0;
    }
    jbyte *ptr = (*env)->GetByteArrayElements(env, bundle_json_bytes, NULL);
    if (ptr == NULL) {
        return 0;
    }
    const char *opts_c = NULL;
    if (options_json_or_null != NULL) {
        opts_c = (*env)->GetStringUTFChars(env, options_json_or_null, NULL);
    }
    DotworkPlayerHandle *handle = dotwork_player_create_from_json(
        (const uint8_t *)ptr,
        (size_t)len,
        opts_c
    );
    if (opts_c != NULL) {
        (*env)->ReleaseStringUTFChars(env, options_json_or_null, opts_c);
    }
    (*env)->ReleaseByteArrayElements(env, bundle_json_bytes, ptr, JNI_ABORT);
    return (jlong)(uintptr_t)handle;
}

JNIEXPORT void JNICALL
Java_com_dotwork_player_DotworkNativeSession_nativeDestroy(
    JNIEnv *env,
    jclass clazz,
    jlong handle_raw
) {
    (void)env;
    (void)clazz;
    DotworkPlayerHandle *handle = player_from_jlong(handle_raw);
    if (handle != NULL) {
        dotwork_player_destroy(handle);
    }
}

JNIEXPORT jstring JNICALL
Java_com_dotwork_player_DotworkNativeSession_nativeInterfaceJson(
    JNIEnv *env,
    jclass clazz,
    jlong handle_raw
) {
    (void)clazz;
    DotworkPlayerHandle *handle = player_from_jlong(handle_raw);
    if (handle == NULL) {
        return (*env)->NewStringUTF(env, "{}");
    }
    return take_rust_string(env, dotwork_player_interface_json(handle), "{}");
}

JNIEXPORT jstring JNICALL
Java_com_dotwork_player_DotworkNativeSession_nativePassesJson(
    JNIEnv *env,
    jclass clazz,
    jlong handle_raw
) {
    (void)clazz;
    DotworkPlayerHandle *handle = player_from_jlong(handle_raw);
    if (handle == NULL) {
        return (*env)->NewStringUTF(env, "{\"passes\":[]}");
    }
    return take_rust_string(env, dotwork_player_passes_json(handle), "{\"passes\":[]}");
}

JNIEXPORT jstring JNICALL
Java_com_dotwork_player_DotworkNativeSession_nativeMediaJson(
    JNIEnv *env,
    jclass clazz,
    jlong handle_raw
) {
    (void)clazz;
    DotworkPlayerHandle *handle = player_from_jlong(handle_raw);
    if (handle == NULL) {
        return (*env)->NewStringUTF(env, "{\"assets\":[]}");
    }
    return take_rust_string(env, dotwork_player_media_json(handle), "{\"assets\":[]}");
}

JNIEXPORT jint JNICALL
Java_com_dotwork_player_DotworkNativeSession_nativeSetParamJson(
    JNIEnv *env,
    jclass clazz,
    jlong handle_raw,
    jstring id,
    jstring value_json
) {
    (void)clazz;
    DotworkPlayerHandle *handle = player_from_jlong(handle_raw);
    if (handle == NULL || id == NULL || value_json == NULL) {
        return -1;
    }
    const char *id_c = (*env)->GetStringUTFChars(env, id, NULL);
    const char *val_c = (*env)->GetStringUTFChars(env, value_json, NULL);
    int32_t rc = dotwork_player_set_param_json(handle, id_c, val_c);
    (*env)->ReleaseStringUTFChars(env, value_json, val_c);
    (*env)->ReleaseStringUTFChars(env, id, id_c);
    return (jint)rc;
}

JNIEXPORT jint JNICALL
Java_com_dotwork_player_DotworkNativeSession_nativeClearParam(
    JNIEnv *env,
    jclass clazz,
    jlong handle_raw,
    jstring id
) {
    (void)clazz;
    DotworkPlayerHandle *handle = player_from_jlong(handle_raw);
    if (handle == NULL || id == NULL) {
        return -1;
    }
    const char *id_c = (*env)->GetStringUTFChars(env, id, NULL);
    int32_t rc = dotwork_player_clear_param(handle, id_c);
    (*env)->ReleaseStringUTFChars(env, id, id_c);
    return (jint)rc;
}

JNIEXPORT jint JNICALL
Java_com_dotwork_player_DotworkNativeSession_nativeSetRole(
    JNIEnv *env,
    jclass clazz,
    jlong handle_raw,
    jstring role,
    jstring hex
) {
    (void)clazz;
    DotworkPlayerHandle *handle = player_from_jlong(handle_raw);
    if (handle == NULL || role == NULL || hex == NULL) {
        return -1;
    }
    const char *role_c = (*env)->GetStringUTFChars(env, role, NULL);
    const char *hex_c = (*env)->GetStringUTFChars(env, hex, NULL);
    int32_t rc = dotwork_player_set_role(handle, role_c, hex_c);
    (*env)->ReleaseStringUTFChars(env, hex, hex_c);
    (*env)->ReleaseStringUTFChars(env, role, role_c);
    return (jint)rc;
}

JNIEXPORT jint JNICALL
Java_com_dotwork_player_DotworkNativeSession_nativeGoToSceneJson(
    JNIEnv *env,
    jclass clazz,
    jlong handle_raw,
    jstring scene_id,
    jstring transition_json_or_null
) {
    (void)clazz;
    DotworkPlayerHandle *handle = player_from_jlong(handle_raw);
    if (handle == NULL || scene_id == NULL) {
        return -1;
    }
    const char *sid_c = (*env)->GetStringUTFChars(env, scene_id, NULL);
    const char *tr_c = NULL;
    if (transition_json_or_null != NULL) {
        tr_c = (*env)->GetStringUTFChars(env, transition_json_or_null, NULL);
    }
    int32_t rc = dotwork_player_go_to_scene_json(handle, sid_c, tr_c);
    if (tr_c != NULL) {
        (*env)->ReleaseStringUTFChars(env, transition_json_or_null, tr_c);
    }
    (*env)->ReleaseStringUTFChars(env, scene_id, sid_c);
    return (jint)rc;
}

JNIEXPORT jint JNICALL
Java_com_dotwork_player_DotworkNativeSession_nativeSetStatesJson(
    JNIEnv *env,
    jclass clazz,
    jlong handle_raw,
    jstring pins_json
) {
    (void)clazz;
    DotworkPlayerHandle *handle = player_from_jlong(handle_raw);
    if (handle == NULL || pins_json == NULL) {
        return -1;
    }
    const char *pins_c = (*env)->GetStringUTFChars(env, pins_json, NULL);
    int32_t rc = dotwork_player_set_states_json(handle, pins_c);
    (*env)->ReleaseStringUTFChars(env, pins_json, pins_c);
    return (jint)rc;
}

JNIEXPORT jint JNICALL
Java_com_dotwork_player_DotworkNativeSession_nativeSetDriver(
    JNIEnv *env,
    jclass clazz,
    jlong handle_raw,
    jstring id,
    jdouble value
) {
    (void)clazz;
    DotworkPlayerHandle *handle = player_from_jlong(handle_raw);
    if (handle == NULL || id == NULL) {
        return -1;
    }
    const char *id_c = (*env)->GetStringUTFChars(env, id, NULL);
    int32_t rc = dotwork_player_set_driver(handle, id_c, (double)value);
    (*env)->ReleaseStringUTFChars(env, id, id_c);
    return (jint)rc;
}

JNIEXPORT jint JNICALL
Java_com_dotwork_player_DotworkNativeSession_nativeFireCue(
    JNIEnv *env,
    jclass clazz,
    jlong handle_raw,
    jstring id
) {
    (void)clazz;
    DotworkPlayerHandle *handle = player_from_jlong(handle_raw);
    if (handle == NULL || id == NULL) {
        return -1;
    }
    const char *id_c = (*env)->GetStringUTFChars(env, id, NULL);
    int32_t rc = dotwork_player_fire_cue(handle, id_c);
    (*env)->ReleaseStringUTFChars(env, id, id_c);
    return (jint)rc;
}

JNIEXPORT void JNICALL
Java_com_dotwork_player_DotworkNativeSession_nativeSetSurface(
    JNIEnv *env,
    jclass clazz,
    jlong handle_raw,
    jdouble width_pts,
    jdouble height_pts,
    jdouble scale,
    jdouble mm_per_point
) {
    (void)env;
    (void)clazz;
    DotworkPlayerHandle *handle = player_from_jlong(handle_raw);
    if (handle != NULL) {
        dotwork_player_set_surface(
            handle,
            (double)width_pts,
            (double)height_pts,
            (double)scale,
            (double)mm_per_point
        );
    }
}

JNIEXPORT void JNICALL
Java_com_dotwork_player_DotworkNativeSession_nativeAdvance(
    JNIEnv *env,
    jclass clazz,
    jlong handle_raw,
    jdouble dt_secs
) {
    (void)env;
    (void)clazz;
    DotworkPlayerHandle *handle = player_from_jlong(handle_raw);
    if (handle != NULL) {
        dotwork_player_advance(handle, (double)dt_secs);
    }
}

JNIEXPORT void JNICALL
Java_com_dotwork_player_DotworkNativeSession_nativeSetTime(
    JNIEnv *env,
    jclass clazz,
    jlong handle_raw,
    jdouble secs
) {
    (void)env;
    (void)clazz;
    DotworkPlayerHandle *handle = player_from_jlong(handle_raw);
    if (handle != NULL) {
        dotwork_player_set_time(handle, (double)secs);
    }
}

JNIEXPORT void JNICALL
Java_com_dotwork_player_DotworkNativeSession_nativeSetPlaying(
    JNIEnv *env,
    jclass clazz,
    jlong handle_raw,
    jboolean playing
) {
    (void)env;
    (void)clazz;
    DotworkPlayerHandle *handle = player_from_jlong(handle_raw);
    if (handle != NULL) {
        dotwork_player_set_playing(handle, playing == JNI_TRUE);
    }
}

JNIEXPORT void JNICALL
Java_com_dotwork_player_DotworkNativeSession_nativeSetCalm(
    JNIEnv *env,
    jclass clazz,
    jlong handle_raw,
    jboolean calm
) {
    (void)env;
    (void)clazz;
    DotworkPlayerHandle *handle = player_from_jlong(handle_raw);
    if (handle != NULL) {
        dotwork_player_set_calm(handle, calm == JNI_TRUE);
    }
}

JNIEXPORT jint JNICALL
Java_com_dotwork_player_DotworkNativeSession_nativeOpenFramePlan(
    JNIEnv *env,
    jclass clazz,
    jlong handle_raw,
    jfloat y_sign,
    jint offset_alignment,
    jintArray out_info
) {
    (void)clazz;
    DotworkPlayerHandle *handle = player_from_jlong(handle_raw);
    if (handle == NULL) {
        return -1;
    }
    size_t arena_len = 0;
    size_t pass_count = 0;
    size_t align = offset_alignment > 0 ? (size_t)offset_alignment : 256u;
    int32_t rc = dotwork_player_open_frame_plan(
        handle,
        (float)y_sign,
        align,
        &arena_len,
        &pass_count
    );
    if (rc == 0 && out_info != NULL && (*env)->GetArrayLength(env, out_info) >= 2) {
        jint info[2];
        info[0] = (jint)arena_len;
        info[1] = (jint)pass_count;
        (*env)->SetIntArrayRegion(env, out_info, 0, 2, info);
    }
    return (jint)rc;
}

/*
 * Zero-allocation 60/120fps skin frame evaluator:
 * Writes all passes' uniform blocks directly into `arena_direct_buf` and packs 6 ints per pass
 * (`paramsChanged, feedbackClear, feedbackWarmupFrames, feedbackResample, widthPx, heightPx`)
 * into `out_flags_ints`. Returns recommended `frameRateHz` (>= 0) on success, or negative error code.
 */
JNIEXPORT jint JNICALL
Java_com_dotwork_player_DotworkNativeSession_nativeEvalFrameInto(
    JNIEnv *env,
    jclass clazz,
    jlong handle_raw,
    jobject arena_direct_buf,
    jintArray out_flags_ints,
    jint pass_count
) {
    (void)clazz;
    DotworkPlayerHandle *handle = player_from_jlong(handle_raw);
    if (handle == NULL || arena_direct_buf == NULL || pass_count <= 0) {
        return -1;
    }
    uint8_t *arena_ptr = (uint8_t *)(*env)->GetDirectBufferAddress(env, arena_direct_buf);
    jlong arena_cap = (*env)->GetDirectBufferCapacity(env, arena_direct_buf);
    if (arena_ptr == NULL || arena_cap <= 0) {
        return -1;
    }

    /* Stack-allocate flags for <= 32 passes (covers 100% of real skins with zero malloc). */
    DotworkPassFrameFlags stack_flags[32];
    DotworkPassFrameFlags *flags_ptr = stack_flags;
    size_t count = (size_t)pass_count;
    bool heap_flags = false;
    if (count > 32) {
        flags_ptr = (DotworkPassFrameFlags *)calloc(count, sizeof(DotworkPassFrameFlags));
        if (flags_ptr == NULL) {
            return -1;
        }
        heap_flags = true;
    } else {
        memset(stack_flags, 0, count * sizeof(DotworkPassFrameFlags));
    }

    uint32_t hz = 0;
    int32_t rc = dotwork_player_eval_frame_into(
        handle,
        arena_ptr,
        (size_t)arena_cap,
        flags_ptr,
        count,
        &hz
    );

    if (rc == 0 && out_flags_ints != NULL && (*env)->GetArrayLength(env, out_flags_ints) >= pass_count * 6) {
        jint stack_packed[32 * 6];
        jint *packed = stack_packed;
        bool heap_packed = false;
        if (count > 32) {
            packed = (jint *)malloc(count * 6 * sizeof(jint));
            heap_packed = packed != NULL;
        }
        if (packed != NULL) {
            for (size_t i = 0; i < count; i++) {
                size_t base = i * 6;
                packed[base + 0] = (jint)flags_ptr[i].params_changed;
                packed[base + 1] = (jint)flags_ptr[i].feedback_clear;
                packed[base + 2] = (jint)flags_ptr[i].feedback_warmup_frames;
                packed[base + 3] = (jint)flags_ptr[i].feedback_resample;
                packed[base + 4] = (jint)flags_ptr[i].width_px;
                packed[base + 5] = (jint)flags_ptr[i].height_px;
            }
            (*env)->SetIntArrayRegion(env, out_flags_ints, 0, (jsize)(count * 6), packed);
            if (heap_packed) {
                free(packed);
            }
        }
    }

    if (heap_flags) {
        free(flags_ptr);
    }
    return rc == 0 ? (jint)hz : (rc < 0 ? (jint)rc : -(jint)rc);
}

/* ============================================================================
 * DotworkNativeBrushwork (`dotwork/brushwork` single-source Rust Engine C ABI)
 * ============================================================================ */

JNIEXPORT jint JNICALL
Java_com_dotwork_player_DotworkNativeBrushwork_nativeInstanceStrideBytes(
    JNIEnv *env,
    jclass clazz
) {
    (void)env;
    (void)clazz;
    return (jint)dotwork_brushwork_instance_stride_bytes();
}

JNIEXPORT jint JNICALL
Java_com_dotwork_player_DotworkNativeBrushwork_nativeParamsFloatCount(
    JNIEnv *env,
    jclass clazz
) {
    (void)env;
    (void)clazz;
    return (jint)dotwork_brushwork_params_f32_count();
}

JNIEXPORT jlong JNICALL
Java_com_dotwork_player_DotworkNativeBrushwork_nativeCreate(
    JNIEnv *env,
    jclass clazz,
    jbyteArray book_json_bytes,
    jint max_instances
) {
    (void)clazz;
    if (book_json_bytes == NULL) {
        return 0;
    }
    jsize len = (*env)->GetArrayLength(env, book_json_bytes);
    if (len <= 0) {
        return 0;
    }
    jbyte *ptr = (*env)->GetByteArrayElements(env, book_json_bytes, NULL);
    if (ptr == NULL) {
        return 0;
    }
    size_t cap = max_instances > 1024 ? (size_t)max_instances : 1024u;
    DotworkBrushworkHandle *handle = dotwork_brushwork_create_from_json(
        (const uint8_t *)ptr,
        (size_t)len,
        cap
    );
    (*env)->ReleaseByteArrayElements(env, book_json_bytes, ptr, JNI_ABORT);
    return (jlong)(uintptr_t)handle;
}

JNIEXPORT jlong JNICALL
Java_com_dotwork_player_DotworkNativeBrushwork_nativeCreateWithAssets(
    JNIEnv *env,
    jclass clazz,
    jbyteArray book_json_bytes,
    jobjectArray asset_keys,
    jobjectArray asset_blobs,
    jint max_instances
) {
    (void)clazz;
    if (book_json_bytes == NULL) {
        return 0;
    }
    jsize book_len = (*env)->GetArrayLength(env, book_json_bytes);
    if (book_len <= 0) {
        return 0;
    }
    jsize key_count = asset_keys != NULL ? (*env)->GetArrayLength(env, asset_keys) : 0;
    jsize blob_count = asset_blobs != NULL ? (*env)->GetArrayLength(env, asset_blobs) : 0;
    if (key_count != blob_count || key_count < 0) {
        return 0;
    }
    jbyte *book_ptr = (*env)->GetByteArrayElements(env, book_json_bytes, NULL);
    if (book_ptr == NULL) {
        return 0;
    }

    size_t cap = max_instances > 1024 ? (size_t)max_instances : 1024u;
    if (key_count == 0) {
        DotworkBrushworkHandle *handle = dotwork_brushwork_create_from_json(
            (const uint8_t *)book_ptr,
            (size_t)book_len,
            cap
        );
        (*env)->ReleaseByteArrayElements(env, book_json_bytes, book_ptr, JNI_ABORT);
        return (jlong)(uintptr_t)handle;
    }

    DotworkAssetEntry *entries = (DotworkAssetEntry *)calloc((size_t)key_count, sizeof(DotworkAssetEntry));
    jstring *jkeys = (jstring *)calloc((size_t)key_count, sizeof(jstring));
    jbyteArray *jblobs = (jbyteArray *)calloc((size_t)key_count, sizeof(jbyteArray));
    const char **ckeys = (const char **)calloc((size_t)key_count, sizeof(const char *));
    jbyte **cblobs = (jbyte **)calloc((size_t)key_count, sizeof(jbyte *));
    if (entries == NULL || jkeys == NULL || jblobs == NULL || ckeys == NULL || cblobs == NULL) {
        free(entries);
        free(jkeys);
        free(jblobs);
        free(ckeys);
        free(cblobs);
        (*env)->ReleaseByteArrayElements(env, book_json_bytes, book_ptr, JNI_ABORT);
        return 0;
    }

    size_t valid = 0;
    for (jsize i = 0; i < key_count; i++) {
        jstring jk = (jstring)(*env)->GetObjectArrayElement(env, asset_keys, i);
        jbyteArray jb = (jbyteArray)(*env)->GetObjectArrayElement(env, asset_blobs, i);
        if (jk == NULL || jb == NULL) {
            if (jk != NULL) (*env)->DeleteLocalRef(env, jk);
            if (jb != NULL) (*env)->DeleteLocalRef(env, jb);
            continue;
        }
        jsize blen = (*env)->GetArrayLength(env, jb);
        const char *ck = (*env)->GetStringUTFChars(env, jk, NULL);
        jbyte *cb = (*env)->GetByteArrayElements(env, jb, NULL);
        if (ck == NULL || cb == NULL || blen < 0) {
            if (ck != NULL) (*env)->ReleaseStringUTFChars(env, jk, ck);
            if (cb != NULL) (*env)->ReleaseByteArrayElements(env, jb, cb, JNI_ABORT);
            (*env)->DeleteLocalRef(env, jk);
            (*env)->DeleteLocalRef(env, jb);
            continue;
        }
        jkeys[valid] = jk;
        jblobs[valid] = jb;
        ckeys[valid] = ck;
        cblobs[valid] = cb;
        entries[valid].key = ck;
        entries[valid].bytes = (const uint8_t *)cb;
        entries[valid].len = (size_t)blen;
        valid++;
    }

    DotworkBrushworkHandle *handle = dotwork_brushwork_create_with_assets(
        (const uint8_t *)book_ptr,
        (size_t)book_len,
        entries,
        valid,
        cap
    );

    for (size_t i = 0; i < valid; i++) {
        (*env)->ReleaseStringUTFChars(env, jkeys[i], ckeys[i]);
        (*env)->ReleaseByteArrayElements(env, jblobs[i], cblobs[i], JNI_ABORT);
        (*env)->DeleteLocalRef(env, jkeys[i]);
        (*env)->DeleteLocalRef(env, jblobs[i]);
    }
    free(entries);
    free(jkeys);
    free(jblobs);
    free(ckeys);
    free(cblobs);
    (*env)->ReleaseByteArrayElements(env, book_json_bytes, book_ptr, JNI_ABORT);
    return (jlong)(uintptr_t)handle;
}

JNIEXPORT void JNICALL
Java_com_dotwork_player_DotworkNativeBrushwork_nativeDestroy(
    JNIEnv *env,
    jclass clazz,
    jlong handle_raw
) {
    (void)env;
    (void)clazz;
    DotworkBrushworkHandle *handle = brushwork_from_jlong(handle_raw);
    if (handle != NULL) {
        dotwork_brushwork_destroy(handle);
    }
}

JNIEXPORT jstring JNICALL
Java_com_dotwork_player_DotworkNativeBrushwork_nativeScenesJson(
    JNIEnv *env,
    jclass clazz,
    jlong handle_raw
) {
    (void)clazz;
    DotworkBrushworkHandle *handle = brushwork_from_jlong(handle_raw);
    if (handle == NULL) {
        return (*env)->NewStringUTF(env, "[]");
    }
    return take_rust_string(env, dotwork_brushwork_scenes_json(handle), "[]");
}

JNIEXPORT jint JNICALL
Java_com_dotwork_player_DotworkNativeBrushwork_nativeTotalDots(
    JNIEnv *env,
    jclass clazz,
    jlong handle_raw
) {
    (void)env;
    (void)clazz;
    DotworkBrushworkHandle *handle = brushwork_from_jlong(handle_raw);
    if (handle == NULL) {
        return 0;
    }
    return (jint)dotwork_brushwork_total_dots(handle);
}

JNIEXPORT void JNICALL
Java_com_dotwork_player_DotworkNativeBrushwork_nativeSetPointer(
    JNIEnv *env,
    jclass clazz,
    jlong handle_raw,
    jdouble x_norm,
    jdouble y_norm,
    jboolean active,
    jboolean down
) {
    (void)env;
    (void)clazz;
    DotworkBrushworkHandle *handle = brushwork_from_jlong(handle_raw);
    if (handle != NULL) {
        dotwork_brushwork_set_pointer(
            handle,
            (double)x_norm,
            (double)y_norm,
            active == JNI_TRUE,
            down == JNI_TRUE
        );
    }
}

JNIEXPORT jint JNICALL
Java_com_dotwork_player_DotworkNativeBrushwork_nativeStep(
    JNIEnv *env,
    jclass clazz,
    jlong handle_raw,
    jdouble time_secs,
    jdouble dt_secs,
    jdouble width_px,
    jdouble height_px,
    jstring scene_id_or_null,
    jboolean has_storyboard,
    jdouble storyboard,
    jboolean calm,
    jintArray out_stats
) {
    (void)clazz;
    DotworkBrushworkHandle *handle = brushwork_from_jlong(handle_raw);
    if (handle == NULL) {
        return -1;
    }

    const char *scene_c = NULL;
    if (scene_id_or_null != NULL) {
        scene_c = (*env)->GetStringUTFChars(env, scene_id_or_null, NULL);
    }

    size_t instance_count = 0;
    size_t scene_index = 0;
    int32_t rc = dotwork_brushwork_step(
        handle,
        (double)time_secs,
        (double)dt_secs,
        (double)width_px,
        (double)height_px,
        scene_c,
        has_storyboard == JNI_TRUE,
        (double)storyboard,
        calm == JNI_TRUE,
        &instance_count,
        &scene_index
    );

    if (scene_c != NULL) {
        (*env)->ReleaseStringUTFChars(env, scene_id_or_null, scene_c);
    }

    if (rc == 0 && out_stats != NULL && (*env)->GetArrayLength(env, out_stats) >= 2) {
        jint stats[2];
        stats[0] = (jint)instance_count;
        stats[1] = (jint)scene_index;
        (*env)->SetIntArrayRegion(env, out_stats, 0, 2, stats);
    }
    return (jint)rc;
}

JNIEXPORT jint JNICALL
Java_com_dotwork_player_DotworkNativeBrushwork_nativeCopyInstances(
    JNIEnv *env,
    jclass clazz,
    jlong handle_raw,
    jobject direct_byte_buffer
) {
    (void)clazz;
    DotworkBrushworkHandle *handle = brushwork_from_jlong(handle_raw);
    if (handle == NULL || direct_byte_buffer == NULL) {
        return 0;
    }
    void *dst = (*env)->GetDirectBufferAddress(env, direct_byte_buffer);
    jlong cap = (*env)->GetDirectBufferCapacity(env, direct_byte_buffer);
    if (dst == NULL || cap <= 0) {
        return 0;
    }
    size_t byte_len = 0;
    const uint8_t *src = dotwork_brushwork_instances_ptr(handle, &byte_len);
    if (src == NULL || byte_len == 0) {
        return 0;
    }
    if (byte_len > (size_t)cap) {
        return -1;
    }
    memcpy(dst, src, byte_len);
    return (jint)byte_len;
}

JNIEXPORT jint JNICALL
Java_com_dotwork_player_DotworkNativeBrushwork_nativeCopyParams(
    JNIEnv *env,
    jclass clazz,
    jlong handle_raw,
    jfloatArray out_params
) {
    (void)clazz;
    DotworkBrushworkHandle *handle = brushwork_from_jlong(handle_raw);
    if (handle == NULL || out_params == NULL) {
        return 0;
    }
    jsize dst_len = (*env)->GetArrayLength(env, out_params);
    if (dst_len <= 0) {
        return 0;
    }
    size_t float_count = 0;
    const float *src = dotwork_brushwork_params_ptr(handle, &float_count);
    if (src == NULL || float_count == 0) {
        return 0;
    }
    if ((jsize)float_count > dst_len) {
        return -1;
    }
    (*env)->SetFloatArrayRegion(env, out_params, 0, (jsize)float_count, src);
    return (jint)float_count;
}

JNIEXPORT jboolean JNICALL
Java_com_dotwork_player_DotworkNativeBrushwork_nativeSetRoleOverride(
    JNIEnv *env,
    jclass clazz,
    jlong handle_raw,
    jstring role_j,
    jstring hex_or_null
) {
    (void)clazz;
    DotworkBrushworkHandle *handle = brushwork_from_jlong(handle_raw);
    if (handle == NULL || role_j == NULL) {
        return JNI_FALSE;
    }
    const char *role_c = (*env)->GetStringUTFChars(env, role_j, NULL);
    if (role_c == NULL) {
        return JNI_FALSE;
    }
    const char *hex_c = NULL;
    if (hex_or_null != NULL) {
        hex_c = (*env)->GetStringUTFChars(env, hex_or_null, NULL);
    }
    bool ok = dotwork_brushwork_set_role_override(handle, role_c, hex_c);
    if (hex_c != NULL) {
        (*env)->ReleaseStringUTFChars(env, hex_or_null, hex_c);
    }
    (*env)->ReleaseStringUTFChars(env, role_j, role_c);
    return ok ? JNI_TRUE : JNI_FALSE;
}

JNIEXPORT void JNICALL
Java_com_dotwork_player_DotworkNativeBrushwork_nativeClearRoleOverrides(
    JNIEnv *env,
    jclass clazz,
    jlong handle_raw
) {
    (void)env;
    (void)clazz;
    DotworkBrushworkHandle *handle = brushwork_from_jlong(handle_raw);
    if (handle != NULL) {
        dotwork_brushwork_clear_role_overrides(handle);
    }
}

JNIEXPORT jboolean JNICALL
Java_com_dotwork_player_DotworkNativeBrushwork_nativeApplyPreviewPatchJson(
    JNIEnv *env,
    jclass clazz,
    jlong handle_raw,
    jbyteArray json_bytes
) {
    (void)clazz;
    DotworkBrushworkHandle *handle = brushwork_from_jlong(handle_raw);
    if (handle == NULL || json_bytes == NULL) {
        return JNI_FALSE;
    }
    jsize len = (*env)->GetArrayLength(env, json_bytes);
    if (len <= 0) {
        return JNI_FALSE;
    }
    jbyte *buf = (*env)->GetByteArrayElements(env, json_bytes, NULL);
    if (buf == NULL) {
        return JNI_FALSE;
    }
    bool ok = dotwork_brushwork_apply_preview_patch_json(handle, (const uint8_t *)buf, (size_t)len);
    (*env)->ReleaseByteArrayElements(env, json_bytes, buf, JNI_ABORT);
    return ok ? JNI_TRUE : JNI_FALSE;
}

JNIEXPORT void JNICALL
Java_com_dotwork_player_DotworkNativeBrushwork_nativeClearPreviewPatch(
    JNIEnv *env,
    jclass clazz,
    jlong handle_raw
) {
    (void)env;
    (void)clazz;
    DotworkBrushworkHandle *handle = brushwork_from_jlong(handle_raw);
    if (handle != NULL) {
        dotwork_brushwork_clear_preview_patch(handle);
    }
}
