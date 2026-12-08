//! What a Vulkan host needs to know about a SPIR-V binary, read from the words naga wrote: the header,
//! the capabilities it declares, its memory model, its entry points and the descriptor set and
//! binding of each resource.
//!
//! [`compile_wgsl`](crate::shader::compile_wgsl) checks every SPIR-V module it writes with [`read_spirv`]:
//! SPIR-V 1.0 (what Vulkan 1.0 and 1.1 accept, so Android API 29 and up), the `Logical` / `GLSL450`
//! memory model Vulkan requires, one `OpEntryPoint` for each WGSL entry point with its stage,
//! `OriginUpperLeft` on every fragment entry point, and resources bound only where the WGSL binds
//! them (descriptor set = group, binding = binding).
//!
//! The binary is a little-endian list of 32-bit words. [`spirv_bytes`] gives the bytes of a `.spv`
//! file.

use naga::ShaderStage;

/// The first word of every SPIR-V module (dotwork-schema's constant, which `.dotwork` checks use).
pub use dotwork_runtime::schema::SPIRV_MAGIC;

/// The SPIR-V version this crate writes: 1.0, which every Vulkan device accepts.
pub const SPIRV_VERSION: (u8, u8) = (1, 0);

/// The capabilities every Vulkan 1.0 device supports (Vulkan spec, "SPIR-V Environment", required
/// capabilities): Matrix, Shader, InputAttachment, Sampled1D, Image1D, SampledBuffer, ImageBuffer,
/// ImageQuery and DerivativeControl.
pub const VULKAN_BASELINE_CAPABILITIES: [u32; 9] = [0, 1, 40, 43, 44, 46, 47, 50, 51];

const OP_CAPABILITY: u32 = 17;
const OP_MEMORY_MODEL: u32 = 14;
const OP_ENTRY_POINT: u32 = 15;
const OP_EXECUTION_MODE: u32 = 16;
const OP_DECORATE: u32 = 71;

const EXECUTION_MODE_ORIGIN_UPPER_LEFT: u32 = 7;
const ADDRESSING_LOGICAL: u32 = 0;
const MEMORY_MODEL_GLSL450: u32 = 1;
const DECORATION_BINDING: u32 = 33;
const DECORATION_DESCRIPTOR_SET: u32 = 34;

/// The `DescriptorSet` and `Binding` decorations of one id (a resource variable).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpirvBinding {
    pub id: u32,
    pub descriptor_set: Option<u32>,
    pub binding: Option<u32>,
}

/// One `OpEntryPoint`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpirvEntryPoint {
    /// The SPIR-V execution model word (0 vertex, 4 fragment, 5 GLCompute).
    pub execution_model: u32,
    /// The stage, for the three execution models WGSL has.
    pub stage: Option<ShaderStage>,
    pub name: String,
    /// The result id the entry point names, which `OpExecutionMode` refers to.
    pub id: u32,
    /// The execution modes declared for this entry point.
    pub execution_modes: Vec<u32>,
}

impl SpirvEntryPoint {
    /// Fragment shaders in Vulkan must declare `OriginUpperLeft`.
    pub fn origin_upper_left(&self) -> bool {
        self.execution_modes.contains(&EXECUTION_MODE_ORIGIN_UPPER_LEFT)
    }
}

/// The parts of a SPIR-V module [`read_spirv`] reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpirvInfo {
    /// `(major, minor)` from the header.
    pub version: (u8, u8),
    /// The header's generator word.
    pub generator: u32,
    /// Every result id is below this.
    pub bound: u32,
    /// `OpCapability` operands, in order.
    pub capabilities: Vec<u32>,
    /// `(addressing model, memory model)` from `OpMemoryModel`.
    pub memory_model: Option<(u32, u32)>,
    pub entry_points: Vec<SpirvEntryPoint>,
    /// Every id with a `DescriptorSet` or `Binding` decoration, in the order first decorated.
    pub bindings: Vec<SpirvBinding>,
    /// How many instructions follow the header.
    pub instruction_count: usize,
}

impl SpirvInfo {
    /// `(descriptor set, binding)` of every id decorated with both, sorted.
    pub fn binding_pairs(&self) -> Vec<(u32, u32)> {
        let mut pairs: Vec<(u32, u32)> =
            self.bindings.iter().filter_map(|binding| Some((binding.descriptor_set?, binding.binding?))).collect();
        pairs.sort_unstable();
        pairs
    }

    /// The capabilities a Vulkan 1.0 device may not have.
    pub fn capabilities_beyond_vulkan_baseline(&self) -> Vec<u32> {
        self.capabilities.iter().copied().filter(|capability| !VULKAN_BASELINE_CAPABILITIES.contains(capability)).collect()
    }

