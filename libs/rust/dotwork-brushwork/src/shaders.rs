//! Canonical single-source WGSL shaders for Brushwork's 4-pass `portable-gpu/v1` pipeline:
//! `brushwork-strokes` -> `brushwork-bloom-h` -> `brushwork-bloom-v` -> `brushwork-present`.
//!
//! Owned directly by `dotwork-brushwork` alongside the 48-byte instance packer and 24-float
//! `BrushworkParams` uniform block so simulation layout and WGSL shader layout share one crate.

pub const BRUSHWORK_STROKES_WGSL: &str = include_str!("shaders/brushwork_strokes.wgsl");
pub const BRUSHWORK_BLOOM_H_WGSL: &str = include_str!("shaders/brushwork_bloom_h.wgsl");
pub const BRUSHWORK_BLOOM_V_WGSL: &str = include_str!("shaders/brushwork_bloom_v.wgsl");
pub const BRUSHWORK_PRESENT_WGSL: &str = include_str!("shaders/brushwork_present.wgsl");
pub const BRUSHWORK_MAX_INSTANCES: usize = 65_536;
