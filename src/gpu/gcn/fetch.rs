//! The PS4 vertex fetch shader.
//!
//! On the PS4 the CPU does not hand the GPU a vertex layout. The driver
//! compiles a tiny shader that loads the vertex descriptors from the constant
//! buffer and then runs `buffer_load_format_*` for every attribute, writing the
//! results into VGPRs. The real vertex shader reads those VGPRs as inputs.
//!
//! This module interprets that program on the CPU, once per vertex, and
//! decodes the `V#` buffer descriptors it uses. The results are uploaded as an
//! interleaved vertex buffer, one `vec4` per input VGPR.

use crate::gpu::gcn::decode::{self, Inst};

/// A `V#` buffer descriptor, as the fetch shader sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BufferDescriptor {
    pub base: u64,
    pub stride: u32,
    pub num_records: u32,
    pub dst_sel: [u8; 4],
    pub data_format: u8,
    pub num_format: u8,
}

impl BufferDescriptor {
    /// Decodes the four dwords of a `V#`.
    pub fn decode(words: [u32; 4]) -> Self {
        Self {
            base: u64::from(words[0]) | (u64::from(words[1] & 0xffff) << 32),
            stride: (words[1] >> 16) & 0x3fff,
            num_records: words[2],
            dst_sel: [
                (words[3] & 0x7) as u8,
                ((words[3] >> 3) & 0x7) as u8,
                ((words[3] >> 6) & 0x7) as u8,
                ((words[3] >> 9) & 0x7) as u8,
            ],
            data_format: ((words[3] >> 15) & 0xf) as u8,
            num_format: ((words[3] >> 12) & 0x7) as u8,
        }
    }

    /// Bytes one vertex record occupies for this format, before the stride.
    pub fn element_size(&self) -> usize {
        match self.data_format {
            1 | 3 | 10 => 4,
            2 | 5 => 4,
            4 => 4,
            6 | 7 | 8 | 9 => 4,
            11 => 8,
            12 => 8,
            13 => 12,
            14 => 16,
            _ => 4,
        }
    }

    /// Number of components stored per record.
    pub fn components(&self) -> usize {
        match self.data_format {
            1 | 2 | 4 => 1,
            3 | 5 => 2,
            6 | 7 => 3,
            8 | 9 | 10 => 4,
            11 => 2,
            12 => 4,
            13 => 3,
            14 => 4,
            _ => 1,
        }
    }

    /// Reads one record and converts it to four floats, applying `dst_sel`.
    pub fn fetch(&self, record: &[u8]) -> [f32; 4] {
        let stored = self.decode_components(record);
        let mut out = [0.0f32; 4];
        for (index, sel) in self.dst_sel.iter().enumerate() {
            out[index] = match sel {
                0..=3 => stored.get(*sel as usize).copied().unwrap_or(0.0),
                4 => 1.0,
                _ => 0.0,
            };
        }
        out
    }

    fn decode_components(&self, record: &[u8]) -> Vec<f32> {
        let mut out = Vec::with_capacity(self.components());
        let mut offset = 0;
        let width = match self.data_format {
            1 | 3 | 10 => 1,
            2 | 5 | 12 => 2,
            _ => 4,
        };
        for _ in 0..self.components() {
            if offset + width > record.len() {
                out.push(0.0);
                offset += width;
                continue;
            }
            let raw = &record[offset..offset + width];
            out.push(self.convert(raw, width));
            offset += width;
        }
        out
    }

    fn convert(&self, raw: &[u8], width: usize) -> f32 {
        match (width, self.num_format) {
            (1, 0) => f32::from(raw[0]) / 255.0,
            (1, 1) => (f32::from(raw[0] as i8) / 127.0).max(-1.0),
            (1, 4) => f32::from(raw[0]),
            (1, 5) => f32::from(raw[0] as i8),
            (2, 4) => f32::from(u16::from_le_bytes([raw[0], raw[1]])),
            (2, 5) => f32::from(i16::from_le_bytes([raw[0], raw[1]])),
            (2, 0) => f32::from(u16::from_le_bytes([raw[0], raw[1]])) / 65535.0,
            (2, 1) => (f32::from(i16::from_le_bytes([raw[0], raw[1]])) / 32767.0).max(-1.0),
            // 16-bit data that is not normalised is a half float.
            (2, _) => half_to_float(u16::from_le_bytes([raw[0], raw[1]])),
            (4, 4) => u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]) as f32,
            (4, 5) => (u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]) as i32) as f32,
            (4, _) => f32::from_bits(u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]])),
            _ => 0.0,
        }
    }
}

