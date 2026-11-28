//! GCN Shader Compiler
//! 
//! Converts GCN bytecode shaders (PS4) into SPIR-V (Vulkan).
//! Independent implementation; no Sony tooling is used.
//! 
//! GCN ISA reference: public AMD documentation.

use anyhow::Result;
use tracing::{debug, warn};

/// GCN shader stage
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ShaderType {
    Vertex,
    Pixel,      // Fragment
    Compute,
    Geometry,
    Hull,       // Tessellation Control
    Domain,     // Tessellation Evaluation
}

/// A compiled GCN shader
pub struct GcnShader {
    pub shader_type: ShaderType,
    pub bytecode: Vec<u32>,
    pub spirv: Vec<u32>,  // Output SPIR-V
}

impl GcnShader {
    /// Compiles GCN bytecode into SPIR-V
    pub fn compile(bytecode: &[u32], shader_type: ShaderType) -> Result<Self> {
        debug!("Compilazione shader {:?}: {} dwords", shader_type, bytecode.len());
        
        let mut compiler = GcnToSpirv::new(shader_type);
        let spirv = compiler.translate(bytecode)?;
        
        Ok(Self {
            shader_type,
            bytecode: bytecode.to_vec(),
            spirv,
        })
    }
}

/// GCN ISA -> SPIR-V translator
struct GcnToSpirv {
    shader_type: ShaderType,
    spirv_instructions: Vec<u32>,
    
    // SPIR-V id counter
    next_id: u32,
}

impl GcnToSpirv {
    fn new(shader_type: ShaderType) -> Self {
        Self {
            shader_type,
            spirv_instructions: Vec::new(),
            next_id: 1,
        }
    }

    fn new_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// Translates GCN bytecode into SPIR-V
    fn translate(&mut self, bytecode: &[u32]) -> Result<Vec<u32>> {
        // Emit the SPIR-V header
        self.emit_header();
        
        let mut pc = 0usize;
        while pc < bytecode.len() {
            let instr = bytecode[pc];
            
            // Decode the GCN instruction
            let (opcode_type, opcode) = decode_gcn_instruction(instr);
            
            match opcode_type {
                // SOP2 - scalar ALU, two operands
                GcnOpcodeType::Sop2 => {
                    self.translate_sop2(opcode, instr, &bytecode[pc..])?;
                    pc += 1;
                }
                // VOP2 - vector ALU, two operands
                GcnOpcodeType::Vop2 => {
                    self.translate_vop2(opcode, instr, &bytecode[pc..])?;
                    pc += 1;
                }
                // SMEM - scalar memory
                GcnOpcodeType::Smem => {
                    self.translate_smem(opcode, instr, &bytecode[pc..])?;
                    pc += 2; // SMEM always carries one extra word
                }
                // EXP - export (vertex/pixel output)
                GcnOpcodeType::Exp => {
                    self.translate_exp(instr)?;
                    pc += 2;
                }
                GcnOpcodeType::Unknown => {
                    warn!("GCN opcode sconosciuto: {:#010x}", instr);
                    pc += 1;
                }
                _ => { pc += 1; }
            }
        }
        
        Ok(self.build_spirv())
    }

    fn emit_header(&mut self) {
        // SPIR-V magic number and header
        self.spirv_instructions.extend_from_slice(&[
            0x07230203,  // Magic
            0x00010500,  // Version 1.5
            0x000D0000,  // Generator (Pc4)
            self.next_id + 100,  // ID bound (placeholder)
            0,           // Reserved
        ]);
    }

    fn translate_sop2(&mut self, op: u32, _instr: u32, _rest: &[u32]) -> Result<()> {
        // SOP2 operations: S_ADD_U32, S_SUB_U32, etc.
        debug!("SOP2 op={:#x}", op);
        // TODO: emit SPIR-V IAdd, ISub, and so on
        Ok(())
    }