    /// Whether the memory model is the one Vulkan requires of a shader written for GLSL.450 semantics.
    pub fn is_vulkan_memory_model(&self) -> bool {
        self.memory_model == Some((ADDRESSING_LOGICAL, MEMORY_MODEL_GLSL450))
    }

    pub fn entry_point(&self, name: &str) -> Option<&SpirvEntryPoint> {
        self.entry_points.iter().find(|entry| entry.name == name)
    }
}

fn stage_of(execution_model: u32) -> Option<ShaderStage> {
    match execution_model {
        0 => Some(ShaderStage::Vertex),
        4 => Some(ShaderStage::Fragment),
        5 => Some(ShaderStage::Compute),
        _ => None,
    }
}

/// A SPIR-V literal string: UTF-8 packed four bytes to a word, the first byte lowest, ending at the
/// first zero byte. Returns the string and how many words it took.
fn literal_string(words: &[u32]) -> Result<(String, usize), String> {
    let mut bytes = Vec::new();
    for (index, word) in words.iter().enumerate() {
        for byte in word.to_le_bytes() {
            if byte == 0 {
                let text = String::from_utf8(bytes).map_err(|_| "an entry point name isn't UTF-8".to_string())?;
                return Ok((text, index + 1));
            }
            bytes.push(byte);
        }
    }
    Err("an entry point name has no terminating zero".to_string())
}

/// Reads a SPIR-V module. `Err` says what is malformed: a bad magic number, a header that is too
/// short, or an instruction whose word count runs past the end.
pub fn read_spirv(words: &[u32]) -> Result<SpirvInfo, String> {
    if words.len() < 5 {
        return Err(format!("{} words is shorter than the 5-word SPIR-V header", words.len()));
    }
    if words[0] != SPIRV_MAGIC {
        return Err(format!("the magic number is {:#010x}, not {SPIRV_MAGIC:#010x}", words[0]));
    }
    let version_word = words[1];
    if version_word & 0xff00_00ff != 0 {
        return Err(format!("the version word {version_word:#010x} has bits outside its major and minor bytes"));
    }
    let [_, minor, major, _] = version_word.to_le_bytes();
    if words[4] != 0 {
        return Err(format!("the header's reserved word is {}, not 0", words[4]));
    }
    let mut info = SpirvInfo {
        version: (major, minor),
        generator: words[2],
        bound: words[3],
        capabilities: Vec::new(),
        memory_model: None,
        entry_points: Vec::new(),
        bindings: Vec::new(),
        instruction_count: 0,
    };
    let mut modes: Vec<(u32, u32)> = Vec::new();
    let mut at = 5;
    while at < words.len() {
        let first = words[at];
        let count = usize::try_from(first >> 16).unwrap_or(0);
        let opcode = first & 0xffff;
        if count == 0 {
            return Err(format!("the instruction at word {at} has a word count of 0"));
        }
        let Some(instruction) = words.get(at..at + count) else {
            return Err(format!("the instruction at word {at} (opcode {opcode}) runs past the end of the module"));
        };
        let operands = &instruction[1..];
        match opcode {
            OP_CAPABILITY => {
                let capability =
                    operands.first().ok_or_else(|| format!("OpCapability at word {at} has no operand"))?;
                info.capabilities.push(*capability);
            }
            OP_MEMORY_MODEL => {
                if let [addressing, model, ..] = operands {
                    info.memory_model = Some((*addressing, *model));
                } else {
                    return Err(format!("OpMemoryModel at word {at} needs two operands"));
                }
            }
            OP_ENTRY_POINT => {
                let [execution_model, id, rest @ ..] = operands else {
                    return Err(format!("OpEntryPoint at word {at} is too short"));
                };
                let (name, _) = literal_string(rest)?;
                info.entry_points.push(SpirvEntryPoint {
                    execution_model: *execution_model,
                    stage: stage_of(*execution_model),
                    name,
                    id: *id,
                    execution_modes: Vec::new(),
                });
            }
            OP_EXECUTION_MODE => {
                if let [id, mode, ..] = operands {
                    modes.push((*id, *mode));
                } else {
                    return Err(format!("OpExecutionMode at word {at} needs two operands"));
                }
            }
            OP_DECORATE => {
                let [target, decoration, rest @ ..] = operands else {
                    return Err(format!("OpDecorate at word {at} is too short"));
                };
                if matches!(*decoration, DECORATION_BINDING | DECORATION_DESCRIPTOR_SET) {
                    let value = *rest.first().ok_or_else(|| format!("OpDecorate at word {at} has no value"))?;
                    let index = match info.bindings.iter().position(|binding| binding.id == *target) {
                        Some(index) => index,
                        None => {
                            info.bindings.push(SpirvBinding { id: *target, descriptor_set: None, binding: None });
                            info.bindings.len() - 1
                        }
                    };
                    let entry = &mut info.bindings[index];
                    if *decoration == DECORATION_BINDING {
                        entry.binding = Some(value);
                    } else {
                        entry.descriptor_set = Some(value);
                    }
                }
            }
            _ => {}
        }
        if let Some(problem) = entry_point_id_problem(opcode, operands, info.bound) {
            return Err(problem);
        }
        info.instruction_count += 1;
        at += count;
    }
    for (id, mode) in modes {
        if let Some(entry) = info.entry_points.iter_mut().find(|entry| entry.id == id) {
            entry.execution_modes.push(mode);
        }
    }
    Ok(info)
}

