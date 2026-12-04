//! Turning dial and param ids into shader identifiers.

/// `MetalSource.identifier` in Swift: every character that isn't a letter, a digit or `_` becomes
/// `_`, and a leading digit gets a `_` in front. `"my-dial"` is `my_dial`, `"2x"` is `_2x`.
pub fn metal_identifier(id: &str) -> String {
    let cleaned: String =
        id.chars().map(|c| if c.is_alphabetic() || c.is_numeric() || c == '_' { c } else { '_' }).collect();
    if cleaned.chars().next().is_some_and(|c| c.is_numeric()) {
        format!("_{cleaned}")
    } else {
        cleaned
    }
}

/// A param id as a WGSL struct member. It is cleaned the way [`metal_identifier`] cleans a dial id,
/// but kept to ASCII. Names WGSL refuses are an error, never quietly renamed: a kernel reads
/// `params.<id>`, so its author has to know the name. The error says why, to follow `"<name>" `.
pub fn wgsl_member_name(id: &str) -> Result<String, String> {
    let cleaned: String = id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' }).collect();
    let name = if cleaned.starts_with(|c: char| c.is_ascii_digit()) { format!("_{cleaned}") } else { cleaned };
    if name.is_empty() {
        return Err("is empty".to_string());
    }
    if name == "_" {
        return Err(format!("\"{name}\" is the placeholder WGSL keeps for itself"));
    }
    if name.starts_with("__") {
        return Err(format!("\"{name}\" starts with two underscores, which WGSL keeps for itself"));
    }
    if WGSL_KEYWORDS.contains(&name.as_str()) {
        return Err(format!("\"{name}\" is a WGSL keyword"));
    }
    if WGSL_RESERVED.contains(&name.as_str()) {
        return Err(format!("\"{name}\" is a word WGSL reserves"));
    }
    Ok(name)
}

/// A struct member name as naga writes it back, for comparing a naga-written module with a layout.
/// When naga writes WGSL it trims trailing underscores, then adds one `_` after a name ending in a
/// digit or naming a keyword (`hot1` becomes `hot1_`, `_pad0` becomes `_pad0_`). Comparing both
/// sides with trailing underscores trimmed treats those as the same name.
pub(crate) fn normalized_member(name: &str) -> &str {
    let trimmed = name.trim_end_matches('_');
    if trimmed.is_empty() {
        name
    } else {
        trimmed
    }
}

/// WGSL keywords (WGSL §15.2, "Keyword Summary").
pub(crate) const WGSL_KEYWORDS: &[&str] = &[
    "alias", "break", "case", "const", "const_assert", "continue", "continuing", "default", "diagnostic", "discard",
    "else", "enable", "false", "fn", "for", "if", "let", "loop", "override", "requires", "return", "struct", "switch",
    "true", "var", "while",
];

/// WGSL reserved words (WGSL §15.3, "Reserved Words"). A browser's WebGPU refuses them as names.
pub(crate) const WGSL_RESERVED: &[&str] = &[
    "NULL", "Self", "abstract", "active", "alignas", "alignof", "as", "asm", "asm_fragment", "async", "attribute",
    "auto", "await", "become", "cast", "catch", "class", "co_await", "co_return", "co_yield", "coherent",
    "column_major", "common", "compile", "compile_fragment", "concept", "const_cast", "consteval", "constexpr",
    "constinit", "crate", "debugger", "decltype", "delete", "demote", "demote_to_helper", "do", "dynamic_cast", "enum",
    "explicit", "export", "extends", "extern", "external", "fallthrough", "filter", "final", "finally", "friend",
    "from", "fxgroup", "get", "goto", "groupshared", "highp", "impl", "implements", "import", "inline", "instanceof",
    "interface", "layout", "lowp", "macro", "macro_rules", "match", "mediump", "meta", "mod", "module", "move", "mut",
    "mutable", "namespace", "new", "nil", "noexcept", "noinline", "nointerpolation", "non_coherent", "noncoherent",
    "noperspective", "null", "nullptr", "of", "operator", "package", "packoffset", "partition", "pass", "patch",
    "pixelfragment", "precise", "precision", "premerge", "priv", "protected", "pub", "public", "readonly", "ref",
    "regardless", "register", "reinterpret_cast", "require", "resource", "restrict", "self", "set", "shared", "sizeof",
    "smooth", "snorm", "static", "static_assert", "static_cast", "std", "subroutine", "super", "target", "template",
    "this", "thread_local", "throw", "trait", "try", "type", "typedef", "typeid", "typename", "typeof", "union",
    "unless", "unorm", "unsafe", "unsized", "use", "using", "varying", "virtual", "volatile", "wgsl", "where", "with",
    "writeonly", "yield",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metal_identifiers_match_swift() {
        assert_eq!(metal_identifier("my-dial"), "my_dial");
        assert_eq!(metal_identifier("2x"), "_2x");
        assert_eq!(metal_identifier("ink1"), "ink1");
        assert_eq!(metal_identifier("a b.c"), "a_b_c");
    }

    #[test]
    fn wgsl_member_names_refuse_what_wgsl_refuses() {
        assert_eq!(wgsl_member_name("ballX").unwrap(), "ballX");
        assert_eq!(wgsl_member_name("my-dial").unwrap(), "my_dial");
        assert_eq!(wgsl_member_name("2x").unwrap(), "_2x");
        assert!(wgsl_member_name("").is_err());
        assert!(wgsl_member_name("_").is_err());
        assert!(wgsl_member_name("__x").is_err());
        assert!(wgsl_member_name("loop").is_err());
        assert!(wgsl_member_name("target").is_err());
        assert!(wgsl_member_name("seed").is_ok());
    }

    #[test]
    fn naga_written_names_compare_equal() {
        assert_eq!(normalized_member("hot1_"), "hot1");
        assert_eq!(normalized_member("_pad0_"), "_pad0");
        assert_eq!(normalized_member("tilt"), "tilt");
        assert_eq!(normalized_member("_"), "_");
    }
}
