//! Translates GCN shader programs into SPIR-V.
//!
//! The model is deliberately close to the hardware:
//!
//! * the 128 SGPRs and 256 VGPRs become two private arrays, so every
//!   instruction maps to a load, an operation and a store;
//! * the vertex shader's user data and its constant buffer loads live in one
//!   uniform buffer the command processor fills per draw;
//! * a VGPR the shader reads before writing is a vertex attribute (vertex
//!   stage) or an interpolated parameter (pixel stage);
//! * `exp` becomes `gl_Position`, a `param` output or a fragment output.
//!
//! Straight-line programs are supported. A shader that branches is reported
//! through [`Translated::unsupported`] rather than silently mis-translated.

use super::decode::{self, Inst, Src};
use super::fetch::SmemLoad;
use super::spirv::{glsl, Module, Stage};

/// Where the shader's constants live inside the uniform buffer.
pub const VS_USER_DATA: u32 = 0;
pub const PS_USER_DATA: u32 = 32;
pub const VS_CONSTANTS: u32 = 64;
pub const PS_CONSTANTS: u32 = 64 + 2048;
/// Dwords of constant buffer each stage may use.
pub const CONSTANT_DWORDS: u32 = 2048;

/// A constant buffer read the command processor has to satisfy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConstantLoad {
    pub ubo_offset: u32,
    pub load: SmemLoad,
}

/// A translated shader.
#[derive(Debug, Clone, PartialEq)]
pub struct Translated {
    pub spirv: Vec<u32>,
    /// VGPR indices that are shader inputs, in vertex-attribute order.
    pub inputs: Vec<u8>,
    /// Export targets (vertex) or parameter indices (pixel) the shader uses.
    pub params: Vec<u8>,
    /// Constant buffer reads to fill before the draw.
    pub constants: Vec<ConstantLoad>,
    pub unsupported: Vec<String>,
}

impl Translated {
    /// Bytes per vertex for the interleaved `vec4` layout.
    pub fn vertex_stride(&self) -> u32 {
        self.inputs.len() as u32 * 16
    }
}

/// A pixel shader input: which VGPR holds which parameter component.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PsInput {
    pub vgpr: u8,
    pub param: u8,
    pub component: u8,
}

/// Translates a shader.
pub fn translate(stage: Stage, code: &[u32], ps_inputs: &[PsInput]) -> Translated {
    let mut translated = Translated {
        spirv: Vec::new(),
        inputs: Vec::new(),
        params: Vec::new(),
        constants: Vec::new(),
        unsupported: Vec::new(),
    };

    let analysis = analyze(code, stage, ps_inputs, &mut translated.unsupported);
    translated.inputs = analysis.inputs.clone();
    translated.params = analysis.params.clone();

    let mut module = Module::new(stage);
    module.begin();
    let mut ctx = Ctx {
        module,
        stage,
        unsupported: Vec::new(),
        input_vars: Vec::new(),
        ps_input_cache: Vec::new(),
    };

    // Seed the scalar registers from the uniform buffer.
    let user_data = match stage {
        Stage::Vertex => VS_USER_DATA,
        Stage::Fragment => PS_USER_DATA,
    };
    for index in 0..32u32 {
        let value = ctx.module.ubo_load(user_data + index);
        let slot = ctx.module.const_u32(index);
        ctx.module.s_store(slot, value);
    }

    // Vertex attributes, or interpolated parameters for the pixel stage.
    for (slot, vgpr) in analysis.inputs.iter().enumerate() {
        let variable = ctx.module.input(slot as u32);
        let value = ctx.load_interface(variable);
        ctx.store_vgpr_vec4(*vgpr, value);
    }

    for load in &analysis.constants {
        for index in 0..u32::from(load.load.count) {
            let value = ctx.module.ubo_load(load.ubo_offset + index);
            ctx.store_sgpr(load.load.sdst + index as u8, value);
        }
    }

    emit(&mut ctx, code);

    ctx.module.finish();
    translated.spirv = ctx.module.build();
    translated.constants = analysis.constants;
    translated.unsupported.extend(ctx.unsupported);
    translated
}

/// What a first pass over the program learns.
struct Analysis {
    inputs: Vec<u8>,
    params: Vec<u8>,
    constants: Vec<ConstantLoad>,
    /// Input VGPRs that are parameters, for the pixel stage.
    ps_map: Vec<PsInput>,
    /// Set when a branch was seen: the program is not straight-line.
    has_branches: bool,
}

