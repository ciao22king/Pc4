//! GCN instruction decoding.
//!
//! The PS4 runs GCN 1.1 shaders: 32-bit instructions, with a 64-bit form for
//! VOP3, EXP, SMEM and the buffer instructions. The field positions below come
//! from the public GCN ISA encoding, not from any Sony tooling.
//!
//! Only the encodings the translator understands are decoded into typed
//! values; anything else comes back as [`Inst::Unknown`] so a shader can still
//! be walked instruction by instruction.

/// Where a source operand lives.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Src {
    Vgpr(u8),
    Sgpr(u8),
    /// 32-bit literal carried in the word after the instruction.
    Literal(u32),
    /// One of the inline integer constants, `1..=64` or `-1..=-16`.
    Int(i32),
    /// One of the inline float constants (0.5, -0.5, 1, -1, 2, -2, 4, -4).
    Float(f32),
    Zero,
    Vcc,
    VccZ,
    ExecZ,
    Scc,
}

/// One decoded instruction.
#[derive(Debug, Clone, PartialEq)]
pub enum Inst {
    Sop1 {
        op: u8,
        dst: u8,
        src: Src,
    },
    Sop2 {
        op: u8,
        dst: u8,
        a: Src,
        b: Src,
    },
    Sopc {
        op: u8,
        a: Src,
        b: Src,
    },
    Sopk {
        op: u8,
        dst: u8,
        imm: i32,
    },
    Sopp {
        op: u8,
        imm: u16,
    },
    Smem {
        op: u8,
        sbase: u8,
        sdst: u8,
        offset: u32,
        /// Offset lives in an SGPR instead of the immediate when false.
        imm: bool,
        /// Dwords loaded.
        count: u8,
    },
    Vop1 {
        op: u8,
        dst: u8,
        src: Src,
    },
    Vop2 {
        op: u8,
        dst: u8,
        a: Src,
        b: u8,
    },
    Vop3 {
        op: u16,
        dst: u8,
        a: Src,
        b: Src,
        c: Src,
        abs: [bool; 3],
        neg: [bool; 3],
        clamp: bool,
    },
    Vopc {
        op: u8,
        a: Src,
        b: u8,
    },
    Vintrp {
        op: u8,
        dst: u8,
        vsrc: u8,
        attr: u8,
        chan: u8,
    },
    Exp {
        /// Raw export target: 0 is the position in a vertex shader and MRT0 in
        /// a pixel shader, 1..31 are parameters or the remaining MRTs.
        target: u8,
        enable: u8,
        compress: u8,
        done: bool,
        src: [u8; 4],
    },
    Mubuf {
        op: u8,
        vaddr: u8,
        vdata: u8,
        srsrc: u8,
        soffset: Src,
        offset: u16,
        idxen: bool,
        offen: bool,
        /// Dwords moved (1..4) for the load/store forms.
        count: u8,
    },
    Unknown {
        word: u32,
    },
}

impl Inst {
    /// Dwords the instruction occupies, literal included.
    pub fn len(&self) -> usize {
        let base = match self {
            Inst::Vop3 { .. } | Inst::Exp { .. } | Inst::Smem { .. } | Inst::Mubuf { .. } => 2,
            _ => 1,
        };
        let literal = matches!(
            self,
            Inst::Vop1 {
                src: Src::Literal(_),
                ..
            } | Inst::Vop2 {
                a: Src::Literal(_),
                ..
            } | Inst::Vopc {
                a: Src::Literal(_),
                ..
            }
        );
        base + usize::from(literal)
    }
}

/// SOP1 opcodes.
pub mod sop1 {
    pub const MOV_B32: u8 = 0x03;
    pub const MOV_B64: u8 = 0x04;
    pub const CMOV_B32: u8 = 0x05;
    pub const NOT_B32: u8 = 0x07;
    pub const SEXT_I32_I8: u8 = 0x19;
    pub const SEXT_I32_I16: u8 = 0x1a;
    pub const SETPC_B64: u8 = 0x20;
    pub const SWAPPC_B64: u8 = 0x21;
    pub const ABS_I32: u8 = 0x34;
}

