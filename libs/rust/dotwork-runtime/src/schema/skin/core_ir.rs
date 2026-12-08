//! The boundary with the pure core IR every host shares ([`crate::core::Skin`]).
//!
//! [`Skin::to_core`] converts field by field through what the two crates share: a motion goes through
//! the core's [`MotionWire`] (which both read and write motions with), an enum through its word (both
//! spell them alike), and every `extra` lands where the core's own reader puts it: an `extra` object
//! under the key `extra` of the core's flattened map, a param's `help` beside it. So it equals what
//! the core reads from the same `skin.json`.
//! The other way needs no converter: a host writes its core skin as `skin.json`, and this crate reads
//! it strictly ([`Skin::from_json`]) like any authored skin.
//!
//! What the core holds differently, with the same meaning: the defaults it settles (`"stage": "live"`
//! and no stage are both `live`; a param's unset `public` is "not hidden"; an unset `runtimeClass` is
//! what the passes need) and writes left out (`public` and `runtimeClass` written in), and a curve's
//! unset `curve` (`linear`).

use crate::core as dw;
use crate::core::MotionWire;
use serde::de::value::{Error as WordError, StrDeserializer};
use serde::de::{DeserializeOwned, IntoDeserializer};
use serde_json::{Map, Value};

use super::{
    Expose, Layer, MotionSpec, Param, Pass, Scene, Signal, Skin, Slot, State, Transition, TransitionSlots, DEFAULT_OUTPUT,
};
use crate::schema::decode::SchemaError;

impl Skin {
    /// This skin as the core IR, equal to what the core reads from the same `skin.json` (see the module
    /// notes). Refused for what the core can't hold: a word one of its enums doesn't know (an open-enum
    /// word here), a version past `u32`.
    pub fn to_core(&self) -> Result<dw::Skin, SchemaError> {
        let version = u32::try_from(self.version)
            .map_err(|_| SchemaError::Invalid(format!("Skin version {} isn't one the core holds.", self.version)))?;
        Ok(dw::Skin {
            format: self.format.clone(),
            version,
            id: self.id.clone(),
            name: self.name.clone(),
            about: self.about.clone(),
            runtime_class: core_word("runtime class", self.effective_runtime_class().as_str())?,
            temporal: optional_word("temporal", self.temporal.as_ref().map(|temporal| temporal.as_str()))?.unwrap_or_default(),
            mix_space: optional_word("mix space", self.mix_space.as_ref().map(|space| space.as_str()))?.unwrap_or_default(),
            capabilities: self
                .capabilities
                .iter()
                .flatten()
                .map(|capability| core_word("capability", capability.as_str()))
                .collect::<Result<_, _>>()?,
            sizes: self.sizes.clone().unwrap_or_default(),
            slots: self.slots.iter().map(slot_to_core).collect::<Result<_, _>>()?,
            params: self.params.iter().map(param_to_core).collect::<Result<_, _>>()?,
            signals: self.signals.iter().map(signal_to_core).collect::<Result<_, _>>()?,
            layers: self.layers.iter().map(layer_to_core).collect(),
            states: self.states.iter().map(state_to_core).collect(),
            transitions: self.transitions.iter().map(transition_to_core).collect::<Result<_, _>>()?,
            default_transitions: self.default_transitions.as_ref().map(slots_to_core).transpose()?,
            scenes: self.scenes.iter().map(scene_to_core).collect::<Result<_, _>>()?,
            passes: self.passes.iter().map(pass_to_core).collect::<Result<_, _>>()?,
            edges: self
                .edges
                .iter()
                .map(|edge| dw::Edge { from: edge.from.clone(), to: edge.to.clone(), extra: nested(&edge.extra) })
                .collect(),
            output: self.output.clone(),
            extra: nested(&self.extra),
        })
    }
}

impl MotionSpec {
    /// This motion as the core's, through the [`MotionWire`] both write.
    pub fn to_core(&self) -> Result<dw::MotionSpec, SchemaError> {
        dw::MotionSpec::try_from(MotionWire::from(self.clone())).map_err(SchemaError::Invalid)
    }
}

/// A core enum from the word this crate writes for it.
fn core_word<T: DeserializeOwned>(what: &str, word: &str) -> Result<T, SchemaError> {
    let deserializer: StrDeserializer<'_, WordError> = word.into_deserializer();
    T::deserialize(deserializer).map_err(|_| SchemaError::Invalid(format!("The core has no {what} \"{word}\".")))
}

fn optional_word<T: DeserializeOwned>(what: &str, word: Option<&str>) -> Result<Option<T>, SchemaError> {
    word.map(|word| core_word(what, word)).transpose()
}

/// An `extra` object where the core's reader puts it: under the key `extra` of its flattened map.
fn nested(extra: &Map<String, Value>) -> Map<String, Value> {
    let mut out = Map::new();
    if !extra.is_empty() {
        out.insert("extra".to_string(), Value::Object(extra.clone()));
    }
    out
}

/// Unset: inherit.
fn motion_to_core(motion: Option<&MotionSpec>) -> Result<dw::MotionSpec, SchemaError> {
    motion.map_or(Ok(dw::MotionSpec::Inherit), MotionSpec::to_core)
}

