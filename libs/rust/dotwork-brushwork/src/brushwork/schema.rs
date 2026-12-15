//! Zero-copy single-source schemas for Brushwork `BookDocument` JSON decoding and validation.
//!
//! Both [`super::loader`] (plus its sub-decoders in `bones.rs`, `fields.rs`, `path.rs`, and
//! `stream.rs`) and [`super::looks::native_gaps`] borrow fields directly from
//! `serde_json::Map<String, Value>` through these generated structs so decoder keys and
//! closed-world validator allowlists can **never** drift apart — with zero `serde` flat-map
//! binary overhead and zero load-time `Value::clone()`.

use serde_json::{Map, Value};

macro_rules! json_schema {
    (
        $(#[$meta:meta])*
        $vis:vis struct $name:ident {
            $( $field:ident => $json_key:literal ),* $(,)?
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Default)]
        $vis struct $name<'a> {
            $( pub $field: Option<&'a Value>, )*
            pub extra: Vec<(&'a str, &'a Value)>,
        }

        impl<'a> $name<'a> {
            pub fn from_map(map: &'a Map<String, Value>) -> Self {
                let mut out = Self::default();
                for (k, v) in map {
                    match k.as_str() {
                        $( $json_key => out.$field = Some(v), )*
                        _ => out.extra.push((k.as_str(), v)),
                    }
                }
                out
            }

            pub fn unknown_non_null_keys(&self) -> impl Iterator<Item = &'a str> + '_ {
                self.extra
                    .iter()
                    .filter(|(_, v)| !v.is_null())
                    .map(|&(k, _)| k)
            }
        }
    };
}

json_schema! {
    /// Canonical root `BookDocument` JSON schema shared by `loader.rs` and `looks.rs`.
    pub(super) struct RawBook {
        name => "name",
        title => "title",
        id => "id",
        version => "version",
        format => "format",
        description => "description",
        author => "author",
        palette => "palette",
        ground => "ground",
        bg => "bg",
        transparent => "transparent",
        look => "look",
        style => "style",
        interface => "interface",
        role_defaults => "roleDefaults",
        token_bindings => "tokenBindings",
        paintings => "paintings",
        entities => "entities",
        scenes => "scenes",
        backplates => "backplates",
        changes => "changes",
        change => "change",
        layered_manifest => "layeredManifest",
        cast => "cast",
    }
}

json_schema! {
    /// Canonical `BookScene` JSON schema shared by `loader.rs` and `looks.rs`.
    pub(super) struct RawScene {
        name => "name",
        id => "id",
        label => "label",
        ground => "ground",
        bg => "bg",
        holds => "holds",
        change => "change",
    }
}

json_schema! {
    /// Canonical `BookHold` JSON schema shared by `loader.rs` and `looks.rs`.
    pub(super) struct RawHold {
        of => "of",
        as_form => "as",
        at => "at",
        size => "size",
        depth => "depth",
        order => "order",
        alpha => "alpha",
        visible => "visible",
        dots => "dots",
        brush => "brush",
        palette => "palette",
        turn => "turn",
        effects => "effects",
        follows => "follows",
        children => "children",
        transition => "transition",
        id => "id",
        name => "name",
        label => "label",
    }
}

json_schema! {
    /// Canonical `BookEntity` JSON schema shared by `loader.rs`, `fields.rs`, and `looks.rs`.
    pub(super) struct RawEntity {
        forms => "forms",
        brush => "brush",
        dots => "dots",
        palette => "palette",
        flows => "flows",
        material => "material",
        solid => "solid",
        pin_bottom => "pinBottom",
        transition => "transition",
        id => "id",
        name => "name",
        label => "label",
        kind => "kind",
        say => "say",
        role => "role",
    }
}

json_schema! {
    /// Canonical `BookForm` JSON schema shared by `loader.rs`, `fields.rs`, and `looks.rs`.
    pub(super) struct RawForm {
        painting => "painting",
        thread => "thread",
        swing => "swing",
        runs => "runs",
        arrows => "arrows",
        flows => "flows",
        palette => "palette",
        material => "material",
        solid => "solid",
        pin_bottom => "pinBottom",
        name => "name",
        label => "label",
    }
}

json_schema! {
    /// Canonical `form.runs` JSON schema shared by `loader.rs` and `looks.rs`.
    pub(super) struct RawRuns {
        by => "by",
        speed => "speed",
        round => "round",
    }
}

json_schema! {
    /// Canonical `form.swing[]` JSON schema shared by `bones.rs` and `looks.rs`.
    pub(super) struct RawSwing {
        part => "part",
        about => "about",
        angle => "angle",
        duration => "duration",
        phase => "phase",
        lag => "lag",
        hinge => "hinge",
        set => "set",
        power => "power",
        joints => "joints",
    }
}

json_schema! {
    /// Canonical `form.swing[].joints[]` JSON schema shared by `bones.rs` and `looks.rs`.
    pub(super) struct RawBoneJoint {
        about => "about",
        angle => "angle",
        set => "set",
        late => "late",
        soft => "soft",
    }
}

json_schema! {
    /// Canonical `form.thread` JSON schema shared by `fields.rs` and `looks.rs`.
    pub(super) struct RawThread {
        speed => "speed",
        shimmer => "shimmer",
        width => "width",
        sparks => "sparks",
        color => "color",
        colour => "colour",
    }
}

json_schema! {
    /// Canonical `form.arrows[]` JSON schema shared by `path.rs`, `stream.rs`, and `looks.rs`.
    pub(super) struct RawArrow {
        path => "path",
        speed => "speed",
        reach => "reach",
        returns => "returns",
        swirl => "swirl",
        size => "size",
    }
}

json_schema! {
    /// Canonical `form.arrows[].swirl` JSON schema shared by `stream.rs` and `looks.rs`.
    pub(super) struct RawSwirl {
        at => "at",
        size => "size",
        turns => "turns",
        inward => "inward",
    }
}
