//! [`TargetSchema`] definition for `target html`.

use paperclip::{
    ElementSchema, EmbedMode, MotionSchema, TargetRuntimeKind, TargetSchema, TriggerSchema,
};

pub fn html_target_schema() -> TargetSchema {
    TargetSchema {
        id: "html".to_string(),
        label: "HTML / CSS / React".to_string(),
        description: "Explicit zero-cascade DOM + CSS with DNF variant triggers, physical spring linear() easings, scroll blends, and cross-target component mounts.".to_string(),
        runtime: TargetRuntimeKind::NativeUi,
        mountable: true,
        embed_modes: vec![EmbedMode::Layer, EmbedMode::Overlay],
        allow_unknown_elements: true,
        supports_child_mounts: true,
        elements: vec![
            ElementSchema::new("div", "Generic layout container", &[], false),
            ElementSchema::new("article", "Card / self-contained composition", &[], false),
            ElementSchema::new("section", "Document section", &[], false),
            ElementSchema::new("header", "Header block", &[], false),
            ElementSchema::new("footer", "Footer block", &[], false),
            ElementSchema::new("button", "Interactive button", &["type", "disabled", "aria-label"], false),
            ElementSchema::new("a", "Hyperlink", &["href", "target", "rel"], false),
            ElementSchema::new("img", "Image element", &["src", "alt", "width", "height"], false),
            ElementSchema::new("span", "Inline text wrapper", &[], false),
            ElementSchema::new("h1", "Heading 1", &[], false),
            ElementSchema::new("h2", "Heading 2", &[], false),
            ElementSchema::new("h3", "Heading 3", &[], false),
            ElementSchema::new("p", "Paragraph", &[], false),
        ],
        triggers: vec![
            TriggerSchema::new("css-pseudo", "\":hover\"", "Pseudo-class or attribute selector on component root"),
            TriggerSchema::new("css-media", "\"@media (max-width: 640px)\"", "Responsive CSS media query"),
            TriggerSchema::new("css-container", "\"@container (min-width: 400px)\"", "CSS container query"),
            TriggerSchema::new("css-starting-style", "\"@starting-style\"", "CSS @starting-style entry animation state"),
            TriggerSchema::new("css-position-try", "\"@position-try --flip\"", "CSS anchor positioning fallback"),
            TriggerSchema::new("css-ancestor", "\".dark &\"", "Ancestor context selector"),
            TriggerSchema::new("default-on", "true", "Variant active by default"),
        ],
        reserved_props: vec![
            "className".to_string(),
            "style".to_string(),
            "pcStyle".to_string(),
            "children".to_string(),
            "ref".to_string(),
            "key".to_string(),
            "$$scopeClassName".to_string(),
        ],
        instance_args: vec![
            "className".to_string(),
            "style".to_string(),
            "as".to_string(),
        ],
        allow_arbitrary_global_style_targets: true,
        motion: Some(MotionSchema {
            drivers: vec!["time".to_string(), "scroll".to_string(), "view".to_string()],
            supports_prop_drivers: true,
            motion_functions: vec![
                "spring".to_string(),
                "curve".to_string(),
                "ease".to_string(),
                "easeIn".to_string(),
                "easeOut".to_string(),
                "easeInOut".to_string(),
                "linear".to_string(),
            ],
        }),
        ..Default::default()
    }
}