/// SOP2 opcodes.
pub mod sop2 {
    pub const ADD_U32: u8 = 0x00;
    pub const SUB_U32: u8 = 0x01;
    pub const ADD_I32: u8 = 0x02;
    pub const SUB_I32: u8 = 0x03;
    pub const MIN_I32: u8 = 0x06;
    pub const MIN_U32: u8 = 0x07;
    pub const MAX_I32: u8 = 0x08;
    pub const MAX_U32: u8 = 0x09;
    pub const CSELECT_B32: u8 = 0x0a;
    pub const AND_B32: u8 = 0x0e;
    pub const OR_B32: u8 = 0x10;
    pub const XOR_B32: u8 = 0x12;
    pub const ANDN2_B32: u8 = 0x14;
    pub const ORN2_B32: u8 = 0x16;
    pub const LSHL_B32: u8 = 0x1e;
    pub const LSHR_B32: u8 = 0x20;
    pub const ASHR_I32: u8 = 0x22;
    pub const BFM_B32: u8 = 0x24;
    pub const MUL_I32: u8 = 0x26;
    pub const BFE_U32: u8 = 0x27;
    pub const BFE_I32: u8 = 0x28;
}

/// SOPC opcodes.
pub mod sopc {
    pub const EQ_I32: u8 = 0x00;
    pub const LG_I32: u8 = 0x01;
    pub const GT_I32: u8 = 0x02;
    pub const GE_I32: u8 = 0x03;
    pub const LT_I32: u8 = 0x04;
    pub const LE_I32: u8 = 0x05;
    pub const EQ_U32: u8 = 0x06;
    pub const LG_U32: u8 = 0x07;
    pub const GT_U32: u8 = 0x08;
    pub const GE_U32: u8 = 0x09;
    pub const LT_U32: u8 = 0x0a;
    pub const LE_U32: u8 = 0x0b;
}

/// SOPK opcodes.
pub mod sopk {
    pub const MOVK_I32: u8 = 0x00;
    pub const CMPK_EQ_I32: u8 = 0x03;
    pub const CMPK_LG_I32: u8 = 0x04;
    pub const CMPK_GT_I32: u8 = 0x05;
    pub const CMPK_GE_I32: u8 = 0x06;
    pub const CMPK_LT_I32: u8 = 0x07;
    pub const CMPK_LE_I32: u8 = 0x08;
    pub const CMPK_EQ_U32: u8 = 0x09;
    pub const CMPK_LG_U32: u8 = 0x0a;
    pub const CMPK_GT_U32: u8 = 0x0b;
    pub const CMPK_GE_U32: u8 = 0x0c;
    pub const CMPK_LT_U32: u8 = 0x0d;
    pub const CMPK_LE_U32: u8 = 0x0e;
    pub const ADDK_I32: u8 = 0x0f;
}

/// SOPP opcodes.
pub mod sopp {
    pub const NOP: u8 = 0x00;
    pub const ENDPGM: u8 = 0x01;
    pub const BRANCH: u8 = 0x02;
    pub const CBRANCH_SCC0: u8 = 0x04;
    pub const CBRANCH_SCC1: u8 = 0x05;
    pub const CBRANCH_VCCZ: u8 = 0x06;
    pub const CBRANCH_VCCNZ: u8 = 0x07;
    pub const CBRANCH_EXECZ: u8 = 0x08;
    pub const CBRANCH_EXECNZ: u8 = 0x09;
    pub const WAITCNT: u8 = 0x0c;
}

/// VOP1 opcodes.
pub mod vop1 {
    pub const NOP: u8 = 0x00;
    pub const MOV_B32: u8 = 0x01;
    pub const CVT_F32_I32: u8 = 0x05;
    pub const CVT_F32_U32: u8 = 0x06;
    pub const CVT_U32_F32: u8 = 0x07;
    pub const CVT_I32_F32: u8 = 0x08;
    pub const CVT_F16_F32: u8 = 0x0a;
    pub const CVT_F32_F16: u8 = 0x0b;
    pub const CVT_F32_UBYTE0: u8 = 0x11;
    pub const CVT_F32_UBYTE1: u8 = 0x12;
    pub const CVT_F32_UBYTE2: u8 = 0x13;
    pub const CVT_F32_UBYTE3: u8 = 0x14;
    pub const FRACT_F32: u8 = 0x20;
    pub const TRUNC_F32: u8 = 0x21;
    pub const CEIL_F32: u8 = 0x22;
    pub const RNDNE_F32: u8 = 0x23;
    pub const FLOOR_F32: u8 = 0x24;
    pub const EXP_F32: u8 = 0x25;
    pub const LOG_F32: u8 = 0x27;
    pub const RCP_F32: u8 = 0x2a;
    pub const RSQ_F32: u8 = 0x2e;
    pub const SQRT_F32: u8 = 0x33;
    pub const SIN_F32: u8 = 0x35;
    pub const COS_F32: u8 = 0x36;
    pub const NOT_B32: u8 = 0x37;
}

