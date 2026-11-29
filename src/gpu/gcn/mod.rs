//! The GCN shader front end: instruction decoding, the vertex fetch program,
//! SPIR-V translation, and the draw-time constant resolution.

pub mod decode;
pub mod fetch;
pub mod spirv;
pub mod translate;

pub use fetch::{AttributeFetch, BufferDescriptor, FetchProgram};
pub use spirv::Stage;
pub use translate::{ConstantLoad, PsInput, Translated};

/// Fills the uniform buffer dwords a draw needs.
///
/// The loads are walked in program order so a load can use the result of an
/// earlier one. `user_data` seeds the scalar registers; `read` fetches guest
/// memory. Returns the dwords to place at the start of the stage's constant
/// region, and the problems found on the way.
pub fn resolve_constants<F>(
    loads: &[ConstantLoad],
    user_data: &[u32],
    read: F,
) -> (Vec<u32>, Vec<String>)
where
    F: Fn(u64, usize) -> Result<Vec<u8>, String>,
{
    let mut sgprs = [0u32; 128];
    let mut out = Vec::new();
    let mut problems = Vec::new();

    for (index, value) in user_data.iter().take(32).enumerate() {
        sgprs[index] = *value;
    }

    for load in loads {
        let load_info = &load.load;
        if !load_info.imm {
            problems.push(format!(
                "constant load at s{} uses a register offset, which is not supported",
                load_info.sbase
            ));
            continue;
        }
        let base_index = usize::from(load_info.sbase);
        if base_index + 1 >= sgprs.len() {
            problems.push(format!(
                "constant load reads s[{base_index}:{}], which does not exist",
                base_index + 1
            ));
            continue;
        }
        let base = u64::from(sgprs[base_index]) | (u64::from(sgprs[base_index + 1]) << 32);
        let address = base.wrapping_add(u64::from(load_info.offset) * 4);
        let bytes = match read(address, usize::from(load_info.count) * 4) {
            Ok(bytes) => bytes,
            Err(error) => {
                problems.push(format!("constant load at {address:#x}: {error}"));
                continue;
            }
        };

        let needed = usize::try_from(load.ubo_offset).unwrap_or(0) + usize::from(load_info.count);
        if out.len() < needed {
            out.resize(needed, 0);
        }
        for index in 0..usize::from(load_info.count) {
            let start = index * 4;
            let mut word = [0u8; 4];
            word.copy_from_slice(&bytes[start..start + 4]);
            let value = u32::from_le_bytes(word);
            out[usize::try_from(load.ubo_offset).unwrap_or(0) + index] = value;
            let dst = usize::from(load_info.sdst) + index;
            if dst < sgprs.len() {
                sgprs[dst] = value;
            }
        }
    }

    (out, problems)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpu::gcn::fetch::SmemLoad;
    use crate::gpu::gcn::translate::{ConstantLoad, VS_CONSTANTS};

    #[test]
    fn constants_are_copied_from_guest_memory() {
        let loads = [ConstantLoad {
            ubo_offset: VS_CONSTANTS,
            load: SmemLoad {
                sbase: 0,
                sdst: 0,
                offset: 0,
                count: 4,
                imm: true,
            },
        }];
        let user_data = [0x100u32, 0, 0, 0];
        let mut memory: Vec<u8> = vec![0; 0x200];
        for (index, value) in memory.iter_mut().enumerate() {
            *value = index as u8;
        }
        let (words, problems) = resolve_constants(&loads, &user_data, |address, len| {
            let start = address as usize;
            if start + len > memory.len() {
                return Err("out of bounds".to_string());
            }
            Ok(memory[start..start + len].to_vec())
        });
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(words.len(), usize::try_from(VS_CONSTANTS).unwrap() + 4);
        let tail = &words[usize::try_from(VS_CONSTANTS).unwrap()..];
        assert_eq!(tail[0], u32::from_le_bytes([0x00, 0x01, 0x02, 0x03]));
        assert_eq!(tail[3], u32::from_le_bytes([0x0c, 0x0d, 0x0e, 0x0f]));
    }

    #[test]
    fn a_chained_load_sees_the_previous_result() {
        let loads = [
            ConstantLoad {
                ubo_offset: VS_CONSTANTS,
                load: SmemLoad {
                    sbase: 0,
                    sdst: 4,
                    offset: 0,
                    count: 1,
                    imm: true,
                },
            },
            ConstantLoad {
                ubo_offset: VS_CONSTANTS + 1,
                load: SmemLoad {
                    sbase: 4,
                    sdst: 8,
                    offset: 0,
                    count: 1,
                    imm: true,
                },
            },
        ];
        // The first load returns a pointer to 0x40, the second reads it.
        let mut memory = vec![0u8; 0x80];
        memory[0x20..0x24].copy_from_slice(&0x40u32.to_le_bytes());
        memory[0x40..0x44].copy_from_slice(&0xdead_beefu32.to_le_bytes());
        let user_data = [0x20u32, 0, 0, 0];
        let (words, problems) = resolve_constants(&loads, &user_data, |address, len| {
            let start = address as usize;
            if start + len > memory.len() {
                return Err("out of bounds".to_string());
            }
            Ok(memory[start..start + len].to_vec())
        });
        assert!(problems.is_empty(), "{problems:?}");
        let base = usize::try_from(VS_CONSTANTS).unwrap();
        assert_eq!(words[base], 0x40);
        assert_eq!(words[base + 1], 0xdead_beef);
    }

    #[test]
    fn a_bad_address_is_reported_without_losing_the_rest() {
        let loads = [ConstantLoad {
            ubo_offset: VS_CONSTANTS,
            load: SmemLoad {
                sbase: 0,
                sdst: 0,
                offset: 0,
                count: 2,
                imm: true,
            },
        }];
        let (_, problems) = resolve_constants(&loads, &[0x1000, 0, 0, 0], |_, _| {
            Err("unmapped".to_string())
        });
        assert_eq!(problems.len(), 1);
        assert!(problems[0].contains("unmapped"));
    }
}