fn analyze(
    code: &[u32],
    stage: Stage,
    ps_inputs: &[PsInput],
    unsupported: &mut Vec<String>,
) -> Analysis {
    let mut written = [false; 256];
    let mut inputs = Vec::new();
    let mut params: Vec<u8> = Vec::new();
    let mut constants = Vec::new();
    let mut has_branches = false;

    let note_read = |vgpr: u8, written: &mut [bool; 256], inputs: &mut Vec<u8>| {
        if !written[usize::from(vgpr)] && !inputs.contains(&vgpr) {
            inputs.push(vgpr);
        }
    };

    let mut constant_dwords = 0u32;
    for (pc, inst, _) in decode::walk(code) {
        match &inst {
            Inst::Vop1 { dst, src, .. } => {
                if let Src::Vgpr(src) = src {
                    note_read(*src, &mut written, &mut inputs);
                }
                written[usize::from(*dst)] = true;
            }
            Inst::Vop2 { dst, a, b, .. } => {
                if let Src::Vgpr(src) = a {
                    note_read(*src, &mut written, &mut inputs);
                }
                note_read(*b, &mut written, &mut inputs);
                written[usize::from(*dst)] = true;
            }
            Inst::Vop3 { dst, a, b, c, .. } => {
                for src in [a, b, c] {
                    if let Src::Vgpr(src) = src {
                        note_read(*src, &mut written, &mut inputs);
                    }
                }
                written[usize::from(*dst)] = true;
            }
            Inst::Vopc { a, b, .. } => {
                if let Src::Vgpr(src) = a {
                    note_read(*src, &mut written, &mut inputs);
                }
                note_read(*b, &mut written, &mut inputs);
            }
            Inst::Vintrp { dst, vsrc, .. } => {
                note_read(*vsrc, &mut written, &mut inputs);
                written[usize::from(*dst)] = true;
            }
            Inst::Exp {
                target,
                enable,
                src,
                ..
            } => {
                for (component, vgpr) in src.iter().enumerate() {
                    if enable & (1 << component) != 0 {
                        note_read(*vgpr, &mut written, &mut inputs);
                    }
                }
                // Vertex targets 1..=31 are PARAM0..; pixel targets 0..=7 are
                // MRT0.., which is the same numbering once the position is out
                // of the way.
                let index = match (stage, *target) {
                    (Stage::Vertex, 1..=31) => Some(*target - 1),
                    (Stage::Fragment, 0..=7) => Some(*target),
                    _ => None,
                };
                if let Some(index) = index {
                    if !params.contains(&index) {
                        params.push(index);
                    }
                }
            }
            Inst::Mubuf { vdata, vaddr, .. } => {
                note_read(*vaddr, &mut written, &mut inputs);
                written[usize::from(*vdata)] = true;
            }
            Inst::Smem {
                sbase,
                sdst,
                offset,
                count,
                imm,
                ..
            } => {
                let _ = pc;
                constants.push(ConstantLoad {
                    ubo_offset: constant_dwords,
                    load: SmemLoad {
                        sbase: *sbase,
                        sdst: *sdst,
                        offset: *offset,
                        count: *count,
                        imm: *imm,
                    },
                });
                constant_dwords += u32::from(*count);
            }
            Inst::Sopp { op, .. } => {
                use decode::sopp;
                if matches!(
                    *op,
                    sopp::BRANCH
                        | sopp::CBRANCH_SCC0
                        | sopp::CBRANCH_SCC1
                        | sopp::CBRANCH_VCCZ
                        | sopp::CBRANCH_VCCNZ
                        | sopp::CBRANCH_EXECZ
                        | sopp::CBRANCH_EXECNZ
                ) {
                    has_branches = true;
                }
            }
            _ => {}
        }
    }

    if has_branches {
        unsupported
            .push("the shader branches; only straight-line shaders are translated for now".into());
    }

    let base = match stage {
        Stage::Vertex => VS_CONSTANTS,
        Stage::Fragment => PS_CONSTANTS,
    };
    let mut cursor = base;
    for constant in &mut constants {
        constant.ubo_offset = cursor;
        cursor += u32::from(constant.load.count);
    }
    if cursor > base + CONSTANT_DWORDS {
        unsupported.push(format!(
            "constant buffer needs {} dwords, the budget is {CONSTANT_DWORDS}",
            cursor - base
        ));
    }

    // The pixel stage reads parameters through fixed VGPR addresses.
    let mut ps_map = Vec::new();
    if stage == Stage::Fragment {
        let mut kept = Vec::new();
        for vgpr in inputs {
            match ps_inputs.iter().find(|input| input.vgpr == vgpr) {
                Some(input) => {
                    kept.push(vgpr);
                    ps_map.push(*input);
                    if !params.contains(&input.param) {
                        params.push(input.param);
                    }
                }
                None => unsupported.push(format!(
                    "the pixel shader reads v{vgpr}, which no SPI_PS_INPUT_CNTL entry maps to a parameter"
                )),
            }
        }
        inputs = kept;
    }
    params.sort_unstable();

    Analysis {
        inputs,
        params,
        constants,
        ps_map,
        has_branches,
    }
}

struct Ctx {
    module: Module,
    stage: Stage,
    unsupported: Vec<String>,
    input_vars: Vec<u32>,
    ps_input_cache: Vec<(u8, u32)>,
}

impl Ctx {
    fn sgpr(&mut self, index: u8) -> u32 {
        let index = self.module.const_u32(u32::from(index));
        self.module.s_load(index)
    }

    fn store_sgpr(&mut self, index: u8, value: u32) {
        let index = self.module.const_u32(u32::from(index));
        self.module.s_store(index, value);
    }

    fn vgpr_u32(&mut self, index: u8) -> u32 {
        let index = self.module.const_u32(u32::from(index));
        let value = self.module.v_load_f(index);
        self.module.bitcast_u32(value)
    }

    fn vgpr_f32(&mut self, index: u8) -> u32 {
        let index = self.module.const_u32(u32::from(index));
        self.module.v_load_f(index)
    }

    fn store_vgpr_u32(&mut self, index: u8, value: u32) {
        let value = self.module.bitcast_f32(value);
        let index = self.module.const_u32(u32::from(index));
        self.module.v_store_f(index, value);
    }

    fn store_vgpr_f32(&mut self, index: u8, value: u32) {
        let index = self.module.const_u32(u32::from(index));
        self.module.v_store_f(index, value);
    }

    fn store_vgpr_vec4(&mut self, vgpr: u8, value: u32) {
        for component in 0..4u32 {
            let part = self.module.extract(value, component);
            self.store_vgpr_f32(vgpr + component as u8, part);
        }
    }

    fn load_interface(&mut self, variable: u32) -> u32 {
        self.module.load_vec4(variable)
    }

    fn src_u32(&mut self, src: Src) -> Option<u32> {
        Some(match src {
            Src::Vgpr(index) => self.vgpr_u32(index),
            Src::Sgpr(index) => self.sgpr(index),
            Src::Literal(value) => self.module.const_u32(value),
            Src::Int(value) => self.module.const_u32(value as u32),
            Src::Float(value) => {
                let constant = self.module.const_f32(value);
                self.module.bitcast_u32(constant)
            }
            Src::Zero => self.module.const_u32(0),
            Src::Vcc => self.sgpr(106),
            Src::Scc => self.module.scc_load(),
            Src::VccZ => {
                let vcc = self.sgpr(106);
                let zero = self.module.const_u32(0);
                let equal = self.module.i_equal(vcc, zero);
                self.mask(equal)
            }
            Src::ExecZ => self.module.const_u32(0),
        })
    }

    fn src_f32(&mut self, src: Src) -> Option<u32> {
        Some(match src {
            Src::Vgpr(index) => self.vgpr_f32(index),
            Src::Float(value) => self.module.const_f32(value),
            Src::Int(value) => self.module.const_f32(value as f32),
            Src::Literal(value) => {
                let constant = self.module.const_u32(value);
                self.module.bitcast_f32(constant)
            }
            Src::Sgpr(index) => {
                let value = self.sgpr(index);
                self.module.bitcast_f32(value)
            }
            Src::Zero => self.module.const_f32(0.0),
            other => {
                let value = self.src_u32(other)?;
                self.module.bitcast_f32(value)
            }
        })
    }