/// VOP2 opcodes.
pub mod vop2 {
    pub const CNDMASK_B32: u8 = 0x00;
    pub const ADD_F32: u8 = 0x03;
    pub const SUB_F32: u8 = 0x04;
    pub const SUBREV_F32: u8 = 0x05;
    pub const MAC_LEGACY_F32: u8 = 0x06;
    pub const MUL_LEGACY_F32: u8 = 0x07;
    pub const MUL_F32: u8 = 0x08;
    pub const MUL_I32_I24: u8 = 0x09;
    pub const MUL_U32_U24: u8 = 0x0b;
    pub const MIN_F32: u8 = 0x0f;
    pub const MAX_F32: u8 = 0x10;
    pub const MIN_I32: u8 = 0x11;
    pub const MAX_I32: u8 = 0x12;
    pub const MIN_U32: u8 = 0x13;
    pub const MAX_U32: u8 = 0x14;
    pub const LSHR_B32: u8 = 0x15;
    pub const LSHRREV_B32: u8 = 0x16;
    pub const ASHR_I32: u8 = 0x17;
    pub const ASHRREV_I32: u8 = 0x18;
    pub const LSHL_B32: u8 = 0x19;
    pub const LSHLREV_B32: u8 = 0x1a;
    pub const AND_B32: u8 = 0x1b;
    pub const OR_B32: u8 = 0x1c;
    pub const XOR_B32: u8 = 0x1d;
    pub const BFM_B32: u8 = 0x1e;
    pub const MAC_F32: u8 = 0x1f;
    pub const MADMK_F32: u8 = 0x20;
    pub const MADAK_F32: u8 = 0x21;
    pub const ADD_I32: u8 = 0x25;
    pub const SUB_I32: u8 = 0x26;
    pub const SUBREV_I32: u8 = 0x27;
}

/// VOP3-only opcodes.
pub mod vop3 {
    pub const MAD_LEGACY_F32: u16 = 0x140;
    pub const MAD_F32: u16 = 0x141;
    pub const MAD_I32_I24: u16 = 0x142;
    pub const MAD_U32_U24: u16 = 0x143;
    pub const FMA_F32: u16 = 0x14b;
    pub const MIN3_F32: u16 = 0x151;
    pub const MAX3_F32: u16 = 0x154;
    pub const MED3_F32: u16 = 0x157;
}

/// VOPC opcodes.
pub mod vopc {
    pub const F_F32: u8 = 0x00;
    pub const LT_F32: u8 = 0x01;
    pub const EQ_F32: u8 = 0x02;
    pub const LE_F32: u8 = 0x03;
    pub const GT_F32: u8 = 0x04;
    pub const LG_F32: u8 = 0x05;
    pub const GE_F32: u8 = 0x06;
    pub const O_F32: u8 = 0x07;
    pub const NEQ_F32: u8 = 0x08;
    pub const NGE_F32: u8 = 0x09;
    pub const NLT_F32: u8 = 0x0a;
    pub const T_F32: u8 = 0x0b;
    pub const EQ_I32: u8 = 0x10;
    pub const GT_I32: u8 = 0x12;
    pub const GE_I32: u8 = 0x13;
    pub const LT_I32: u8 = 0x14;
    pub const LE_I32: u8 = 0x15;
    pub const EQ_U32: u8 = 0x18;
    pub const GT_U32: u8 = 0x1a;
    pub const GE_U32: u8 = 0x1b;
    pub const LT_U32: u8 = 0x1c;
    pub const LE_U32: u8 = 0x1d;
}

/// VINTRP opcodes.
pub mod vintrp {
    pub const P1_F32: u8 = 0x00;
    pub const P2_F32: u8 = 0x01;
    pub const P1_F32_MOV: u8 = 0x02;
}

