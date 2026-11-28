//! GCN Shader Compiler
//! 
//! Converte shader GCN bytecode (PS4) in SPIR-V (Vulkan).
//! Implementazione indipendente, NON usa tool Sony.
//! 
//! GCN ISA reference: documentazione AMD pubblica.

use anyhow::Result;
use tracing::{debug, warn};

/// Tipo di shader GCN
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ShaderType {
    Vertex,
    Pixel,      // Fragment
    Compute,
    Geometry,
    Hull,       // Tessellation Control
    Domain,     // Tessellation Evaluation
}

/// Shader GCN compilato
pub struct GcnShader {
    pub shader_type: ShaderType,
    pub bytecode: Vec<u32>,
    pub spirv: Vec<u32>,  // Output SPIR-V
}

impl GcnShader {
    /// Compila GCN bytecode in SPIR-V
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

/// Traduttore GCN ISA -> SPIR-V
struct GcnToSpirv {
    shader_type: ShaderType,
    spirv_instructions: Vec<u32>,
    
    // ID counter SPIR-V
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

    /// Traduce GCN bytecode in SPIR-V
    fn translate(&mut self, bytecode: &[u32]) -> Result<Vec<u32>> {
        // Emetti header SPIR-V
        self.emit_header();
        
        let mut pc = 0usize;
        while pc < bytecode.len() {
            let instr = bytecode[pc];
            
            // Decodifica istruzione GCN
            let (opcode_type, opcode) = decode_gcn_instruction(instr);
            
            match opcode_type {
                // SOP2 - Scalar ALU 2 operandi
                GcnOpcodeType::Sop2 => {
                    self.translate_sop2(opcode, instr, &bytecode[pc..])?;
                    pc += 1;
                }
                // VOP2 - Vector ALU 2 operandi
                GcnOpcodeType::Vop2 => {
                    self.translate_vop2(opcode, instr, &bytecode[pc..])?;
                    pc += 1;
                }
                // SMEM - Scalar Memory
                GcnOpcodeType::Smem => {
                    self.translate_smem(opcode, instr, &bytecode[pc..])?;
                    pc += 2; // SMEM ha sempre un word extra
                }
                // EXP - Export (output vertex/pixel)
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
        // SPIR-V magic number e header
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
        // TODO: emetti SPIR-V IAdd, ISub, etc.
        Ok(())
    }

    fn translate_vop2(&mut self, op: u32, _instr: u32, _rest: &[u32]) -> Result<()> {
        // VOP2 operations: V_ADD_F32, V_MUL_F32, etc.
        debug!("VOP2 op={:#x}", op);
        // TODO: emetti SPIR-V FAdd, FMul, etc.
        Ok(())
    }

    fn translate_smem(&mut self, op: u32, _instr: u32, _rest: &[u32]) -> Result<()> {
        // SMEM: S_LOAD_DWORD etc.
        debug!("SMEM op={:#x}", op);
        Ok(())
    }

    fn translate_exp(&mut self, _instr: u32) -> Result<()> {
        // EXP: vertex position / pixel color output
        debug!("EXP instruction");
        Ok(())
    }

    fn build_spirv(&self) -> Vec<u32> {
        self.spirv_instructions.clone()
    }
}

/// Tipi di opcode GCN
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

/// Decodifica tipo e opcode di un'istruzione GCN
fn decode_gcn_instruction(instr: u32) -> (GcnOpcodeType, u32) {
    // GCN usa encoding a lunghezza variabile con tipo nei bit alti
    let top9 = instr >> 23;
    
    match top9 {
        0b10_0000_000..=0b10_0111_111 => (GcnOpcodeType::Vop2, (instr >> 25) & 0x3F),
        0b10_1111_111                  => (GcnOpcodeType::Vop1, (instr >> 9) & 0xFF),
        0b10_1111_110                  => (GcnOpcodeType::Vopc, (instr >> 17) & 0xFF),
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
