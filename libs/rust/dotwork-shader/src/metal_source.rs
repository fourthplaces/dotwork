//! The Metal source for a look's `metal` output, per the calling convention in
//! `designers/layerthing-macos/docs/CONTRACT.md`: the prelude, the generated `LTDials`, the spices in
//! order, then the look's own file. A port of `MetalSource.swift` (`LayerThingEngine`) that builds the
//! same string byte for byte and fails with the same sentences.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::error::ShaderError;
use crate::ident::metal_identifier;
use crate::look::{DialView, LookView, OutputView};
use crate::spices::{self, ResolvedSpice, SpiceLang};
use crate::wgsl_compiler::entry_path;

/// Where one dial sits in `LTDials`: one `float4` per dial, in look.json order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LtDialSlot {
    pub id: String,
    /// The `LTDials` member: the id through [`metal_identifier`].
    pub field: String,
    pub index: usize,
    /// Bytes from the start of the buffer.
    pub offset: usize,
}

/// A built Metal source and what went into it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetalBuild {
    /// The string to hand to `makeLibrary(source:options:)`.
    pub source: String,
    /// The spices, in the order they were pasted, each once.
    pub spices: Vec<ResolvedSpice>,
    /// The output's entry as look.json writes it.
    pub entry: String,
    pub entry_path: PathBuf,
    pub dial_slots: Vec<LtDialSlot>,
    /// Bytes the `LTDials` buffer takes: 16 per dial, and 16 for the `_unused` field of a look with none.
    pub dials_size: usize,
}

impl MetalBuild {
    /// The vertex function the prelude defines.
    pub const VERTEX_FUNCTION: &'static str = "lt_vertex";
    /// The fragment function every look defines.
    pub const FRAGMENT_FUNCTION: &'static str = "look_main";

    pub fn to_json(&self) -> Value {
        let spices: Vec<Value> = self
            .spices
            .iter()
            .map(|spice| {
                json!({
                    "name": spice.name,
                    "path": spice.path.display().to_string(),
                    "label": spice.label,
                    "local": spice.local,
                })
            })
            .collect();
        let dials: Vec<Value> = self
            .dial_slots
            .iter()
            .map(|slot| json!({ "id": slot.id, "field": slot.field, "index": slot.index, "offset": slot.offset }))
            .collect();
        json!({
            "source": self.source,
            "entry": self.entry,
            "vertex_function": Self::VERTEX_FUNCTION,
            "fragment_function": Self::FRAGMENT_FUNCTION,
            "spices": spices,
            "dials": dials,
            "dials_size": self.dials_size,
        })
    }
}

pub struct MetalSource;

