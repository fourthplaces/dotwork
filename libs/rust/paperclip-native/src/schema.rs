//! Target schemas for `target swiftui` and `target compose`, declaring native element vocabularies
//! and reserved target prop identifiers (so `pc.reserved_target_prop` catches collisions cleanly).

use paperclip::schema::{ElementRole, ElementSchema, TargetSchema};

/// Canonical Paperclip `TargetSchema` for `target swiftui`.
pub fn swiftui_schema() -> TargetSchema {
    TargetSchema {
        id: "swiftui".to_string(),
        label: "SwiftUI".to_string(),
        description: "Apple SwiftUI native view target".to_string(),
        allow_unknown_elements: false,
        supports_child_mounts: true,
        elements: [
            "VStack",
            "HStack",
            "ZStack",
            "LazyVGrid",
            "LazyHGrid",
            "ScrollView",
            "Group",
            "Button",
            "Image",
            "Spacer",
            "Divider",
            "Text",
        ]
        .into_iter()
        .map(|tag| ElementSchema {
            tag: tag.to_string(),
            description: format!("SwiftUI `{tag}` view"),
            role: ElementRole::Element,
            allowed_args: Vec::new(),
            strict_args: false,
            allowed_styles: Vec::new(),
        })
        .collect(),
        triggers: Vec::new(),
        reserved_props: ["body", "id", "self", "Self", "Type", "Protocol"]
            .into_iter()
            .map(str::to_string)
            .collect(),
    }
}

/// Canonical Paperclip `TargetSchema` for `target compose` (Jetpack Compose / Kotlin).
pub fn compose_schema() -> TargetSchema {
    TargetSchema {
        id: "compose".to_string(),
        label: "Jetpack Compose".to_string(),
        description: "Android Jetpack Compose Kotlin target".to_string(),
        allow_unknown_elements: false,
        supports_child_mounts: true,
        elements: [
            "Column",
            "Row",
            "Box",
            "Surface",
            "LazyColumn",
            "LazyRow",
            "LazyVerticalGrid",
            "Button",
            "Image",
            "Spacer",
            "HorizontalDivider",
            "Text",
        ]
        .into_iter()
        .map(|tag| ElementSchema {
            tag: tag.to_string(),
            description: format!("Jetpack Compose `{tag}` composable"),
            role: ElementRole::Element,
            allowed_args: Vec::new(),
            strict_args: false,
            allowed_styles: Vec::new(),
        })
        .collect(),
        triggers: Vec::new(),
        reserved_props: ["modifier", "content", "key", "fun", "val", "var", "object", "class"]
            .into_iter()
            .map(str::to_string)
            .collect(),
    }
}
