//! `dotwork-brushwork`: pure, zero-I/O, zero-GPU Brushwork particle engine and `.dwpt` v1
//! binary painting codec.
//!
//! Extracted as a clean peer engine crate over `dotwork-runtime`'s shared motion/transition
//! primitives so `dotwork-runtime` and shader-only builds (`pkg-player`, `--no-default-features`
//! FFI) carry zero Brushwork particle code.

#![cfg_attr(not(test), forbid(unsafe_code))]

pub mod book;
pub mod brushwork;
pub mod dwpt;
pub mod shaders;

pub use book::{
    book_to_skin, BookBackplate, BookDocument, BookEntity, BookHold, BookScene, ChangeTransition,
    NodeTransitionConfig, PhaseTransitionKind, PhaseTransitionOverride, WindMode,
};
pub use brushwork::{
    canonical_procedural_shape, is_native_book_style_key, native_gaps, uncovered_image_backplates,
    validate_native_book_style_entry, BrushworkEngine, BrushworkEntityBounds,
    BrushworkEntityRange, NativeGap, TransitionMode, TransitionSettings, WindField,
    ALL_PROCEDURAL_PARAM_KEYS, BRUSHWORK_INSTANCE_STRIDE_BYTES, BRUSHWORK_PARAMS_F32_COUNT,
    NATIVE_BOOK_STYLE_KEYS,
};