    fn mask(&mut self, condition: u32) -> u32 {
        let all = self.module.const_u32(0xffff_ffff);
        let zero = self.module.const_u32(0);
        self.module
            .select(self.module.u32_ty(), condition, all, zero)
    }

    fn set_scc(&mut self, condition: u32) {
        let mask = self.mask(condition);
        self.module.scc_store(mask);
    }

    fn set_vcc(&mut self, condition: u32) {
        let mask = self.mask(condition);
        self.store_sgpr(106, mask);
        self.store_sgpr(107, mask);
    }

    fn ps_input(&mut self, param: u8, component: u8) -> Option<u32> {
        let variable = if let Some((_, id)) = self.ps_input_cache.iter().find(|(p, _)| *p == param)
        {
            *id
        } else {
            let id = self.module.input(u32::from(param));
            self.ps_input_cache.push((param, id));
            id
        };
        let vector = self.load_interface(variable);
        Some(self.module.extract(vector, u32::from(component)))
    }

    fn note_unsupported(&mut self, message: String) {
        if self.unsupported.len() < 16 && !self.unsupported.contains(&message) {
            self.unsupported.push(message);
        }
    }
}

fn emit(ctx: &mut Ctx, code: &[u32]) {
    for (pc, inst, _) in decode::walk(code) {
        match inst {
            Inst::Sop1 { op, dst, src } => sop1(ctx, pc, op, dst, src),
            Inst::Sop2 { op, dst, a, b } => sop2(ctx, pc, op, dst, a, b),
            Inst::Sopc { op, a, b } => sopc(ctx, pc, op, a, b),
            Inst::Sopk { op, dst, imm } => sopk(ctx, pc, op, dst, imm),
            Inst::Sopp { op, .. } => {
                use decode::sopp;
                if op == sopp::ENDPGM {
                    return;
                }
                if matches!(op, sopp::NOP | sopp::WAITCNT) {
                    continue;
                }
                ctx.note_unsupported(format!("s_sopp {op:#04x} at dword {pc} is not translated"));
            }
            Inst::Smem { .. } => {
                // Loads were emitted before the body.
            }
            Inst::Vop1 { op, dst, src } => vop1(ctx, pc, op, dst, src),
            Inst::Vop2 { op, dst, a, b } => vop2(ctx, pc, op, dst, a, b),
            Inst::Vop3 {
                op,
                dst,
                a,
                b,
                c,
                abs,
                neg,
                clamp,
            } => vop3(ctx, pc, op, dst, a, b, c, abs, neg, clamp),
            Inst::Vopc { op, a, b } => vopc(ctx, pc, op, a, b),
            Inst::Vintrp {
                dst, attr, chan, ..
            } => {
                if ctx.stage != Stage::Fragment {
                    ctx.note_unsupported(format!("v_interp in a vertex shader at dword {pc}"));
                    continue;
                }
                if let Some(value) = ctx.ps_input(attr, chan) {
                    ctx.store_vgpr_f32(dst, value);
                }
            }
            Inst::Exp {
                target,
                enable,
                src,
                ..
            } => export(ctx, pc, target, enable, src),
            Inst::Mubuf { .. } => {
                ctx.note_unsupported(format!(
                    "buffer memory access at dword {pc} is not translated"
                ));
            }
            Inst::Unknown { word } => {
                ctx.note_unsupported(format!("unknown instruction {word:#010x} at dword {pc}"));
            }
        }
    }
}

fn sop1(ctx: &mut Ctx, pc: usize, op: u8, dst: u8, src: Src) {
    use decode::sop1;
    match op {
        sop1::MOV_B32 => {
            if let Some(value) = ctx.src_u32(src) {
                ctx.store_sgpr(dst, value);
            }
        }
        sop1::MOV_B64 => {
            if let (Some(lo), Some(hi)) = (ctx.src_u32(src), ctx.src_u32(next_word(src))) {
                ctx.store_sgpr(dst, lo);
                ctx.store_sgpr(dst + 1, hi);
            }
        }
        sop1::NOT_B32 => {
            if let Some(value) = ctx.src_u32(src) {
                let result = ctx.module.not(value);
                ctx.store_sgpr(dst, result);
            }
        }
        sop1::SEXT_I32_I8 | sop1::SEXT_I32_I16 => {
            if let Some(value) = ctx.src_u32(src) {
                let shift = if op == sop1::SEXT_I32_I8 { 24 } else { 16 };
                let amount = ctx.module.const_u32(shift);
                let left = ctx.module.shift_left(value, amount);
                let right = ctx.module.shift_right_arithmetic(left, amount);
                ctx.store_sgpr(dst, right);
            }
        }
        sop1::ABS_I32 => {
            if let Some(value) = ctx.src_u32(src) {
                let zero = ctx.module.const_u32(0);
                let negative = ctx.module.s_less_than(value, zero);
                let negated = ctx.module.i_sub(zero, value);
                let result = ctx
                    .module
                    .select(ctx.module.u32_ty(), negative, negated, value);
                ctx.store_sgpr(dst, result);
            }
        }
        sop1::SETPC_B64 | sop1::SWAPPC_B64 => {}
        _ => ctx.note_unsupported(format!("s_sop1 {op:#04x} at dword {pc} is not translated")),
    }
}

fn next_word(src: Src) -> Src {
    match src {
        Src::Sgpr(index) => Src::Sgpr(index + 1),
        Src::Vgpr(index) => Src::Vgpr(index + 1),
        other => other,
    }
}