/// A param's `help` and `extra` object are what the core's reader keeps in its flattened `extra`.
fn param_to_core(param: &Param) -> Result<dw::Param, SchemaError> {
    let mut extra = nested(&param.extra);
    if let Some(help) = &param.help {
        extra.insert("help".to_string(), Value::from(help.as_str()));
    }
    Ok(dw::Param {
        id: param.id.clone(),
        label: param.label.clone(),
        group: param.group.clone(),
        param_type: core_word("param type", param.kind.as_str())?,
        min: param.min,
        max: param.max,
        step: param.step,
        wrap: param.wrap,
        unit: param.unit.clone(),
        options: param.options.clone(),
        default: param.default.clone(),
        sweet: param.sweet.clone(),
        role: param.role.clone(),
        cost: optional_word("param cost", param.cost.as_ref().map(|cost| cost.as_str()))?.unwrap_or_default(),
        hidden: param.hidden == Some(true),
        public: param.public.unwrap_or(param.hidden != Some(true)),
        extra,
    })
}

fn slot_to_core(slot: &Slot) -> Result<dw::Slot, SchemaError> {
    Ok(dw::Slot {
        id: slot.id.clone(),
        kind: core_word("slot kind", slot.kind.as_str())?,
        label: slot.label.clone(),
        required: slot.required == Some(true),
        live: slot.live == Some(true),
        default: slot.default.clone(),
        accepts: slot.accepts.clone(),
        max_chars: slot.max_chars,
        extra: nested(&slot.extra),
    })
}

fn signal_to_core(signal: &Signal) -> Result<dw::Signal, SchemaError> {
    Ok(dw::Signal {
        id: signal.id.clone(),
        label: signal.label.clone(),
        kind: core_word("signal kind", signal.kind.as_str())?,
        value_type: optional_word("signal type", signal.value_type.as_ref().map(|kind| kind.as_str()))?,
        min: signal.min,
        max: signal.max,
        options: signal.options.clone(),
        extra: nested(&signal.extra),
    })
}

fn layer_to_core(layer: &Layer) -> dw::Layer {
    dw::Layer {
        id: layer.id.clone(),
        label: layer.label.clone(),
        owns: layer.owns.clone(),
        initial: layer.initial.clone(),
        blend: layer.blend.as_ref().map(|blend| dw::Blend {
            input: blend.input.clone(),
            stops: blend
                .stops
                .iter()
                .map(|stop| dw::BlendStop { at: stop.at, state: stop.state.clone(), extra: nested(&stop.extra) })
                .collect(),
            extra: nested(&blend.extra),
        }),
        extra: nested(&layer.extra),
    }
}

fn state_to_core(state: &State) -> dw::State {
    dw::State {
        id: state.id.clone(),
        label: state.label.clone(),
        layer: state.layer.clone(),
        values: state.values.iter().map(|(key, value)| (key.clone(), value.clone())).collect(),
        extra: nested(&state.extra),
    }
}

fn transition_to_core(transition: &Transition) -> Result<dw::Transition, SchemaError> {
    Ok(dw::Transition {
        from: transition.from.clone(),
        to: transition.to.clone(),
        layer: transition.layer.clone(),
        when: transition.when.clone(),
        motion: motion_to_core(transition.motion.as_ref())?,
        interruptible: transition.interruptible,
        extra: nested(&transition.extra),
    })
}

fn slots_to_core(slots: &TransitionSlots) -> Result<dw::TransitionSlots, SchemaError> {
    Ok(dw::TransitionSlots {
        enter: motion_to_core(slots.enter.as_ref())?,
        change: motion_to_core(slots.change.as_ref())?,
        exit: motion_to_core(slots.exit.as_ref())?,
        extra: nested(&slots.extra),
    })
}

fn scene_to_core(scene: &Scene) -> Result<dw::Scene, SchemaError> {
    Ok(dw::Scene {
        id: scene.id.clone(),
        label: scene.label.clone().unwrap_or_default(),
        params: scene.params.iter().map(|(key, value)| (key.clone(), value.clone())).collect(),
        states: scene.states.clone(),
        transition: scene.transition.as_ref().map(slots_to_core).transpose()?,
        extra: nested(&scene.extra),
    })
}

fn pass_to_core(pass: &Pass) -> Result<dw::Pass, SchemaError> {
    let output = pass.output.as_ref().map(|output| dw::PassOutput {
        id: output.id.clone().unwrap_or_else(|| DEFAULT_OUTPUT.to_string()),
        format: output.format.as_ref().map_or_else(|| "rgba8_unorm".to_string(), |format| format.as_str().to_string()),
        scale: output.scale.unwrap_or(1.0) as f32,
        color_space: None,
        extra: nested(&output.extra),
    });
    let expose = pass
        .expose
        .iter()
        .map(|(param, exposed)| {
            let exposed = match exposed {
                Expose::Id(id) => dw::Expose::Id(id.clone()),
                Expose::As(promoted) => dw::Expose::As(dw::ExposeAs {
                    name: promoted.name.clone(),
                    sweet: promoted.sweet.clone(),
                    extra: Map::new(),
                }),
            };
            (param.clone(), exposed)
        })
        .collect();
    Ok(dw::Pass {
        id: pass.id.clone(),
        stage: optional_word("pass stage", pass.stage.as_ref().map(|stage| stage.as_str()))?.unwrap_or_default(),
        kind: core_word("pass kind", pass.kind.as_str())?,
        entry: pass.entry.clone(),
        uses: pass.uses.clone().unwrap_or_default(),
        op: pass.op.clone(),
        feedback: pass.feedback == Some(true),
        on_resize: optional_word("resize", pass.on_resize.as_ref().map(|resize| resize.as_str()))?.unwrap_or_default(),
        warmup_frames: pass.warmup_frames.unwrap_or(0),
        output,
        color_space: optional_word("colour space", pass.color_space.as_ref().map(|space| space.as_str()))?,
        reference: pass.reference.clone(),
        slots: pass.slots.clone(),
        roles: pass.roles.clone(),
        expose,
        pin: pass.pin.clone(),
        extra: nested(&pass.extra),
    })
}
