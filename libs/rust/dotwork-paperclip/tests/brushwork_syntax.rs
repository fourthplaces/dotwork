//! Guards `docs/brushwork-syntax-reference.md` against drift from `brushwork_target_schema()`.

#[allow(dead_code)]
#[path = "../examples/brushwork_syntax.rs"]
mod generator;

#[test]
fn brushwork_syntax_reference_is_current() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../docs/brushwork-syntax-reference.md");
    let committed = std::fs::read_to_string(path).expect("read docs/brushwork-syntax-reference.md");
    assert!(
        committed == generator::render(),
        "docs/brushwork-syntax-reference.md is stale. Regenerate with:\n\
         RUSTC_WRAPPER='' cargo run --manifest-path libs/rust/Cargo.toml -p dotwork-paperclip --example brushwork_syntax > docs/brushwork-syntax-reference.md"
    );
}

fn read_catalog() -> String {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../docs/brushwork-paperclip-catalog.md");
    std::fs::read_to_string(path).expect("read docs/brushwork-paperclip-catalog.md")
}

#[test]
fn brushwork_catalog_instance_args_section_lists_every_arg() {
    let catalog = read_catalog();
    let start = catalog
        .find("\n## Instance arguments\n")
        .expect("catalog has a `## Instance arguments` section");
    let end = catalog
        .find("\n## Brushwork elements\n")
        .expect("catalog has a `## Brushwork elements` section");
    assert!(start < end, "`## Instance arguments` must precede `## Brushwork elements`");
    let section = &catalog[start..end];
    let schema = dotwork_paperclip::brushwork_target_schema();
    let missing: Vec<String> = dotwork_paperclip::paperclip::schema::COMMON_INSTANCE_ARGS
        .iter()
        .map(|a| a.to_string())
        .chain(schema.instance_args.iter().map(|a| a.to_string()))
        .filter(|a| !section.contains(&format!("`{a}`")))
        .collect();
    assert!(
        missing.is_empty(),
        "docs/brushwork-paperclip-catalog.md `## Instance arguments` lacks backticked args {missing:?}"
    );
}

#[test]
fn brushwork_catalog_has_status_row_for_every_registered_tag() {
    let catalog = read_catalog();
    let start = catalog
        .find("\n## Brushwork elements\n")
        .expect("catalog has a `## Brushwork elements` section");
    let section = &catalog[start + 1..];
    let section = match section[1..].find("\n## ") {
        Some(end) => &section[..end + 1],
        None => section,
    };
    let missing: Vec<String> = dotwork_paperclip::brushwork_target_schema()
        .elements
        .iter()
        .map(|e| e.tag.clone())
        .filter(|tag| {
            let row = format!("| `{tag}` |");
            !section.lines().any(|l| l.starts_with(&row))
        })
        .collect();
    assert!(
        missing.is_empty(),
        "docs/brushwork-paperclip-catalog.md `## Brushwork elements` lacks a status row starting `| `Tag` |` for {missing:?}"
    );
}
