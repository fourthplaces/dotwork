//! Target schemas for `target swiftui` and `target compose`, declaring native element vocabularies
//! and reserved target prop identifiers (so `pc.reserved_target_prop` catches collisions cleanly).

use paperclip::schema::{
    ElementRole, ElementSchema, EmbedMode, MotionSchema, TargetRuntimeKind, TargetSchema,
    TriggerSchema,
};

/// Canonical Paperclip `TargetSchema` for `target swiftui`.
pub fn swiftui_schema() -> TargetSchema {
    TargetSchema {
        id: "swiftui".to_string(),
        label: "SwiftUI".to_string(),
        description: "Apple SwiftUI native view target (supports portable-gpu Metal mounts and platform-adapters).".to_string(),
        runtime: TargetRuntimeKind::NativeUi,
        mountable: true,
        embed_modes: vec![EmbedMode::Layer, EmbedMode::Overlay],
        allow_unknown_elements: false,
        allow_pascal_case_elements: true,
        supports_child_mounts: true,
        elements: [
            "VStack",
            "HStack",
            "ZStack",
            "LazyVStack",
            "LazyHStack",
            "LazyVGrid",
            "LazyHGrid",
            "ScrollView",
            "NavigationStack",
            "NavigationSplitView",
            "NavigationLink",
            "TabView",
            "List",
            "Section",
            "Form",
            "Group",
            "Grid",
            "GridRow",
            "DisclosureGroup",
            "ViewThatFits",
            "Button",
            "Picker",
            "DatePicker",
            "ColorPicker",
            "Menu",
            "Image",
            "AsyncImage",
            "Label",
            "TextField",
            "SecureField",
            "TextEditor",
            "Toggle",
            "Slider",
            "Stepper",
            "ProgressView",
            "Gauge",
            "ShareLink",
            "ContentUnavailableView",
            "Rectangle",
            "RoundedRectangle",
            "Circle",
            "Capsule",
            "Spacer",
            "Divider",
            "Text",
            "DotworkView",
            "sheet",
            "popover",
            "toolbar",
            "contextMenu",
        ]
        .into_iter()
        .map(|tag| ElementSchema {
            tag: tag.to_string(),
            description: format!("SwiftUI `{tag}` view"),
            role: ElementRole::Element,
            ..Default::default()
        })
        .collect(),
        triggers: vec![
            TriggerSchema::new("color-scheme", "\"colorScheme == .dark\"", "SwiftUI dark/light environment colorScheme"),
            TriggerSchema::new("color-scheme-contrast", "\"colorSchemeContrast == .increased\"", "SwiftUI Increased Contrast accessibility trigger"),
            TriggerSchema::new("reduce-motion", "\"accessibilityReduceMotion\"", "SwiftUI Reduce Motion accessibility trigger"),
            TriggerSchema::new("reduce-transparency", "\"accessibilityReduceTransparency\"", "SwiftUI Reduce Transparency accessibility trigger"),
            TriggerSchema::new("pressed", "\"isPressed\"", "SwiftUI button/gesture press state"),
            TriggerSchema::new("focused", "\"isFocused\"", "SwiftUI @FocusState trigger"),
            TriggerSchema::new("default-on", "true", "Variant active by default"),
        ],
        reserved_props: ["body", "id", "self", "Self", "Type", "Protocol"]
            .into_iter()
            .map(str::to_string)
            .collect(),
        global_style_targets: [
            "Button",
            "TextField",
            "Toggle",
            "Label",
            "Picker",
            "List",
            "ProgressView",
        ]
        .into_iter()
        .map(str::to_string)
        .collect(),
        motion: Some(MotionSchema {
            drivers: vec!["time".to_string(), "scroll".to_string()],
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

/// Canonical Paperclip `TargetSchema` for `target compose` (Jetpack Compose / Kotlin).
pub fn compose_schema() -> TargetSchema {
    TargetSchema {
        id: "compose".to_string(),
        label: "Jetpack Compose".to_string(),
        description: "Android Jetpack Compose Kotlin target (supports portable-gpu mounts and platform-adapters).".to_string(),
        runtime: TargetRuntimeKind::NativeUi,
        mountable: true,
        embed_modes: vec![EmbedMode::Layer, EmbedMode::Overlay],
        allow_unknown_elements: false,
        supports_child_mounts: true,
        elements: [
            "Column",
            "Row",
            "Box",
            "Surface",
            "Card",
            "Scaffold",
            "TopAppBar",
            "NavigationBar",
            "LazyColumn",
            "LazyRow",
            "LazyVerticalGrid",
            "Button",
            "Icon",
            "Image",
            "TextField",
            "Switch",
            "Slider",
            "CircularProgressIndicator",
            "Spacer",
            "HorizontalDivider",
            "Text",
            "DotworkView",
        ]
        .into_iter()
        .map(|tag| ElementSchema {
            tag: tag.to_string(),
            description: format!("Jetpack Compose `{tag}` composable"),
            role: ElementRole::Element,
            ..Default::default()
        })
        .collect(),
        triggers: vec![
            TriggerSchema::new("dark-theme", "\"isSystemInDarkTheme()\"", "Compose system dark theme trigger"),
            TriggerSchema::new("pressed", "\"isPressed\"", "Compose InteractionSource press trigger"),
            TriggerSchema::new("focused", "\"isFocused\"", "Compose focus trigger"),
            TriggerSchema::new("default-on", "true", "Variant active by default"),
        ],
        reserved_props: ["modifier", "content", "key", "fun", "val", "var", "object", "class"]
            .into_iter()
            .map(str::to_string)
            .collect(),
        global_style_targets: ["Text", "Link"]
            .into_iter()
            .map(str::to_string)
            .collect(),
        motion: Some(MotionSchema {
            drivers: vec!["time".to_string(), "scroll".to_string()],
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