fn sop2(ctx: &mut Ctx, pc: usize, op: u8, dst: u8, a: Src, b: Src) {
    use decode::sop2;
    let (Some(a), Some(b)) = (ctx.src_u32(a), ctx.src_u32(b)) else {
        ctx.note_unsupported(format!(
            "s_sop2 {op:#04x} at dword {pc} has an unsupported operand"
        ));
        return;
    };
    let result = match op {
        sop2::ADD_U32 | sop2::ADD_I32 => ctx.module.i_add(a, b),
        sop2::SUB_U32 | sop2::SUB_I32 => ctx.module.i_sub(a, b),
        sop2::MIN_I32 => {
            let less = ctx.module.s_less_than(a, b);
            ctx.module.select(ctx.module.u32_ty(), less, a, b)
        }
        sop2::MAX_I32 => {
            let greater = ctx.module.s_greater_than(a, b);
            ctx.module.select(ctx.module.u32_ty(), greater, a, b)
        }
        sop2::MIN_U32 => {
            let less = ctx.module.u_less_than(a, b);
            ctx.module.select(ctx.module.u32_ty(), less, a, b)
        }
        sop2::MAX_U32 => {
            let greater = ctx.module.u_greater_than(a, b);
            ctx.module.select(ctx.module.u32_ty(), greater, a, b)
        }
        sop2::CSELECT_B32 => {
            let scc = ctx.module.scc_load();
            let zero = ctx.module.const_u32(0);
            let set = ctx.module.i_not_equal(scc, zero);
            ctx.module.select(ctx.module.u32_ty(), set, a, b)
        }
        sop2::AND_B32 => ctx.module.bitwise_and(a, b),
        sop2::OR_B32 => ctx.module.bitwise_or(a, b),
        sop2::XOR_B32 => ctx.module.bitwise_xor(a, b),
        sop2::ANDN2_B32 => {
            let inverted = ctx.module.not(b);
            ctx.module.bitwise_and(a, inverted)
        }
        sop2::ORN2_B32 => {
            let inverted = ctx.module.not(b);
            ctx.module.bitwise_or(a, inverted)
        }
        sop2::LSHL_B32 => ctx.module.shift_left(a, b),
        sop2::LSHR_B32 => ctx.module.shift_right_logical(a, b),
        sop2::ASHR_I32 => ctx.module.shift_right_arithmetic(a, b),
        sop2::MUL_I32 => ctx.module.i_mul(a, b),
        sop2::BFM_B32 | sop2::BFE_U32 | sop2::BFE_I32 => {
            ctx.note_unsupported(format!("s_sop2 {op:#04x} at dword {pc} is not translated"));
            return;
        }
        _ => {
            ctx.note_unsupported(format!("s_sop2 {op:#04x} at dword {pc} is not translated"));
            return;
        }
    };
    ctx.store_sgpr(dst, result);
}

fn sopc(ctx: &mut Ctx, pc: usize, op: u8, a: Src, b: Src) {
    use decode::sopc;
    let (Some(a), Some(b)) = (ctx.src_u32(a), ctx.src_u32(b)) else {
        ctx.note_unsupported(format!(
            "s_sopc {op:#04x} at dword {pc} has an unsupported operand"
        ));
        return;
    };
    let condition = match op {
        sopc::EQ_I32 | sopc::EQ_U32 => ctx.module.i_equal(a, b),
        sopc::LG_I32 | sopc::LG_U32 => ctx.module.i_not_equal(a, b),
        sopc::GT_I32 => ctx.module.s_greater_than(a, b),
        sopc::GE_I32 => ctx.module.s_greater_than_equal(a, b),
        sopc::LT_I32 => ctx.module.s_less_than(a, b),
        sopc::LE_I32 => ctx.module.s_less_than_equal(a, b),
        sopc::GT_U32 => ctx.module.u_greater_than(a, b),
        sopc::GE_U32 => ctx.module.u_greater_than_equal(a, b),
        sopc::LT_U32 => ctx.module.u_less_than(a, b),
        sopc::LE_U32 => ctx.module.u_less_than_equal(a, b),
        _ => {
            ctx.note_unsupported(format!("s_sopc {op:#04x} at dword {pc} is not translated"));
            return;
        }
    };
    ctx.set_scc(condition);
}

fn sopk(ctx: &mut Ctx, pc: usize, op: u8, dst: u8, imm: i32) {
    use decode::sopk;
    let value = ctx.module.const_u32(imm as u32);
    match op {
        sopk::MOVK_I32 => ctx.store_sgpr(dst, value),
        sopk::ADDK_I32 => {
            let current = ctx.sgpr(dst);
            let sum = ctx.module.i_add(current, value);
            ctx.store_sgpr(dst, sum);
        }
        sopk::CMPK_EQ_I32 | sopk::CMPK_EQ_U32 => {
            let current = ctx.sgpr(dst);
            let condition = ctx.module.i_equal(current, value);
            ctx.set_scc(condition);
        }
        sopk::CMPK_LG_I32 | sopk::CMPK_LG_U32 => {
            let current = ctx.sgpr(dst);
            let condition = ctx.module.i_not_equal(current, value);
            ctx.set_scc(condition);
        }
        sopk::CMPK_GT_I32 => {
            let current = ctx.sgpr(dst);
            let condition = ctx.module.s_greater_than(current, value);
            ctx.set_scc(condition);
        }
        sopk::CMPK_GE_I32 => {
            let current = ctx.sgpr(dst);
            let condition = ctx.module.s_greater_than_equal(current, value);
            ctx.set_scc(condition);
        }
        sopk::CMPK_LT_I32 => {
            let current = ctx.sgpr(dst);
            let condition = ctx.module.s_less_than(current, value);
            ctx.set_scc(condition);
        }
        sopk::CMPK_LE_I32 => {
            let current = ctx.sgpr(dst);
            let condition = ctx.module.s_less_than_equal(current, value);
            ctx.set_scc(condition);
        }
        sopk::CMPK_GT_U32 => {
            let current = ctx.sgpr(dst);
            let condition = ctx.module.u_greater_than(current, value);
            ctx.set_scc(condition);
        }
        sopk::CMPK_GE_U32 => {
            let current = ctx.sgpr(dst);
            let condition = ctx.module.u_greater_than_equal(current, value);
            ctx.set_scc(condition);
        }
        sopk::CMPK_LT_U32 => {
            let current = ctx.sgpr(dst);
            let condition = ctx.module.u_less_than(current, value);
            ctx.set_scc(condition);
        }
        sopk::CMPK_LE_U32 => {
            let current = ctx.sgpr(dst);
            let condition = ctx.module.u_less_than_equal(current, value);
            ctx.set_scc(condition);
        }
        _ => ctx.note_unsupported(format!("s_sopk {op:#04x} at dword {pc} is not translated")),
    }
}