/// Buffer instructions used by the fetch shader.
pub mod mubuf {
    pub const LOAD_FORMAT_X: u8 = 0x00;
    pub const LOAD_FORMAT_XY: u8 = 0x01;
    pub const LOAD_FORMAT_XYZ: u8 = 0x02;
    pub const LOAD_FORMAT_XYZW: u8 = 0x03;
    pub const LOAD_DWORD: u8 = 0x08;
    pub const LOAD_DWORDX2: u8 = 0x09;
    pub const LOAD_DWORDX3: u8 = 0x0a;
    pub const LOAD_DWORDX4: u8 = 0x0b;
}

/// Decodes the instruction at `pc`.
pub fn decode(words: &[u32], pc: usize) -> (Inst, usize) {
    let Some(&word) = words.get(pc) else {
        return (Inst::Unknown { word: 0 }, 1);
    };
    let next = words.get(pc + 1).copied().unwrap_or(0);

    // The families are recognised by their fixed high bits, widest first.
    let inst = if word >> 30 == 0b10 || word >> 28 == 0b1011 {
        decode_scalar(word)
    } else if word >> 27 == 0b11000 {
        decode_smem(word)
    } else if word >> 26 == 0x3e {
        decode_exp(word, next)
    } else if word >> 26 == 0x32 {
        decode_vintrp(word)
    } else if word >> 26 == 0x34 {
        decode_vop3(word, next)
    } else if word >> 26 == 0x38 {
        decode_mubuf(word, next)
    } else if word >> 25 == 0x3f {
        decode_vop1(word, next)
    } else if word >> 25 == 0x3e {
        decode_vopc(word, next)
    } else if word >> 25 <= 0x31 {
        decode_vop2(word, next)
    } else {
        Inst::Unknown { word }
    };

    let len = inst.len().min(words.len().saturating_sub(pc)).max(1);
    (inst, len)
}

fn decode_scalar(word: u32) -> Inst {
    match word >> 23 {
        0x17d => Inst::Sop1 {
            op: ((word >> 8) & 0xff) as u8,
            dst: ((word >> 16) & 0x7f) as u8,
            src: sop_src(word & 0xff),
        },
        0x17e => Inst::Sopc {
            op: ((word >> 16) & 0x7f) as u8,
            a: sop_src(word & 0xff),
            b: sop_src((word >> 8) & 0xff),
        },
        0x17f => Inst::Sopp {
            op: ((word >> 16) & 0x7f) as u8,
            imm: word as u16,
        },
        _ => match word >> 28 {
            0xb => Inst::Sopk {
                op: ((word >> 23) & 0x1f) as u8,
                dst: ((word >> 16) & 0x7f) as u8,
                imm: word as i16 as i32,
            },
            _ => match word >> 30 {
                0b10 => Inst::Sop2 {
                    op: ((word >> 23) & 0x7f) as u8,
                    dst: ((word >> 16) & 0x7f) as u8,
                    a: sop_src(word & 0xff),
                    b: sop_src((word >> 8) & 0xff),
                },
                _ => Inst::Unknown { word },
            },
        },
    }
}

fn decode_vop1(word: u32, next: u32) -> Inst {
    Inst::Vop1 {
        op: ((word >> 9) & 0xff) as u8,
        dst: ((word >> 17) & 0xff) as u8,
        src: vop_src_32(word & 0x1ff, next),
    }
}

fn decode_vop2(word: u32, next: u32) -> Inst {
    Inst::Vop2 {
        op: ((word >> 25) & 0x3f) as u8,
        dst: ((word >> 17) & 0xff) as u8,
        a: vop_src_32(word & 0x1ff, next),
        b: ((word >> 9) & 0xff) as u8,
    }
}

fn decode_vopc(word: u32, next: u32) -> Inst {
    Inst::Vopc {
        op: ((word >> 17) & 0xff) as u8,
        a: vop_src_32(word & 0x1ff, next),
        b: ((word >> 9) & 0xff) as u8,
    }
}