/// IEEE 754 binary16 to binary32.
pub fn half_to_float(bits: u16) -> f32 {
    let sign = u32::from(bits >> 15) << 31;
    let exponent = u32::from((bits >> 10) & 0x1f);
    let mantissa = u32::from(bits & 0x3ff);
    let out = match exponent {
        0 => {
            if mantissa == 0 {
                sign
            } else {
                // Subnormal: renormalise.
                let mut exp = 127 - 15 + 1;
                let mut man = mantissa;
                while man & 0x400 == 0 {
                    man <<= 1;
                    exp -= 1;
                }
                sign | ((exp as u32) << 23) | ((man & 0x3ff) << 13)
            }
        }
        0x1f => sign | 0x7f80_0000 | (mantissa << 13),
        _ => sign | ((exponent + 127 - 15) << 23) | (mantissa << 13),
    };
    f32::from_bits(out)
}

/// A descriptor load inside the fetch shader.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SmemLoad {
    pub sbase: u8,
    pub sdst: u8,
    pub offset: u32,
    pub count: u8,
    pub imm: bool,
}

/// One attribute fetch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttributeFetch {
    /// First VGPR the attribute lands in.
    pub vdata: u8,
    /// VGPR holding the vertex index.
    pub vaddr: u8,
    /// SGPR holding the descriptor, in quads.
    pub srsrc: u8,
    pub offset: u16,
    pub idxen: bool,
    pub offen: bool,
    pub components: u8,
    /// True for `buffer_load_format_*`, false for `buffer_load_dword*`.
    pub formatted: bool,
}

/// The parsed fetch program.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FetchProgram {
    pub loads: Vec<SmemLoad>,
    pub fetches: Vec<AttributeFetch>,
    pub unsupported: Vec<String>,
}

impl FetchProgram {
    /// Parses a fetch shader.
    pub fn parse(code: &[u32]) -> Self {
        let mut program = Self::default();
        for (pc, inst, _) in decode::walk(code) {
            match inst {
                Inst::Smem {
                    sbase,
                    sdst,
                    offset,
                    count,
                    imm,
                    ..
                } => program.loads.push(SmemLoad {
                    sbase,
                    sdst,
                    offset,
                    count,
                    imm,
                }),
                Inst::Mubuf {
                    op,
                    vaddr,
                    vdata,
                    srsrc,
                    offset,
                    idxen,
                    offen,
                    count,
                    ..
                } => {
                    let formatted = matches!(
                        op,
                        decode::mubuf::LOAD_FORMAT_X
                            | decode::mubuf::LOAD_FORMAT_XY
                            | decode::mubuf::LOAD_FORMAT_XYZ
                            | decode::mubuf::LOAD_FORMAT_XYZW
                    );
                    let raw = matches!(
                        op,
                        decode::mubuf::LOAD_DWORD
                            | decode::mubuf::LOAD_DWORDX2
                            | decode::mubuf::LOAD_DWORDX3
                            | decode::mubuf::LOAD_DWORDX4
                    );
                    if formatted || raw {
                        program.fetches.push(AttributeFetch {
                            vdata,
                            vaddr,
                            srsrc,
                            offset,
                            idxen,
                            offen,
                            components: count,
                            formatted,
                        });
                    } else {
                        program
                            .unsupported
                            .push(format!("buffer op {op:#04x} at dword {pc}"));
                    }
                }
                Inst::Sopp { op, .. } => {
                    if op == decode::sopp::ENDPGM || op == decode::sopp::WAITCNT {
                        continue;
                    }
                }
                Inst::Sop1 { op, .. } => {
                    if op == decode::sop1::SETPC_B64 || op == decode::sop1::SWAPPC_B64 {
                        continue;
                    }
                }
                other => program.unsupported.push(format!("{other:?} at dword {pc}")),
            }
        }
        program
    }

