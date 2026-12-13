//! Prints `docs/brushwork-syntax-reference.md` from the registered `dotwork/brushwork` schema.
//!
//! Regenerate:
//! RUSTC_WRAPPER='' cargo run --manifest-path libs/rust/Cargo.toml -p dotwork-paperclip --example brushwork_syntax > docs/brushwork-syntax-reference.md

use dotwork_paperclip::brushwork_target_schema;
use dotwork_paperclip::paperclip::eval::BUILTIN_EVAL_FUNCTIONS;
use dotwork_paperclip::paperclip::schema::COMMON_INSTANCE_ARGS;
use std::fmt::Write;

fn json_name<T: serde::Serialize>(v: &T) -> String {
    match serde_json::to_value(v).expect("schema enum serializes") {
        serde_json::Value::String(s) => s,
        other => panic!("schema enum must serialize to a string, got {other}"),
    }
}

/// Table-cell list of code spans. `empty` says what an empty list means for this field.
fn code_list<S: AsRef<str>>(items: &[S], empty: &str) -> String {
    if items.is_empty() {
        return empty.to_string();
    }
    items.iter().map(|s| format!("`{}`", cell(s.as_ref()))).collect::<Vec<_>>().join(", ")
}

fn cell(s: &str) -> String {
    s.replace('|', "\\|")
}

pub fn render() -> String {
    let s = brushwork_target_schema();
    let mut o = String::new();
    let _ = writeln!(o, "# Brushwork Paperclip syntax reference\n");
    let _ = writeln!(
        o,
        "> Generated from `brushwork_target_schema()`. Do not edit by hand. Regenerate:\n>\n> ```sh\n> RUSTC_WRAPPER='' cargo run --manifest-path libs/rust/Cargo.toml -p dotwork-paperclip --example brushwork_syntax > docs/brushwork-syntax-reference.md\n> ```\n"
    );
    let _ = writeln!(
        o,
        "Language syntax lives in the [Paperclip compiler syntax card](paperclip-llms.txt). Authoring patterns and examples live in the [Brushwork Paperclip catalog](brushwork-paperclip-catalog.md).\n"
    );
    let _ = writeln!(o, "## Schema acceptance vs runtime support\n");
    let _ = writeln!(
        o,
        "This page lists what the Paperclip checker **accepts** for `target {}`. Acceptance means the arg or tag passes schema validation. It does not promise that every renderer (Metal, WebGPU, WebGL2) implements it yet. The catalog and runtime tests are the source for runtime behavior.\n",
        s.id
    );
    let _ = writeln!(o, "## Target\n");
    let _ = writeln!(o, "| Field | Value |\n|---|---|");
    let _ = writeln!(o, "| id | `{}` |", s.id);
    let _ = writeln!(o, "| label | {} |", cell(&s.label));
    let _ = writeln!(o, "| runtime | `{}` |", json_name(&s.runtime));
    let _ = writeln!(o, "| mountable | `{}` |", s.mountable);
    let embeds: Vec<String> = s.embed_modes.iter().map(json_name).collect();
    let _ = writeln!(o, "| embed modes | {} |", code_list(&embeds, "_none_"));
    let _ = writeln!(o, "| pointer mode | `{}` |", json_name(&s.pointer_mode));
    let chain: Vec<String> = s.resolved_fallback_chain().iter().map(|t| t.as_str().to_string()).collect();
    let _ = writeln!(o, "| fallback chain | {} |", code_list(&chain, "_none_"));
    let _ = writeln!(o, "| unknown elements | `{}` |", s.allow_unknown_elements);
    let _ = writeln!(o, "| child mounts | `{}` |", s.supports_child_mounts);
    let _ = writeln!(o, "| reserved props | {} |", code_list(&s.reserved_props, "_none_"));
    let _ = writeln!(o, "\n{}\n", s.description);

    let _ = writeln!(o, "## Elements\n");
    let _ = writeln!(o, "| Tag | Role | Strict | Styles | Description |\n|---|---|---|---|---|");
    for e in &s.elements {
        let _ = writeln!(
            o,
            "| `{}` | `{}` | {} | {} | {} |",
            cell(&e.tag),
            cell(&json_name(&e.role)),
            if e.strict_args { "yes" } else { "no" },
            code_list(&e.allowed_styles, "_any_"),
            cell(&e.description)
        );
    }
    let _ = writeln!(o, "\nStrict elements reject args not listed below. Non-strict elements also accept other keys.\n");
    let _ = writeln!(o, "### Element args\n");
    let _ = writeln!(o, "| Tag | Args |\n|---|---|");
    for e in &s.elements {
        let mut args = e.allowed_args.clone();
        for a in &e.args {
            if !args.contains(&a.name) {
                args.push(a.name.clone());
            }
        }
        let empty = if e.strict_args { "_none_" } else { "_any_" };
        let _ = writeln!(o, "| `{}` | {} |", cell(&e.tag), code_list(&args, empty));
    }

    let _ = writeln!(o, "\n## Common component args\n");
    let _ = writeln!(
        o,
        "Every Paperclip component instance accepts these args in any target. The list comes from `paperclip::schema::COMMON_INSTANCE_ARGS`.\n"
    );
    let _ = writeln!(o, "| Arg |\n|---|");
    for a in COMMON_INSTANCE_ARGS {
        let _ = writeln!(o, "| `{}` |", cell(a));
    }

    let _ = writeln!(o, "\n## Brushwork instance args\n");
    let _ = writeln!(
        o,
        "Component instances in `target {}` also accept these placement, look and motion args.\n",
        s.id
    );
    let _ = writeln!(o, "| Arg |\n|---|");
    if s.instance_args.is_empty() {
        let _ = writeln!(o, "| _none_ |");
    }
    for a in &s.instance_args {
        let _ = writeln!(o, "| `{}` |", cell(a));
    }

    let _ = writeln!(o, "\n## Triggers\n");
    let _ = writeln!(o, "| Kind | Example | Description |\n|---|---|---|");
    for t in &s.triggers {
        let _ = writeln!(o, "| `{}` | `{}` | {} |", cell(&t.kind), cell(&t.example), cell(&t.description));
    }

    if let Some(m) = &s.motion {
        let _ = writeln!(o, "\n## Motion\n");
        let _ = writeln!(o, "| Field | Value |\n|---|---|");
        let _ = writeln!(o, "| drivers (`blend <driver>`) | {} |", code_list(&m.drivers, "_none_"));
        let _ = writeln!(o, "| prop drivers | `{}` |", m.supports_prop_drivers);
        let _ = writeln!(o, "| motion functions | {} |", code_list(&m.motion_functions, "_none_"));
    }

    if !s.theme_bindings.is_empty() {
        let _ = writeln!(o, "\n## Theme bindings\n");
        let _ = writeln!(o, "| Host | Binding | Tokens |\n|---|---|---|");
        for b in &s.theme_bindings {
            let keys = code_list(&b.token_keys, "_none_");
            for (host, expr) in &b.target_bindings {
                let _ = writeln!(o, "| {} | `{}` | {keys} |", cell(host), cell(expr));
            }
        }
    }

    let _ = writeln!(o, "\n## Expression builtins\n");
    let _ = writeln!(o, "The compiler evaluates these helpers in arg and token expressions.\n");
    let _ = writeln!(o, "| Signature | Description |\n|---|---|");
    for (sig, desc) in BUILTIN_EVAL_FUNCTIONS {
        let _ = writeln!(o, "| `{}` | {} |", cell(sig), cell(desc));
    }
    o
}

fn main() {
    print!("{}", render());
}