fn decode_vop3(word: u32, next: u32) -> Inst {
    let lo = (u64::from(next) << 32) | u64::from(word);
    Inst::Vop3 {
        op: ((lo >> 17) & 0x1ff) as u16,
        dst: (lo & 0xff) as u8,
        a: vop_src(((lo >> 32) & 0x1ff) as u32),
        b: vop_src(((lo >> 41) & 0x1ff) as u32),
        c: vop_src(((lo >> 50) & 0x1ff) as u32),
        abs: [(lo >> 8) & 1 != 0, (lo >> 11) & 1 != 0, (lo >> 14) & 1 != 0],
        neg: [(lo >> 9) & 1 != 0, (lo >> 12) & 1 != 0, (lo >> 15) & 1 != 0],
        clamp: (lo >> 24) & 1 != 0,
    }
}

fn decode_smem(word: u32) -> Inst {
    let op = ((word >> 22) & 0x1f) as u8;
    let count = match op {
        0..=4 => 1u8 << op,
        8..=12 => 1u8 << (op - 8),
        _ => 1,
    };
    Inst::Smem {
        op,
        sbase: ((word >> 9) & 0x3f) as u8,
        sdst: ((word >> 15) & 0x7f) as u8,
        offset: word & 0xff,
        imm: (word >> 8) & 1 != 0,
        count,
    }
}

fn decode_exp(word: u32, next: u32) -> Inst {
    Inst::Exp {
        target: ((word >> 4) & 0x3f) as u8,
        enable: (word & 0xf) as u8,
        compress: ((word >> 10) & 0x1) as u8,
        done: (word >> 11) & 1 != 0,
        src: [
            (next & 0xff) as u8,
            ((next >> 8) & 0xff) as u8,
            ((next >> 16) & 0xff) as u8,
            ((next >> 24) & 0xff) as u8,
        ],
    }
}

fn decode_vintrp(word: u32) -> Inst {
    Inst::Vintrp {
        op: ((word >> 16) & 0x3) as u8,
        dst: ((word >> 18) & 0xff) as u8,
        vsrc: (word & 0xff) as u8,
        attr: ((word >> 10) & 0x3f) as u8,
        chan: ((word >> 8) & 0x3) as u8,
    }
}

fn decode_mubuf(word: u32, next: u32) -> Inst {
    let op = ((word >> 18) & 0x7f) as u8;
    let count = match op {
        mubuf::LOAD_FORMAT_X | mubuf::LOAD_DWORD => 1,
        mubuf::LOAD_FORMAT_XY | mubuf::LOAD_DWORDX2 => 2,
        mubuf::LOAD_FORMAT_XYZ | mubuf::LOAD_DWORDX3 => 3,
        mubuf::LOAD_FORMAT_XYZW | mubuf::LOAD_DWORDX4 => 4,
        _ => 1,
    };
    Inst::Mubuf {
        op,
        vaddr: (next & 0xff) as u8,
        vdata: ((next >> 8) & 0xff) as u8,
        srsrc: ((next >> 16) & 0x1f) as u8,
        soffset: sop_src((next >> 24) & 0xff),
        offset: (word & 0xfff) as u16,
        idxen: (word >> 13) & 1 != 0,
        offen: (word >> 12) & 1 != 0,
        count,
    }
}

/// 9-bit source operand, with the literal escape of the 32-bit forms.
fn vop_src_32(code: u32, next: u32) -> Src {
    if code == 0xff {
        Src::Literal(next)
    } else {
        vop_src(code)
    }
}

/// 9-bit vector source operand.
pub fn vop_src(code: u32) -> Src {
    match code {
        0..=105 => Src::Sgpr(code as u8),
        106 => Src::Vcc,
        124 => Src::Zero,
        126 => Src::ExecZ,
        128 => Src::Zero,
        129..=192 => Src::Int(code as i32 - 128),
        193..=208 => Src::Int(code as i32 - 208),
        240 => Src::Float(0.5),
        241 => Src::Float(-0.5),
        242 => Src::Float(1.0),
        243 => Src::Float(-1.0),
        244 => Src::Float(2.0),
        245 => Src::Float(-2.0),
        246 => Src::Float(4.0),
        247 => Src::Float(-4.0),
        251 => Src::VccZ,
        253 => Src::Scc,
        256..=511 => Src::Vgpr((code - 256) as u8),
        _ => Src::Zero,
    }
}

