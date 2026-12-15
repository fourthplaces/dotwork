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
    native_gaps, uncovered_image_backplates, BrushworkEngine, BrushworkEntityBounds,
    BrushworkEntityRange, GapSeverity, NativeGap, TransitionMode, TransitionSettings, WindField,
    BRUSHWORK_INSTANCE_STRIDE_BYTES, BRUSHWORK_PARAMS_F32_COUNT,
};