    /// Runs the program for one vertex.
    ///
    /// `read` fetches guest memory. `user_data` is the vertex shader's user
    /// data (the descriptor table pointer lives there). The results are written
    /// into `vgprs` as raw dwords.
    pub fn run<F>(
        &self,
        user_data: &[u32],
        vertex: u32,
        vgprs: &mut [u32; 256],
        read: F,
    ) -> Result<(), String>
    where
        F: Fn(u64, usize) -> Result<Vec<u8>, String>,
    {
        // Resolve the descriptor loads into SGPR values first: the fetches read
        // their descriptor from those registers.
        let mut sgprs = [0u32; 128];
        for load in &self.loads {
            if !load.imm {
                return Err(format!(
                    "descriptor load with a register offset (s{} + s?) is not supported",
                    load.sbase
                ));
            }
            let base_index = usize::from(load.sbase);
            if base_index + 1 >= user_data.len() {
                return Err(format!(
                    "descriptor load reads user data s[{base_index}:{}], which the shader does not have",
                    base_index + 1
                ));
            }
            let base =
                u64::from(user_data[base_index]) | (u64::from(user_data[base_index + 1]) << 32);
            let address = base.wrapping_add(u64::from(load.offset) * 4);
            let bytes = read(address, usize::from(load.count) * 4)?;
            for index in 0..usize::from(load.count) {
                let start = index * 4;
                let mut word = [0u8; 4];
                word.copy_from_slice(&bytes[start..start + 4]);
                let dst = usize::from(load.sdst) + index;
                if dst < sgprs.len() {
                    sgprs[dst] = u32::from_le_bytes(word);
                }
            }
        }

        for fetch in &self.fetches {
            let quad = usize::from(fetch.srsrc) * 4;
            if quad + 3 >= sgprs.len() {
                return Err(format!("descriptor s[{quad}:{}] is out of range", quad + 3));
            }
            let descriptor = BufferDescriptor::decode([
                sgprs[quad],
                sgprs[quad + 1],
                sgprs[quad + 2],
                sgprs[quad + 3],
            ]);

            let mut offset = u64::from(fetch.offset);
            if fetch.idxen {
                let index = u64::from(vertex);
                offset += index * u64::from(descriptor.stride.max(1));
            }
            if fetch.offen {
                let value = vgprs[usize::from(fetch.vaddr)];
                offset += u64::from(value);
            }
            let address = descriptor.base.wrapping_add(offset);
            let size = if fetch.formatted {
                descriptor.element_size()
            } else {
                usize::from(fetch.components) * 4
            };
            let record = read(address, size)?;

            if fetch.formatted {
                let value = descriptor.fetch(&record);
                for component in 0..usize::from(fetch.components) {
                    let dst = usize::from(fetch.vdata) + component;
                    if dst < vgprs.len() {
                        vgprs[dst] = value[component].to_bits();
                    }
                }
            } else {
                for component in 0..usize::from(fetch.components) {
                    let dst = usize::from(fetch.vdata) + component;
                    let start = component * 4;
                    if dst < vgprs.len() && start + 4 <= record.len() {
                        let mut word = [0u8; 4];
                        word.copy_from_slice(&record[start..start + 4]);
                        vgprs[dst] = u32::from_le_bytes(word);
                    }
                }
            }
        }
        Ok(())
    }
}