/// 8-bit scalar source operand (SOP1/SOP2/SOPC/buffer soffset).
pub fn sop_src(code: u32) -> Src {
    match code {
        0..=105 => Src::Sgpr(code as u8),
        106 => Src::Vcc,
        124 => Src::Zero,
        126 => Src::ExecZ,
        128 => Src::Zero,
        129..=192 => Src::Int(code as i32 - 128),
        193..=208 => Src::Int(code as i32 - 208),
        240 => Src::Float(0.5),
        241 => Src::Float(-0.5),
        242 => Src::Float(1.0),
        243 => Src::Float(-1.0),
        244 => Src::Float(2.0),
        245 => Src::Float(-2.0),
        246 => Src::Float(4.0),
        247 => Src::Float(-4.0),
        251 => Src::VccZ,
        253 => Src::Scc,
        _ => Src::Zero,
    }
}

/// Walks a shader, yielding `(pc, instruction, length)`.
pub fn walk(words: &[u32]) -> Vec<(usize, Inst, usize)> {
    let mut out = Vec::new();
    let mut pc = 0;
    while pc < words.len() {
        let (inst, len) = decode(words, pc);
        out.push((pc, inst, len));
        pc += len;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sop2_add_u32_decodes() {
        // s_add_u32 s0, s0, s1
        let word = (0b10u32 << 30) | (0u32 << 23) | (0 << 16) | (1 << 8);
        let (inst, len) = decode(&[word], 0);
        assert_eq!(
            inst,
            Inst::Sop2 {
                op: sop2::ADD_U32,
                dst: 0,
                a: Src::Sgpr(0),
                b: Src::Sgpr(1)
            }
        );
        assert_eq!(len, 1);
    }

    #[test]
    fn sop1_mov_b32_decodes() {
        let word = (0b101111101u32 << 23) | ((sop1::MOV_B32 as u32) << 8) | (5 << 16) | 3;
        let (inst, _) = decode(&[word], 0);
        assert_eq!(
            inst,
            Inst::Sop1 {
                op: sop1::MOV_B32,
                dst: 5,
                src: Src::Sgpr(3)
            }
        );
    }

    #[test]
    fn sop1_setpc_decodes() {
        // s_setpc_b64 s[0:1]
        let word = (0b101111101u32 << 23) | ((sop1::SETPC_B64 as u32) << 8) | 0;
        let (inst, _) = decode(&[word], 0);
        assert_eq!(
            inst,
            Inst::Sop1 {
                op: sop1::SETPC_B64,
                dst: 0,
                src: Src::Sgpr(0)
            }
        );
    }

    #[test]
    fn vop1_mov_b32_decodes() {
        // v_mov_b32 v2, v1
        let word = (0x3fu32 << 25) | ((vop1::MOV_B32 as u32) << 9) | (2 << 17) | 257;
        let (inst, len) = decode(&[word], 0);
        assert_eq!(
            inst,
            Inst::Vop1 {
                op: vop1::MOV_B32,
                dst: 2,
                src: Src::Vgpr(1)
            }
        );
        assert_eq!(len, 1);
    }

    #[test]
    fn vop2_add_f32_decodes() {
        let word = ((vop2::ADD_F32 as u32) << 25) | (1 << 17) | (2 << 9) | 257;
        let (inst, _) = decode(&[word], 0);
        assert_eq!(
            inst,
            Inst::Vop2 {
                op: vop2::ADD_F32,
                dst: 1,
                a: Src::Vgpr(1),
                b: 2
            }
        );
    }

    #[test]
    fn vop2_with_a_literal_takes_two_dwords() {
        let word = ((vop2::MUL_F32 as u32) << 25) | (1 << 17) | (2 << 9) | 0xff;
        let (inst, len) = decode(&[word, 0x3f80_0000], 0);
        assert_eq!(
            inst,
            Inst::Vop2 {
                op: vop2::MUL_F32,
                dst: 1,
                a: Src::Literal(0x3f80_0000),
                b: 2
            }
        );
        assert_eq!(len, 2);
    }

    #[test]
    fn vop3_mad_f32_decodes() {
        // v_mad_f32 v1, v2, v3, v4
        let lo: u64 = (0x34u64 << 26)
            | ((vop3::MAD_F32 as u64) << 17)
            | 1
            | ((256 + 2) << 32)
            | ((256 + 3) << 41)
            | ((256 + 4) << 50);
        let words = [lo as u32, (lo >> 32) as u32];
        let (inst, len) = decode(&words, 0);
        assert_eq!(len, 2);
        match inst {
            Inst::Vop3 {
                op, dst, a, b, c, ..
            } => {
                assert_eq!(op, vop3::MAD_F32);
                assert_eq!(dst, 1);
                assert_eq!(a, Src::Vgpr(2));
                assert_eq!(b, Src::Vgpr(3));
                assert_eq!(c, Src::Vgpr(4));
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn exp_position_decodes() {
        let word = (0x3eu32 << 26) | (0 << 4) | 0xf | (1 << 11);
        let (inst, len) = decode(&[word, 0x0302_0100], 0);
        assert_eq!(len, 2);
        assert_eq!(
            inst,
            Inst::Exp {
                target: 0,
                enable: 0xf,
                compress: 0,
                done: true,
                src: [0, 1, 2, 3]
            }
        );
    }

    #[test]
    fn smem_load_dwordx4_decodes() {
        // s_load_dwordx4 s[8:11], s[2:3], 0x00 (immediate offset)
        let (inst, len) = decode(&[0xC084_0500, 0], 0);
        assert_eq!(len, 2);
        assert_eq!(
            inst,
            Inst::Smem {
                op: 2,
                sbase: 2,
                sdst: 8,
                offset: 0,
                imm: true,
                count: 4
            }
        );
    }

    #[test]
    fn mubuf_load_format_xyzw_decodes() {
        // buffer_load_format_xyzw v[4:7], v0, s[8:11], 0 idxen
        let (inst, len) = decode(&[0xE00C_2000, 0x8002_0400], 0);
        assert_eq!(len, 2);
        match inst {
            Inst::Mubuf {
                op,
                vaddr,
                vdata,
                srsrc,
                soffset,
                idxen,
                count,
                ..
            } => {
                assert_eq!(op, mubuf::LOAD_FORMAT_XYZW);
                assert_eq!(vaddr, 0);
                assert_eq!(vdata, 4);
                assert_eq!(srsrc, 2, "srsrc counts SGPR quads, so 2 means s[8:11]");
                assert_eq!(soffset, Src::Zero);
                assert!(idxen);
                assert_eq!(count, 4);
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn sopp_endpgm_decodes() {
        // s_endpgm is 0xBF810000
        let (inst, _) = decode(&[0xBF81_0000], 0);
        assert_eq!(
            inst,
            Inst::Sopp {
                op: sopp::ENDPGM,
                imm: 0
            }
        );
    }

    #[test]
    fn sopp_waitcnt_decodes() {
        let (inst, _) = decode(&[0xBF8C_0000], 0);
        assert_eq!(
            inst,
            Inst::Sopp {
                op: sopp::WAITCNT,
                imm: 0
            }
        );
    }

    #[test]
    fn vintrp_decodes() {
        // v_interp_p1_f32 v1, v0, attr0.x
        let word = (0x32u32 << 26) | (1 << 18) | (0 << 10) | (0 << 8) | 0;
        let (inst, _) = decode(&[word], 0);
        assert_eq!(
            inst,
            Inst::Vintrp {
                op: vintrp::P1_F32,
                dst: 1,
                vsrc: 0,
                attr: 0,
                chan: 0
            }
        );
    }

    #[test]
    fn inline_constants_and_operand_fields_are_mapped() {
        assert_eq!(vop_src(129), Src::Int(1));
        assert_eq!(vop_src(193), Src::Int(-15));
        assert_eq!(vop_src(240), Src::Float(0.5));
        assert_eq!(vop_src(242), Src::Float(1.0));
        assert_eq!(vop_src(256), Src::Vgpr(0));
        assert_eq!(vop_src(511), Src::Vgpr(255));
        assert_eq!(sop_src(106), Src::Vcc);
        assert_eq!(sop_src(128), Src::Zero);
    }

    #[test]
    fn a_walk_covers_every_dword() {
        let exp = (0x3eu32 << 26) | 0xf | (1 << 11);
        let words = [exp, 0x0302_0100, 0xBF81_0000];
        let walked = walk(&words);
        assert_eq!(walked.len(), 2);
        assert_eq!(walked[0].0, 0);
        assert_eq!(walked[1].0, 2);
    }
}