/// An entry point id must be below the header's bound.
fn entry_point_id_problem(opcode: u32, operands: &[u32], bound: u32) -> Option<String> {
    if opcode == OP_ENTRY_POINT {
        if let Some(id) = operands.get(1) {
            if *id == 0 || *id >= bound {
                return Some(format!("OpEntryPoint names id {id}, outside the header's bound {bound}"));
            }
        }
    }
    None
}

/// The bytes of a `.spv` file: every word little-endian, as SPIR-V's magic number shows readers.
pub fn spirv_bytes(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "main" as a literal string: 'm' 'a' 'i' 'n' then a word of zero.
    fn main_name() -> [u32; 2] {
        [u32::from_le_bytes(*b"main"), 0]
    }

    fn instruction(opcode: u32, operands: &[u32]) -> Vec<u32> {
        let count = u32::try_from(operands.len() + 1).unwrap();
        let mut words = vec![(count << 16) | opcode];
        words.extend_from_slice(operands);
        words
    }

    fn tiny_module() -> Vec<u32> {
        let mut words = vec![SPIRV_MAGIC, 0x0001_0000, 0, 8, 0];
        words.extend(instruction(OP_CAPABILITY, &[1]));
        words.extend(instruction(OP_MEMORY_MODEL, &[0, 1]));
        let name = main_name();
        words.extend(instruction(OP_ENTRY_POINT, &[4, 3, name[0], name[1]]));
        words.extend(instruction(OP_EXECUTION_MODE, &[3, 7]));
        words
    }

    #[test]
    fn reads_the_header_capabilities_and_entry_points() {
        let info = read_spirv(&tiny_module()).unwrap();
        assert_eq!(info.version, (1, 0));
        assert_eq!(info.capabilities, [1]);
        assert!(info.is_vulkan_memory_model());
        assert!(info.capabilities_beyond_vulkan_baseline().is_empty());
        let entry = info.entry_point("main").unwrap();
        assert_eq!(entry.stage, Some(ShaderStage::Fragment));
        assert!(entry.origin_upper_left());
        assert_eq!(info.instruction_count, 4);
        assert!(info.bindings.is_empty());
        assert_eq!(&spirv_bytes(&tiny_module())[..4], &[0x03, 0x02, 0x23, 0x07]);
    }

    #[test]
    fn reads_descriptor_sets_and_bindings() {
        let mut words = tiny_module();
        words.extend(instruction(OP_DECORATE, &[5, DECORATION_DESCRIPTOR_SET, 0]));
        words.extend(instruction(OP_DECORATE, &[5, DECORATION_BINDING, 1]));
        words.extend(instruction(OP_DECORATE, &[6, DECORATION_BINDING, 0]));
        words.extend(instruction(OP_DECORATE, &[6, DECORATION_DESCRIPTOR_SET, 0]));
        // Block (2) on a type isn't a binding.
        words.extend(instruction(OP_DECORATE, &[7, 2]));
        let info = read_spirv(&words).unwrap();
        assert_eq!(
            info.bindings,
            [
                SpirvBinding { id: 5, descriptor_set: Some(0), binding: Some(1) },
                SpirvBinding { id: 6, descriptor_set: Some(0), binding: Some(0) },
            ]
        );
        assert_eq!(info.binding_pairs(), [(0, 0), (0, 1)]);
        let mut short = tiny_module();
        short.extend(instruction(OP_DECORATE, &[5, DECORATION_BINDING]));
        assert!(read_spirv(&short).unwrap_err().contains("no value"));
    }

    #[test]
    fn malformed_modules_are_refused() {
        assert!(read_spirv(&[SPIRV_MAGIC, 0x0001_0000]).is_err());
        let mut swapped = tiny_module();
        swapped[0] = SPIRV_MAGIC.swap_bytes();
        assert!(read_spirv(&swapped).unwrap_err().contains("magic"));
        let mut truncated = tiny_module();
        truncated.pop();
        assert!(read_spirv(&truncated).unwrap_err().contains("past the end"));
        let mut zero = tiny_module();
        zero.push(0);
        assert!(read_spirv(&zero).unwrap_err().contains("word count of 0"));
        let mut out_of_bound = tiny_module();
        out_of_bound[3] = 2;
        assert!(read_spirv(&out_of_bound).unwrap_err().contains("bound"));
    }
}