fn vop1(ctx: &mut Ctx, pc: usize, op: u8, dst: u8, src: Src) {
    use decode::vop1;
    // Integer moves keep the bits, everything else works on floats.
    match op {
        vop1::NOP => return,
        vop1::MOV_B32 => {
            if let Some(value) = ctx.src_u32(src) {
                ctx.store_vgpr_u32(dst, value);
            }
            return;
        }
        vop1::NOT_B32 => {
            if let Some(value) = ctx.src_u32(src) {
                let result = ctx.module.not(value);
                ctx.store_vgpr_u32(dst, result);
            }
            return;
        }
        _ => {}
    }

    let Some(value) = ctx.src_f32(src) else {
        ctx.note_unsupported(format!(
            "v_vop1 {op:#04x} at dword {pc} has an unsupported operand"
        ));
        return;
    };
    let result = match op {
        vop1::CVT_F32_I32 => {
            let bits = ctx.module.bitcast_u32(value);
            ctx.module.convert_s_to_f(bits)
        }
        vop1::CVT_F32_U32 => {
            let bits = ctx.module.bitcast_u32(value);
            ctx.module.convert_u_to_f(bits)
        }
        vop1::CVT_U32_F32 => {
            let converted = ctx.module.convert_f_to_u(value);
            let bits = ctx.module.bitcast_f32(converted);
            ctx.store_vgpr_f32(dst, bits);
            return;
        }
        vop1::CVT_I32_F32 => {
            let converted = ctx.module.convert_f_to_s(value);
            let bits = ctx.module.bitcast_f32(converted);
            ctx.store_vgpr_f32(dst, bits);
            return;
        }
        vop1::CVT_F32_UBYTE0 => {
            let bits = ctx.module.bitcast_u32(value);
            let mask = ctx.module.const_u32(0xff);
            let masked = ctx.module.bitwise_and(bits, mask);
            ctx.module.convert_u_to_f(masked)
        }
        vop1::CVT_F32_UBYTE1 => {
            let bits = ctx.module.bitcast_u32(value);
            let amount = ctx.module.const_u32(8);
            let shifted = ctx.module.shift_right_logical(bits, amount);
            let mask = ctx.module.const_u32(0xff);
            let masked = ctx.module.bitwise_and(shifted, mask);
            ctx.module.convert_u_to_f(masked)
        }
        vop1::CVT_F32_UBYTE2 => {
            let bits = ctx.module.bitcast_u32(value);
            let amount = ctx.module.const_u32(16);
            let shifted = ctx.module.shift_right_logical(bits, amount);
            let mask = ctx.module.const_u32(0xff);
            let masked = ctx.module.bitwise_and(shifted, mask);
            ctx.module.convert_u_to_f(masked)
        }
        vop1::CVT_F32_UBYTE3 => {
            let bits = ctx.module.bitcast_u32(value);
            let amount = ctx.module.const_u32(24);
            let shifted = ctx.module.shift_right_logical(bits, amount);
            ctx.module.convert_u_to_f(shifted)
        }
        vop1::CVT_F32_F16 => {
            ctx.note_unsupported(format!("v_cvt_f32_f16 at dword {pc} is not translated"));
            return;
        }
        vop1::CVT_F16_F32 => {
            ctx.note_unsupported(format!("v_cvt_f16_f32 at dword {pc} is not translated"));
            return;
        }
        vop1::FRACT_F32 => ctx.module.ext(glsl::FRACT, &[value]),
        vop1::TRUNC_F32 => ctx.module.ext(glsl::TRUNC, &[value]),
        vop1::CEIL_F32 => ctx.module.ext(glsl::CEIL, &[value]),
        vop1::RNDNE_F32 => ctx.module.ext(glsl::ROUND_EVEN, &[value]),
        vop1::FLOOR_F32 => ctx.module.ext(glsl::FLOOR, &[value]),
        vop1::EXP_F32 => ctx.module.ext(glsl::EXP2, &[value]),
        vop1::LOG_F32 => ctx.module.ext(glsl::LOG2, &[value]),
        vop1::SQRT_F32 => ctx.module.ext(glsl::SQRT, &[value]),
        vop1::RSQ_F32 => ctx.module.ext(glsl::INVERSE_SQRT, &[value]),
        vop1::SIN_F32 => ctx.module.ext(glsl::SIN, &[value]),
        vop1::COS_F32 => ctx.module.ext(glsl::COS, &[value]),
        vop1::RCP_F32 => {
            let one = ctx.module.const_f32(1.0);
            ctx.module.f_div(one, value)
        }
        _ => {
            ctx.note_unsupported(format!("v_vop1 {op:#04x} at dword {pc} is not translated"));
            return;
        }
    };
    ctx.store_vgpr_f32(dst, result);
}