    fn translate_vop2(&mut self, op: u32, _instr: u32, _rest: &[u32]) -> Result<()> {
        // VOP2 operations: V_ADD_F32, V_MUL_F32, etc.
        debug!("VOP2 op={:#x}", op);
        // TODO: emit SPIR-V FAdd, FMul, and so on
        Ok(())
    }

    fn translate_smem(&mut self, op: u32, _instr: u32, _rest: &[u32]) -> Result<()> {
        // SMEM: S_LOAD_DWORD etc.
        debug!("SMEM op={:#x}", op);
        Ok(())
    }

    fn translate_exp(&mut self, _instr: u32) -> Result<()> {
        // EXP: vertex position / pixel colour output
        debug!("EXP instruction");
        Ok(())
    }

    fn build_spirv(&self) -> Vec<u32> {
        self.spirv_instructions.clone()
    }
}

/// GCN opcode types
#[derive(Debug, Clone, Copy, PartialEq)]
enum GcnOpcodeType {
    Sop2,   // Scalar ALU 2-src
    Sopk,   // Scalar ALU con costante
    Sop1,   // Scalar ALU 1-src
    Sopc,   // Scalar ALU compare
    Sopp,   // Scalar special
    Smem,   // Scalar memory
    Vop2,   // Vector ALU 2-src
    Vop1,   // Vector ALU 1-src
    Vopc,   // Vector ALU compare
    Vop3,   // Vector ALU 3-src
    Vintrp, // Vector interpolate
    Ds,     // Data share
    Mubuf,  // Memory untyped buffer
    Mtbuf,  // Memory typed buffer
    Mimg,   // Memory image
    Exp,    // Export
    Unknown,
}

/// Decodes the type and opcode of a GCN instruction.
// The binary literals below are grouped in threes because the GCN encoding on
// this path is split into 3-bit fields, not bytes.
#[allow(clippy::unusual_byte_groupings)]
fn decode_gcn_instruction(instr: u32) -> (GcnOpcodeType, u32) {
    // GCN uses variable-length encoding with the type in the high bits
    let top9 = instr >> 23;
    
    match top9 {
        0b00_0000_000..=0b01_1110_111 => (GcnOpcodeType::Vop2, (instr >> 25) & 0x3F),
        0b01_1111_000..=0b01_1111_011 => (GcnOpcodeType::Vopc, (instr >> 17) & 0xFF),
        0b01_1111_100..=0b01_1111_111 => (GcnOpcodeType::Vop1, (instr >> 9) & 0xFF),
        0b10_1100_000..=0b10_1101_111 => (GcnOpcodeType::Vop3, (instr >> 17) & 0x1FF),
        0b11_0000_000..=0b11_0000_001 => (GcnOpcodeType::Smem, (instr >> 18) & 0x1F),
        0b11_0001_000..=0b11_0001_001 => (GcnOpcodeType::Ds,   (instr >> 17) & 0xFF),
        0b11_0010_000..=0b11_0010_111 => (GcnOpcodeType::Mubuf, (instr >> 18) & 0x7F),
        0b11_0011_100..=0b11_0011_101 => (GcnOpcodeType::Mtbuf, (instr >> 19) & 0x7),
        0b11_0011_110..=0b11_0011_111 => (GcnOpcodeType::Mimg, (instr >> 18) & 0x7F),
        0b11_0001_111                  => (GcnOpcodeType::Exp,  0),
        0b10_1110_000..=0b10_1110_011 => (GcnOpcodeType::Sop2, (instr >> 23) & 0x7F),
        0b10_1111_000..=0b10_1111_011 => (GcnOpcodeType::Sopk, (instr >> 23) & 0xF),
        0b10_1111_100                  => (GcnOpcodeType::Sop1, (instr >> 8) & 0xFF),
        0b10_1111_101                  => (GcnOpcodeType::Sopc, (instr >> 16) & 0x7F),
        0b10_1111_111                  => (GcnOpcodeType::Sopp, (instr >> 16) & 0x7F),
        _ => (GcnOpcodeType::Unknown, 0),
    }
}