impl MetalSource {
    /// `MetalSource.prelude`: the frame and vertex types and the full-screen vertex function.
    pub const PRELUDE: &'static str = concat!(
        "#include <metal_stdlib>\n",
        "using namespace metal;\n",
        "\n",
        "struct LTVertexOut { float4 position [[position]]; float2 uv; };\n",
        "struct LTFrame { float2 size; float time; float seconds; };\n",
        "\n",
        "vertex LTVertexOut lt_vertex(uint vid [[vertex_id]]) {\n",
        "    float2 p = float2((vid << 1) & 2, vid & 2);\n",
        "    LTVertexOut o;\n",
        "    o.position = float4(p * 2.0 - 1.0, 0.0, 1.0);\n",
        "    o.uv = float2(p.x, 1.0 - p.y);\n",
        "    return o;\n",
        "}\n",
    );

    /// `struct LTDials { float4 <id>; ... };` in look.json order, or one `_unused` field.
    pub fn dials_struct(dials: &[DialView]) -> String {
        let fields: Vec<String> = if dials.is_empty() {
            vec!["    float4 _unused;".to_string()]
        } else {
            dials.iter().map(|dial| format!("    float4 {};", metal_identifier(&dial.id))).collect()
        };
        format!("struct LTDials {{\n{}\n}};\n", fields.join("\n"))
    }

    pub fn dial_slots(dials: &[DialView]) -> Vec<LtDialSlot> {
        dials
            .iter()
            .enumerate()
            .map(|(index, dial)| LtDialSlot {
                id: dial.id.clone(),
                field: metal_identifier(&dial.id),
                index,
                offset: index * 16,
            })
            .collect()
    }

    /// Builds the source. Spices resolve from `<look_dir>/spices/metal/<name>.metal` first, then
    /// `<spices_dir>/metal/<name>.metal`; one listed twice is pasted once. The `#line` marks make
    /// compile errors name the spice or look file and its own line numbers.
    ///
    /// Unlike the Swift original, an entry that is absolute or steps out of the look folder with `..`
    /// is refused, so an exported look can't read files outside itself.
    pub fn build(
        look: &LookView,
        output: &OutputView,
        look_dir: &Path,
        spices_dir: Option<&Path>,
    ) -> Result<MetalBuild, ShaderError> {
        let mut parts = vec![Self::PRELUDE.to_string(), Self::dials_struct(&look.dials)];
        let mut seen = HashSet::new();
        let mut spices = Vec::new();
        for name in &output.spices {
            if !seen.insert(name.as_str()) {
                continue;
            }
            let spice = spices::resolve(SpiceLang::Metal, name, name, Some(look_dir), spices_dir)?;
            parts.push(format!("// spice: {name}\n#line 1 \"{}\"\n{}", escaped(&spice.label), spice.text));
            spices.push(spice);
        }
        let entry_path = entry_path(look_dir, &output.entry)?;
        let code = std::fs::read_to_string(&entry_path).map_err(|_| ShaderError::ReadEntry {
            path: entry_path.clone(),
            what: "Metal entry file".to_string(),
        })?;
        parts.push(format!("// look: {}\n#line 1 \"{}\"\n{code}", output.entry, escaped(&output.entry)));

        let dial_slots = Self::dial_slots(&look.dials);
        let dials_size = dial_slots.len().max(1) * 16;
        Ok(MetalBuild {
            source: parts.join("\n"),
            spices,
            entry: output.entry.clone(),
            entry_path,
            dial_slots,
            dials_size,
        })
    }

    /// [`MetalSource::build`] from a parsed `look.json` and an output kind (`metal`).
    pub fn build_json(
        look: &Value,
        output_kind: &str,
        look_dir: &Path,
        spices_dir: Option<&Path>,
    ) -> Result<MetalBuild, ShaderError> {
        let view = LookView::from_json(look)?;
        let output =
            view.output(output_kind).ok_or_else(|| ShaderError::NoOutput { kind: output_kind.to_string() })?;
        Self::build(&view, output, look_dir, spices_dir)
    }
}

/// `MetalSource.escaped`: a path inside a `#line "..."` string.
fn escaped(path: &str) -> String {
    path.replace('\\', "\\\\").replace('"', "\\\"")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dial(id: &str) -> DialView {
        DialView { id: id.to_string(), kind: "number".to_string() }
    }

    #[test]
    fn dials_struct_keeps_look_order() {
        assert_eq!(
            MetalSource::dials_struct(&[dial("paper"), dial("my-dial"), dial("2x")]),
            "struct LTDials {\n    float4 paper;\n    float4 my_dial;\n    float4 _2x;\n};\n"
        );
        assert_eq!(MetalSource::dials_struct(&[]), "struct LTDials {\n    float4 _unused;\n};\n");
    }

    #[test]
    fn slots_are_one_float4_each() {
        let slots = MetalSource::dial_slots(&[dial("a"), dial("b-c")]);
        assert_eq!(slots[1].field, "b_c");
        assert_eq!(slots[1].offset, 16);
    }

    #[test]
    fn prelude_matches_swift() {
        assert!(MetalSource::PRELUDE.starts_with("#include <metal_stdlib>\nusing namespace metal;\n\n"));
        assert!(MetalSource::PRELUDE.ends_with("    return o;\n}\n"));
        assert_eq!(escaped("a\\b\"c"), "a\\\\b\\\"c");
    }
}