fn vop2(ctx: &mut Ctx, pc: usize, op: u8, dst: u8, a: Src, b: u8) {
    use decode::vop2;
    let Some(a) = ctx.src_f32(a) else {
        ctx.note_unsupported(format!(
            "v_vop2 {op:#04x} at dword {pc} has an unsupported operand"
        ));
        return;
    };
    let b_value = ctx.vgpr_f32(b);
    let result = match op {
        vop2::ADD_F32 => ctx.module.f_add(a, b_value),
        vop2::SUB_F32 => ctx.module.f_sub(a, b_value),
        vop2::SUBREV_F32 => ctx.module.f_sub(b_value, a),
        vop2::MUL_F32 | vop2::MUL_LEGACY_F32 => ctx.module.f_mul(a, b_value),
        vop2::MAC_F32 | vop2::MAC_LEGACY_F32 => {
            let current = ctx.vgpr_f32(dst);
            let product = ctx.module.f_mul(a, b_value);
            ctx.module.f_add(product, current)
        }
        vop2::MADMK_F32 | vop2::MADAK_F32 => {
            // Both take an inline literal that the decoder keeps in the
            // instruction stream, not in an operand field.
            ctx.note_unsupported(format!("v_madmk/v_madak at dword {pc} is not translated"));
            return;
        }
        vop2::MIN_F32 => ctx.module.ext(glsl::F_MIN, &[a, b_value]),
        vop2::MAX_F32 => ctx.module.ext(glsl::F_MAX, &[a, b_value]),
        vop2::MIN_I32 | vop2::MAX_I32 | vop2::MIN_U32 | vop2::MAX_U32 => {
            let a = ctx.module.bitcast_u32(a);
            let b_bits = ctx.module.bitcast_u32(b_value);
            let condition = match op {
                vop2::MIN_I32 => ctx.module.s_less_than(a, b_bits),
                vop2::MAX_I32 => ctx.module.s_greater_than(a, b_bits),
                vop2::MIN_U32 => ctx.module.u_less_than(a, b_bits),
                _ => ctx.module.u_greater_than(a, b_bits),
            };
            let picked = ctx.module.select(ctx.module.u32_ty(), condition, a, b_bits);
            let bits = ctx.module.bitcast_f32(picked);
            ctx.store_vgpr_f32(dst, bits);
            return;
        }
        vop2::LSHL_B32 | vop2::LSHLREV_B32 => {
            let a = ctx.module.bitcast_u32(a);
            let b_bits = ctx.module.bitcast_u32(b_value);
            let (lhs, rhs) = if op == vop2::LSHL_B32 {
                (a, b_bits)
            } else {
                (b_bits, a)
            };
            let shifted = ctx.module.shift_left(lhs, rhs);
            let bits = ctx.module.bitcast_f32(shifted);
            ctx.store_vgpr_f32(dst, bits);
            return;
        }
        vop2::LSHR_B32 | vop2::LSHRREV_B32 => {
            let a = ctx.module.bitcast_u32(a);
            let b_bits = ctx.module.bitcast_u32(b_value);
            let (lhs, rhs) = if op == vop2::LSHR_B32 {
                (a, b_bits)
            } else {
                (b_bits, a)
            };
            let shifted = ctx.module.shift_right_logical(lhs, rhs);
            let bits = ctx.module.bitcast_f32(shifted);
            ctx.store_vgpr_f32(dst, bits);
            return;
        }
        vop2::ASHR_I32 | vop2::ASHRREV_I32 => {
            let a = ctx.module.bitcast_u32(a);
            let b_bits = ctx.module.bitcast_u32(b_value);
            let (lhs, rhs) = if op == vop2::ASHR_I32 {
                (a, b_bits)
            } else {
                (b_bits, a)
            };
            let shifted = ctx.module.shift_right_arithmetic(lhs, rhs);
            let bits = ctx.module.bitcast_f32(shifted);
            ctx.store_vgpr_f32(dst, bits);
            return;
        }
        vop2::AND_B32 | vop2::OR_B32 | vop2::XOR_B32 => {
            let a = ctx.module.bitcast_u32(a);
            let b_bits = ctx.module.bitcast_u32(b_value);
            let value = match op {
                vop2::AND_B32 => ctx.module.bitwise_and(a, b_bits),
                vop2::OR_B32 => ctx.module.bitwise_or(a, b_bits),
                _ => ctx.module.bitwise_xor(a, b_bits),
            };
            let bits = ctx.module.bitcast_f32(value);
            ctx.store_vgpr_f32(dst, bits);
            return;
        }
        vop2::CNDMASK_B32 => {
            let scc = ctx.module.scc_load();
            let zero = ctx.module.const_u32(0);
            let set = ctx.module.i_not_equal(scc, zero);
            let picked = ctx.module.select(ctx.module.f32_ty(), set, a, b_value);
            ctx.store_vgpr_f32(dst, picked);
            return;
        }
        vop2::MUL_I32_I24 | vop2::MUL_U32_U24 => {
            let a = ctx.module.bitcast_u32(a);
            let b_bits = ctx.module.bitcast_u32(b_value);
            let product = ctx.module.i_mul(a, b_bits);
            let bits = ctx.module.bitcast_f32(product);
            ctx.store_vgpr_f32(dst, bits);
            return;
        }
        _ => {
            ctx.note_unsupported(format!("v_vop2 {op:#04x} at dword {pc} is not translated"));
            return;
        }
    };
    ctx.store_vgpr_f32(dst, result);
}

#[allow(clippy::too_many_arguments)]
fn vop3(
    ctx: &mut Ctx,
    pc: usize,
    op: u16,
    dst: u8,
    a: Src,
    b: Src,
    c: Src,
    abs: [bool; 3],
    neg: [bool; 3],
    clamp: bool,
) {
    use decode::vop3;
    let (Some(a), Some(b), Some(c)) = (ctx.src_f32(a), ctx.src_f32(b), ctx.src_f32(c)) else {
        ctx.note_unsupported(format!(
            "v_vop3 {op:#05x} at dword {pc} has an unsupported operand"
        ));
        return;
    };
    let a = if abs[0] {
        ctx.module.ext(glsl::ABS, &[a])
    } else {
        a
    };
    let b = if abs[1] {
        ctx.module.ext(glsl::ABS, &[b])
    } else {
        b
    };
    let c = if abs[2] {
        ctx.module.ext(glsl::ABS, &[c])
    } else {
        c
    };
    let a = if neg[0] { ctx.module.f_negate(a) } else { a };
    let b = if neg[1] { ctx.module.f_negate(b) } else { b };
    let c = if neg[2] { ctx.module.f_negate(c) } else { c };

    let result = match op {
        vop3::MAD_F32 | vop3::MAD_LEGACY_F32 => {
            let product = ctx.module.f_mul(a, b);
            ctx.module.f_add(product, c)
        }
        vop3::FMA_F32 => ctx.module.ext(glsl::FMA, &[a, b, c]),
        vop3::MAD_I32_I24 | vop3::MAD_U32_U24 => {
            let a = ctx.module.bitcast_u32(a);
            let b = ctx.module.bitcast_u32(b);
            let c = ctx.module.bitcast_u32(c);
            let product = ctx.module.i_mul(a, b);
            let sum = ctx.module.i_add(product, c);
            ctx.module.bitcast_f32(sum)
        }
        vop3::MIN3_F32 => {
            let min = ctx.module.ext(glsl::F_MIN, &[a, b]);
            ctx.module.ext(glsl::F_MIN, &[min, c])
        }
        vop3::MAX3_F32 => {
            let max = ctx.module.ext(glsl::F_MAX, &[a, b]);
            ctx.module.ext(glsl::F_MAX, &[max, c])
        }
        vop3::MED3_F32 => {
            let low = ctx.module.ext(glsl::F_MIN, &[a, b]);
            let high = ctx.module.ext(glsl::F_MAX, &[a, b]);
            let middle = ctx.module.ext(glsl::F_MIN, &[high, c]);
            let upper = ctx.module.ext(glsl::F_MAX, &[low, c]);
            ctx.module.ext(glsl::F_MIN, &[middle, upper])
        }
        _ => {
            ctx.note_unsupported(format!("v_vop3 {op:#05x} at dword {pc} is not translated"));
            return;
        }
    };
    let result = if clamp {
        let zero = ctx.module.const_f32(0.0);
        let one = ctx.module.const_f32(1.0);
        ctx.module.ext(glsl::F_CLAMP, &[result, zero, one])
    } else {
        result
    };
    ctx.store_vgpr_f32(dst, result);
}

