cmake_minimum_required(VERSION 3.22.1)
project(dotwork_android_jni C)

set(DOTWORK_RUST_FFI_INCLUDE "${CMAKE_CURRENT_LIST_DIR}/../../../../rust/dotwork-player-ffi/include"
    CACHE PATH "Path to dotwork-player-ffi C header")
set(DOTWORK_ANDROID_JNI_LIBS "${CMAKE_CURRENT_LIST_DIR}/../jniLibs"
    CACHE PATH "Path to prebuilt libdotwork_player_ffi.a per Android ABI")

add_library(dotwork_player_ffi STATIC IMPORTED)
set_target_properties(dotwork_player_ffi PROPERTIES
    IMPORTED_LOCATION "${DOTWORK_ANDROID_JNI_LIBS}/${ANDROID_ABI}/libdotwork_player_ffi.a"
)

add_library(dotwork_android_jni SHARED
    dotwork_jni.c
)

target_include_directories(dotwork_android_jni PRIVATE
    "${DOTWORK_RUST_FFI_INCLUDE}"
)

target_link_libraries(dotwork_android_jni
    dotwork_player_ffi
    log
    m
    dl
)