/// Builds a `V#` for a float vertex buffer, which is what the tests and the
/// built-in scene use.
pub fn float_descriptor(base: u64, stride: u32, components: usize) -> [u32; 4] {
    let data_format = match components {
        1 => 4u32,
        2 => 11,
        3 => 13,
        _ => 14,
    };
    [
        base as u32,
        ((base >> 32) as u32 & 0xffff) | (stride << 16),
        0xffff_ffff,
        (data_format << 15) | 0x688,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn memory_of(data: Vec<u8>) -> impl Fn(u64, usize) -> Result<Vec<u8>, String> {
        move |address, len| {
            let start = address as usize;
            if start + len > data.len() {
                return Err(format!("out of bounds read at {start}"));
            }
            Ok(data[start..start + len].to_vec())
        }
    }

    #[test]
    fn half_floats_convert() {
        assert_eq!(half_to_float(0x3c00), 1.0);
        assert_eq!(half_to_float(0xc000), -2.0);
        assert_eq!(half_to_float(0x0000), 0.0);
        assert_eq!(half_to_float(0x3555), 0.333_251_95);
    }

    #[test]
    fn a_float_descriptor_decodes_back() {
        let words = float_descriptor(0x1000, 32, 4);
        let descriptor = BufferDescriptor::decode(words);
        assert_eq!(descriptor.base, 0x1000);
        assert_eq!(descriptor.stride, 32);
        assert_eq!(descriptor.components(), 4);
        assert_eq!(descriptor.element_size(), 16);
    }

    #[test]
    fn dst_sel_can_force_one_and_zero() {
        let descriptor = BufferDescriptor::decode([
            0,
            0,
            0,
            (14 << 15) | (0 << 0) | (1 << 3) | (4 << 6) | (5 << 9),
        ]);
        let record = [0u8; 16];
        let mut record = record;
        record[0..4].copy_from_slice(&2.0f32.to_le_bytes());
        record[4..8].copy_from_slice(&3.0f32.to_le_bytes());
        let value = descriptor.fetch(&record);
        assert_eq!(value, [2.0, 3.0, 1.0, 0.0]);
    }

    #[test]
    fn unorm_bytes_are_normalised() {
        // 8_8_8_8 with the default component selection.
        let descriptor = BufferDescriptor::decode([0, 0, 0, (10 << 15) | (0x688)]);
        let record = [0u8, 255, 128, 0];
        let value = descriptor.fetch(&record);
        assert_eq!(value[0], 0.0);
        assert_eq!(value[1], 1.0);
        assert!((value[2] - 0.501_960_8).abs() < 1e-6);
    }

    #[test]
    fn a_fetch_program_is_parsed_and_run() {
        // s_load_dwordx4 s[8:11], s[2:3], 0x00 with an immediate offset
        let load = 0xC084_0500u32;
        // buffer_load_format_xyzw v[4:7], v0, s[8:11], 0 idxen
        let fetch = 0xE00C_2000u32;
        let fetch_next = 0x8002_0400u32;
        let setpc = (0b101111101u32 << 23) | ((decode::sop1::SETPC_B64 as u32) << 8);
        let code = [load, 0, fetch, fetch_next, setpc];

        let program = FetchProgram::parse(&code);
        assert_eq!(program.loads.len(), 1);
        assert_eq!(program.fetches.len(), 1);
        assert!(program.unsupported.is_empty());

        // Descriptor table at 0x100, vertex data at 0x1000, two vertices of
        // four floats each.
        let mut memory = vec![0u8; 0x2000];
        let descriptor = float_descriptor(0x1000, 16, 4);
        for (index, word) in descriptor.iter().enumerate() {
            memory[0x100 + index * 4..0x104 + index * 4].copy_from_slice(&word.to_le_bytes());
        }
        for vertex in 0..2u32 {
            for component in 0..4u32 {
                let value = (vertex * 10 + component) as f32;
                let at = 0x1000 + (vertex * 4 + component) as usize * 4;
                memory[at..at + 4].copy_from_slice(&value.to_le_bytes());
            }
        }

        let user_data = [0u32, 0, 0x100, 0];
        let mut vgprs = [0u32; 256];
        program
            .run(&user_data, 1, &mut vgprs, memory_of(memory.clone()))
            .unwrap();
        let expected: Vec<f32> = (10..14).map(|value| value as f32).collect();
        let got: Vec<f32> = (4..8).map(|index| f32::from_bits(vgprs[index])).collect();
        assert_eq!(got, expected);
    }

    #[test]
    fn a_register_offset_descriptor_load_is_reported() {
        // s_load_dword s0, s[2:3], s1
        let word = (0b11000u32 << 27) | (0u32 << 22) | (0 << 15) | (2 << 9);
        let program = FetchProgram::parse(&[word, 0]);
        let user_data = [0u32; 8];
        let mut vgprs = [0u32; 256];
        let error = program
            .run(&user_data, 0, &mut vgprs, memory_of(vec![0; 64]))
            .unwrap_err();
        assert!(error.contains("register offset"), "{error}");
    }

    #[test]
    fn a_missing_user_data_slot_is_reported() {
        let load = 0xC084_0500u32;
        let program = FetchProgram::parse(&[load, 0]);
        let user_data = [0u32; 2];
        let mut vgprs = [0u32; 256];
        let error = program
            .run(&user_data, 0, &mut vgprs, memory_of(vec![0; 64]))
            .unwrap_err();
        assert!(error.contains("user data"), "{error}");
    }
}