fn vopc(ctx: &mut Ctx, pc: usize, op: u8, a: Src, b: u8) {
    use decode::vopc;
    let b_value = ctx.vgpr_f32(b);
    let condition = match op {
        vopc::EQ_F32 => {
            let a = ctx.src_f32(a).unwrap_or(b_value);
            ctx.module.f_ord_equal(a, b_value)
        }
        vopc::NEQ_F32 => {
            let a = ctx.src_f32(a).unwrap_or(b_value);
            ctx.module.f_ord_not_equal(a, b_value)
        }
        vopc::LT_F32 => {
            let a = ctx.src_f32(a).unwrap_or(b_value);
            ctx.module.f_ord_less_than(a, b_value)
        }
        vopc::GT_F32 => {
            let a = ctx.src_f32(a).unwrap_or(b_value);
            ctx.module.f_ord_greater_than(a, b_value)
        }
        vopc::LE_F32 => {
            let a = ctx.src_f32(a).unwrap_or(b_value);
            ctx.module.f_ord_less_than_equal(a, b_value)
        }
        vopc::GE_F32 => {
            let a = ctx.src_f32(a).unwrap_or(b_value);
            ctx.module.f_ord_greater_than_equal(a, b_value)
        }
        vopc::EQ_I32 | vopc::EQ_U32 => {
            let a = ctx.src_u32(a).unwrap_or_else(|| ctx.module.const_u32(0));
            let b = ctx.module.bitcast_u32(b_value);
            ctx.module.i_equal(a, b)
        }
        vopc::GT_I32 => {
            let a = ctx.src_u32(a).unwrap_or_else(|| ctx.module.const_u32(0));
            let b = ctx.module.bitcast_u32(b_value);
            ctx.module.s_greater_than(a, b)
        }
        vopc::GE_I32 => {
            let a = ctx.src_u32(a).unwrap_or_else(|| ctx.module.const_u32(0));
            let b = ctx.module.bitcast_u32(b_value);
            ctx.module.s_greater_than_equal(a, b)
        }
        vopc::LT_I32 => {
            let a = ctx.src_u32(a).unwrap_or_else(|| ctx.module.const_u32(0));
            let b = ctx.module.bitcast_u32(b_value);
            ctx.module.s_less_than(a, b)
        }
        vopc::LE_I32 => {
            let a = ctx.src_u32(a).unwrap_or_else(|| ctx.module.const_u32(0));
            let b = ctx.module.bitcast_u32(b_value);
            ctx.module.s_less_than_equal(a, b)
        }
        vopc::GT_U32 => {
            let a = ctx.src_u32(a).unwrap_or_else(|| ctx.module.const_u32(0));
            let b = ctx.module.bitcast_u32(b_value);
            ctx.module.u_greater_than(a, b)
        }
        vopc::GE_U32 => {
            let a = ctx.src_u32(a).unwrap_or_else(|| ctx.module.const_u32(0));
            let b = ctx.module.bitcast_u32(b_value);
            ctx.module.u_greater_than_equal(a, b)
        }
        vopc::LT_U32 => {
            let a = ctx.src_u32(a).unwrap_or_else(|| ctx.module.const_u32(0));
            let b = ctx.module.bitcast_u32(b_value);
            ctx.module.u_less_than(a, b)
        }
        vopc::LE_U32 => {
            let a = ctx.src_u32(a).unwrap_or_else(|| ctx.module.const_u32(0));
            let b = ctx.module.bitcast_u32(b_value);
            ctx.module.u_less_than_equal(a, b)
        }
        _ => {
            ctx.note_unsupported(format!("v_vopc {op:#04x} at dword {pc} is not translated"));
            return;
        }
    };
    ctx.set_vcc(condition);
}

