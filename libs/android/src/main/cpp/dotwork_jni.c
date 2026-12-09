/*
 * Thin JNI bridge for Dotwork's single-source Rust Brushwork engine (`dotwork-player-ffi`).
 *
 * Zero simulation logic lives in C or Kotlin: every brushstroke coordinate, articulated swing,
 * parallax wave, sky swirl, and storyboard morph executes in Rust (`dotwork-runtime`) via the
 * exact same C ABI header (`dotwork_player_ffi.h`) used by Apple Metal (`DotworkPlayer`).
 */

#include <jni.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <string.h>

#include "dotwork_player_ffi.h"

static DotworkBrushworkHandle *handle_from_jlong(jlong raw) {
    return (DotworkBrushworkHandle *)(uintptr_t)raw;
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

JNIEXPORT void JNICALL
Java_com_dotwork_player_DotworkNativeBrushwork_nativeDestroy(
    JNIEnv *env,
    jclass clazz,
    jlong handle_raw
) {
    (void)env;
    (void)clazz;
    DotworkBrushworkHandle *handle = handle_from_jlong(handle_raw);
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
    DotworkBrushworkHandle *handle = handle_from_jlong(handle_raw);
    if (handle == NULL) {
        return (*env)->NewStringUTF(env, "[]");
    }
    char *json_str = dotwork_brushwork_scenes_json(handle);
    if (json_str == NULL) {
        return (*env)->NewStringUTF(env, "[]");
    }
    jstring result = (*env)->NewStringUTF(env, json_str);
    dotwork_player_string_free(json_str);
    return result;
}

JNIEXPORT jint JNICALL
Java_com_dotwork_player_DotworkNativeBrushwork_nativeTotalDots(
    JNIEnv *env,
    jclass clazz,
    jlong handle_raw
) {
    (void)env;
    (void)clazz;
    DotworkBrushworkHandle *handle = handle_from_jlong(handle_raw);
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
    DotworkBrushworkHandle *handle = handle_from_jlong(handle_raw);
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
    DotworkBrushworkHandle *handle = handle_from_jlong(handle_raw);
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
    DotworkBrushworkHandle *handle = handle_from_jlong(handle_raw);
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
    size_t to_copy = byte_len < (size_t)cap ? byte_len : (size_t)cap;
    memcpy(dst, src, to_copy);
    return (jint)to_copy;
}

JNIEXPORT jint JNICALL
Java_com_dotwork_player_DotworkNativeBrushwork_nativeCopyParams(
    JNIEnv *env,
    jclass clazz,
    jlong handle_raw,
    jfloatArray out_params
) {
    (void)clazz;
    DotworkBrushworkHandle *handle = handle_from_jlong(handle_raw);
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
    jsize to_copy = (jsize)float_count < dst_len ? (jsize)float_count : dst_len;
    (*env)->SetFloatArrayRegion(env, out_params, 0, to_copy, src);
    return to_copy;
}