fn export(ctx: &mut Ctx, pc: usize, target: u8, enable: u8, src: [u8; 4]) {
    let mut parts = Vec::with_capacity(4);
    for (component, vgpr) in src.iter().enumerate() {
        let present = enable & (1 << component) != 0;
        let value = if present {
            ctx.vgpr_f32(*vgpr)
        } else if ctx.stage == Stage::Vertex && target == 0 && component == 3 {
            ctx.module.const_f32(1.0)
        } else {
            ctx.module.const_f32(0.0)
        };
        parts.push(value);
    }
    let vector = ctx.module.composite(ctx.module.v4_ty(), &parts);

    let variable = match (ctx.stage, target) {
        (Stage::Vertex, 0) => ctx.module.position(),
        (Stage::Vertex, 1..=31) => ctx.module.output(u32::from(target - 1)),
        (Stage::Fragment, 0..=7) => ctx.module.output(u32::from(target)),
        _ => {
            ctx.note_unsupported(format!(
                "export target {target} at dword {pc} is not translated"
            ));
            return;
        }
    };
    ctx.module.store_v4(variable, vector);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vop1_word(op: u8, dst: u8, src: u32) -> u32 {
        (0x3fu32 << 25) | (u32::from(op) << 9) | (u32::from(dst) << 17) | src
    }

    fn vop2_word(op: u8, dst: u8, src0: u32, vsrc1: u8) -> u32 {
        (u32::from(op) << 25) | (u32::from(dst) << 17) | (u32::from(vsrc1) << 9) | src0
    }

    fn exp_words(target: u8, enable: u8, src: [u8; 4], done: bool) -> [u32; 2] {
        let word = (0x3eu32 << 26)
            | (u32::from(target) << 4)
            | u32::from(enable)
            | if done { 1 << 11 } else { 0 };
        let next = u32::from(src[0])
            | (u32::from(src[1]) << 8)
            | (u32::from(src[2]) << 16)
            | (u32::from(src[3]) << 24);
        [word, next]
    }

    #[test]
    fn a_vertex_shader_becomes_an_attribute_pipeline() {
        let mut code = Vec::new();
        // v_mul_f32 v4, v0, 1.0
        code.push(vop2_word(decode::vop2::MUL_F32, 4, 256, 1));
        code.push(vop1_word(decode::vop1::MOV_B32, 5, 257));
        code.push(vop1_word(decode::vop1::MOV_B32, 6, 258));
        // v_mov_b32 v7, 1.0 (inline constant 242)
        code.push(vop1_word(decode::vop1::MOV_B32, 7, 242));
        let export = exp_words(0, 0xf, [4, 5, 6, 7], true);
        code.extend_from_slice(&export);
        code.push(0xBF81_0000); // s_endpgm

        let translated = translate(Stage::Vertex, &code, &[]);
        assert!(
            translated.unsupported.is_empty(),
            "{:?}",
            translated.unsupported
        );
        assert_eq!(translated.inputs, vec![0, 1, 2]);
        assert_eq!(translated.vertex_stride(), 48);
        assert!(!translated.spirv.is_empty());
        // A header, an entry point and a function are the minimum shape.
        assert_eq!(translated.spirv[0], 0x0723_0203);
    }

    #[test]
    fn a_pixel_shader_consumes_parameters() {
        // v_mov_b32 v0, v1 (parameter 0, channel 0)
        let mut code = Vec::new();
        code.push(vop1_word(decode::vop1::MOV_B32, 2, 257));
        // Only x and y are exported, so v2 and v3 are not read as inputs.
        let export = exp_words(0, 0x3, [0, 1, 2, 3], true);
        code.extend_from_slice(&export);
        code.push(0xBF81_0000);

        let inputs = [
            PsInput {
                vgpr: 0,
                param: 0,
                component: 0,
            },
            PsInput {
                vgpr: 1,
                param: 0,
                component: 1,
            },
        ];
        let translated = translate(Stage::Fragment, &code, &inputs);
        assert!(
            translated.unsupported.is_empty(),
            "{:?}",
            translated.unsupported
        );
        assert_eq!(translated.params, vec![0]);
    }

    #[test]
    fn a_branch_is_reported_not_ignored() {
        let mut code = Vec::new();
        // s_cbranch_scc1 +1
        code.push(
            (0b10u32 << 30) | (0x7fu32 << 23) | ((decode::sopp::CBRANCH_SCC1 as u32) << 16) | 1,
        );
        code.push(0xBF81_0000);
        let translated = translate(Stage::Vertex, &code, &[]);
        assert!(translated
            .unsupported
            .iter()
            .any(|message| message.contains("branches")));
    }

    #[test]
    fn constant_loads_are_planned_inside_the_budget() {
        // s_load_dwordx4 s[0:3], s[0:1], 0x00
        let word = (0b11000u32 << 27) | (2u32 << 22) | (0 << 15) | (0 << 9);
        let translated = translate(Stage::Vertex, &[word, 0, 0xBF81_0000], &[]);
        assert_eq!(translated.constants.len(), 1);
        assert_eq!(translated.constants[0].ubo_offset, VS_CONSTANTS);
        assert_eq!(translated.constants[0].load.count, 4);
    }

    #[test]
    fn a_shader_that_reads_an_unmapped_pixel_register_is_reported() {
        let code = [vop1_word(decode::vop1::MOV_B32, 2, 260), 0xBF81_0000];
        let translated = translate(Stage::Fragment, &code, &[]);
        assert!(translated
            .unsupported
            .iter()
            .any(|message| message.contains("SPI_PS_INPUT_CNTL")));
    }
}

#[cfg(test)]
mod validation_tests {
    use super::*;
    use std::process::Command;

    fn validate(words: &[u32], name: &str) -> Option<String> {
        let path = std::env::temp_dir().join(format!("pc4-{name}-{}.spv", std::process::id()));
        let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        std::fs::write(&path, &bytes).ok()?;
        let output = Command::new("spirv-val")
            .arg("--target-env")
            .arg("vulkan1.1")
            .arg(&path)
            .output()
            .ok()?;
        let _ = std::fs::remove_file(&path);
        if output.status.success() {
            Some(String::new())
        } else {
            Some(String::from_utf8_lossy(&output.stderr).into_owned())
        }
    }

    #[test]
    fn the_generated_modules_pass_the_spirv_validator() {
        let mut vs = Vec::new();
        vs.extend_from_slice(&[(0x3eu32 << 26) | 0xf | (1 << 11), 0x0302_0100, 0xBF81_0000]);
        let mut ps = Vec::new();
        for dst in 0..4u32 {
            ps.push((0x3fu32 << 25) | (u32::from(decode::vop1::MOV_B32) << 9) | (dst << 17) | 242);
        }
        ps.extend_from_slice(&[(0x3eu32 << 26) | 0xf | (1 << 11), 0x0302_0100, 0xBF81_0000]);
        let vertex = translate(Stage::Vertex, &vs, &[]);
        let pixel = translate(
            Stage::Fragment,
            &ps,
            &[PsInput {
                vgpr: 0,
                param: 0,
                component: 0,
            }],
        );

        let Some(vertex_error) = validate(&vertex.spirv, "vs") else {
            eprintln!("skipping the SPIR-V validation: spirv-val is not installed");
            return;
        };
        assert!(
            vertex_error.is_empty(),
            "the vertex module is invalid: {vertex_error}"
        );
        let pixel_error = validate(&pixel.spirv, "ps").unwrap_or_default();
        assert!(
            pixel_error.is_empty(),
            "the pixel module is invalid: {pixel_error}"
        );
    }
}
