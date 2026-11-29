//! A small SPIR-V builder.
//!
//! Only what the GCN translator needs: the two register files live in private
//! arrays, the shader's user data and constant buffers live in one uniform
//! buffer, and vertex/fragment interface variables are created on demand.
//!
//! The module is assembled in the order the SPIR-V spec requires (capabilities,
//! imports, memory model, entry point, decorations, globals, functions).

pub mod op {
    pub const NAME: u16 = 5;
    pub const EXT_INST_IMPORT: u16 = 11;
    pub const EXT_INST: u16 = 12;
    pub const MEMORY_MODEL: u16 = 14;
    pub const ENTRY_POINT: u16 = 15;
    pub const EXECUTION_MODE: u16 = 16;
    pub const CAPABILITY: u16 = 17;
    pub const TYPE_VOID: u16 = 19;
    pub const TYPE_BOOL: u16 = 20;
    pub const TYPE_INT: u16 = 21;
    pub const TYPE_FLOAT: u16 = 22;
    pub const TYPE_VECTOR: u16 = 23;
    pub const TYPE_ARRAY: u16 = 28;
    pub const TYPE_STRUCT: u16 = 30;
    pub const TYPE_POINTER: u16 = 32;
    pub const TYPE_FUNCTION: u16 = 33;
    pub const CONSTANT: u16 = 43;
    pub const FUNCTION: u16 = 54;
    pub const LABEL: u16 = 248;
    pub const VARIABLE: u16 = 59;
    pub const LOAD: u16 = 61;
    pub const STORE: u16 = 62;
    pub const ACCESS_CHAIN: u16 = 65;
    pub const DECORATE: u16 = 71;
    pub const MEMBER_DECORATE: u16 = 72;
    pub const RETURN: u16 = 253;
    pub const FUNCTION_END: u16 = 56;

    pub const SELECT: u16 = 169;
    pub const COMPOSITE_CONSTRUCT: u16 = 80;
    pub const COMPOSITE_EXTRACT: u16 = 81;
    pub const I_ADD: u16 = 128;
    pub const F_ADD: u16 = 129;
    pub const I_SUB: u16 = 130;
    pub const F_SUB: u16 = 131;
    pub const I_MUL: u16 = 132;
    pub const F_MUL: u16 = 133;
    pub const U_DIV: u16 = 134;
    pub const S_DIV: u16 = 135;
    pub const F_DIV: u16 = 136;
    pub const S_REM: u16 = 137;
    pub const U_MOD: u16 = 138;
    pub const BITCAST: u16 = 124;
    pub const F_NEGATE: u16 = 127;
    pub const CONVERT_F_TO_U: u16 = 109;
    pub const CONVERT_F_TO_S: u16 = 110;
    pub const CONVERT_S_TO_F: u16 = 111;
    pub const CONVERT_U_TO_F: u16 = 112;
    pub const SHIFT_RIGHT_LOGICAL: u16 = 194;
    pub const SHIFT_RIGHT_ARITHMETIC: u16 = 195;
    pub const SHIFT_LEFT_LOGICAL: u16 = 196;
    pub const BITWISE_OR: u16 = 197;
    pub const BITWISE_XOR: u16 = 198;
    pub const BITWISE_AND: u16 = 199;
    pub const NOT: u16 = 200;
    pub const BIT_COUNT: u16 = 205;

    pub const LOGICAL_AND: u16 = 166;
    pub const LOGICAL_OR: u16 = 167;
    pub const LOGICAL_NOT: u16 = 168;
    pub const I_EQUAL: u16 = 170;
    pub const I_NOT_EQUAL: u16 = 171;
    pub const U_GREATER_THAN: u16 = 172;
    pub const S_GREATER_THAN: u16 = 173;
    pub const U_GREATER_THAN_EQUAL: u16 = 174;
    pub const S_GREATER_THAN_EQUAL: u16 = 175;
    pub const U_LESS_THAN: u16 = 176;
    pub const S_LESS_THAN: u16 = 177;
    pub const U_LESS_THAN_EQUAL: u16 = 178;
    pub const S_LESS_THAN_EQUAL: u16 = 179;
    pub const F_ORD_EQUAL: u16 = 180;
    pub const F_ORD_NOT_EQUAL: u16 = 181;
    pub const F_ORD_LESS_THAN: u16 = 184;
    pub const F_ORD_GREATER_THAN: u16 = 186;
    pub const F_ORD_LESS_THAN_EQUAL: u16 = 188;
    pub const F_ORD_GREATER_THAN_EQUAL: u16 = 190;
}

pub mod decoration {
    pub const BLOCK: u32 = 2;
    pub const ARRAY_STRIDE: u32 = 6;
    pub const BUILT_IN: u32 = 11;
    pub const LOCATION: u32 = 30;
    pub const BINDING: u32 = 33;
    pub const DESCRIPTOR_SET: u32 = 34;
    pub const OFFSET: u32 = 35;
    pub const FLAT: u32 = 14;
    pub const NO_PERSPECTIVE: u32 = 13;
}

pub mod builtin {
    pub const POSITION: u32 = 0;
}

/// GLSL.std.450 extended instructions used by the translator.
pub mod glsl {
    pub const ROUND_EVEN: u32 = 2;
    pub const TRUNC: u32 = 3;
    pub const FLOOR: u32 = 8;
    pub const CEIL: u32 = 9;
    pub const FRACT: u32 = 10;
    pub const RADIANS: u32 = 11;
    pub const SIN: u32 = 13;
    pub const COS: u32 = 14;
    pub const ATAN2: u32 = 25;
    pub const POW: u32 = 26;
    pub const EXP2: u32 = 29;
    pub const LOG2: u32 = 30;
    pub const SQRT: u32 = 31;
    pub const INVERSE_SQRT: u32 = 32;
    pub const ABS: u32 = 4;
    pub const SIGN: u32 = 6;
    pub const F_MIN: u32 = 37;
    pub const F_MAX: u32 = 40;
    pub const F_CLAMP: u32 = 43;
    pub const FMA: u32 = 50;
    pub const MIX: u32 = 46;
}

pub mod storage {
    pub const UNIFORM: u32 = 2;
    pub const INPUT: u32 = 1;
    pub const OUTPUT: u32 = 3;
    pub const PRIVATE: u32 = 6;
    pub const FUNCTION: u32 = 7;
}

pub mod execution_model {
    pub const VERTEX: u32 = 0;
    pub const FRAGMENT: u32 = 4;
}

/// Dwords in the constant buffer every draw binds.
pub const UBO_DWORDS: u32 = 8192;
/// SGPRs and VGPRs the translator models.
pub const SGPR_COUNT: u32 = 128;
pub const VGPR_COUNT: u32 = 256;

/// The shader stage a module is built for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Vertex,
    Fragment,
}

/// A SPIR-V module under construction.
pub struct Module {
    stage: Stage,
    bound: u32,
    capabilities: Vec<u32>,
    imports: Vec<u32>,
    entry: Vec<u32>,
    annotations: Vec<u32>,
    globals: Vec<u32>,
    body: Vec<u32>,

    void: u32,
    bool_ty: u32,
    u32_ty: u32,
    i32_ty: u32,
    f32_ty: u32,
    v2_ty: u32,
    v3_ty: u32,
    v4_ty: u32,
    ptr_private_u32: u32,
    ptr_private_f32: u32,
    ptr_uniform_u32: u32,
    ptr_uniform_v4: u32,
    ptr_input_v4: u32,
    ptr_output_v4: u32,
    s_array: u32,
    v_array: u32,
    ptr_private_s_array: u32,
    ptr_private_v_array: u32,
    ubo: u32,
    s_var: u32,
    v_var: u32,
    scc_var: u32,
    glsl_ext: u32,
    main: u32,
    label_emitted: bool,

    constant_u32: Vec<(u32, u32)>,
    constant_i32: Vec<(i32, u32)>,
    constant_f32: Vec<(u32, u32)>,
    inputs: Vec<(u32, u32)>,
    outputs: Vec<(u32, u32)>,
    position: Option<u32>,
    /// Set when the module has to be finished with a return.
    finished: bool,
}

impl Module {
    pub fn new(stage: Stage) -> Self {
        let mut module = Self {
            stage,
            bound: 1,
            capabilities: Vec::new(),
            imports: Vec::new(),
            entry: Vec::new(),
            annotations: Vec::new(),
            globals: Vec::new(),
            body: Vec::new(),
            void: 0,
            bool_ty: 0,
            u32_ty: 0,
            i32_ty: 0,
            f32_ty: 0,
            v2_ty: 0,
            v3_ty: 0,
            v4_ty: 0,
            ptr_private_u32: 0,
            ptr_private_f32: 0,
            ptr_uniform_u32: 0,
            ptr_uniform_v4: 0,
            ptr_input_v4: 0,
            ptr_output_v4: 0,
            s_array: 0,
            v_array: 0,
            ptr_private_s_array: 0,
            ptr_private_v_array: 0,
            ubo: 0,
            s_var: 0,
            v_var: 0,
            scc_var: 0,
            glsl_ext: 0,
            main: 0,
            label_emitted: false,
            constant_u32: Vec::new(),
            constant_i32: Vec::new(),
            constant_f32: Vec::new(),
            inputs: Vec::new(),
            outputs: Vec::new(),
            position: None,
            finished: false,
        };
        module.preamble();
        module
    }

    fn id(&mut self) -> u32 {
        let id = self.bound;
        self.bound += 1;
        id
    }

    fn push(&mut self, target: &mut Vec<u32>, opcode: u16, words: &[u32]) {
        target.push(((words.len() as u32 + 1) << 16) | u32::from(opcode));
        target.extend_from_slice(words);
    }

    fn global(&mut self, opcode: u16, words: &[u32]) {
        let mut out = Vec::new();
        self.push(&mut out, opcode, words);
        self.globals.extend_from_slice(&out);
    }

    fn preamble(&mut self) {
        self.capabilities
            .push((2 << 16) | u32::from(op::CAPABILITY));
        self.capabilities.push(1); // Shader

        self.glsl_ext = self.id();
        let mut name = Vec::new();
        name.push(self.glsl_ext);
        name.extend_from_slice(&cstr_words("GLSL.std.450"));
        let mut out = Vec::new();
        self.push(&mut out, op::EXT_INST_IMPORT, &name);
        self.imports.extend_from_slice(&out);

        self.void = self.id();
        self.global(op::TYPE_VOID, &[self.void]);

        self.bool_ty = self.id();
        self.global(op::TYPE_BOOL, &[self.bool_ty]);

        self.u32_ty = self.id();
        self.global(op::TYPE_INT, &[self.u32_ty, 32, 0]);

        self.i32_ty = self.id();
        self.global(op::TYPE_INT, &[self.i32_ty, 32, 1]);

        self.f32_ty = self.id();
        self.global(op::TYPE_FLOAT, &[self.f32_ty, 32]);

        self.v2_ty = self.id();
        self.global(op::TYPE_VECTOR, &[self.v2_ty, self.f32_ty, 2]);
        self.v3_ty = self.id();
        self.global(op::TYPE_VECTOR, &[self.v3_ty, self.f32_ty, 3]);
        self.v4_ty = self.id();
        self.global(op::TYPE_VECTOR, &[self.v4_ty, self.f32_ty, 4]);

        self.ptr_private_u32 = self.id();
        self.global(
            op::TYPE_POINTER,
            &[self.ptr_private_u32, storage::PRIVATE, self.u32_ty],
        );
        self.ptr_private_f32 = self.id();
        self.global(
            op::TYPE_POINTER,
            &[self.ptr_private_f32, storage::PRIVATE, self.f32_ty],
        );
        self.ptr_input_v4 = self.id();
        self.global(
            op::TYPE_POINTER,
            &[self.ptr_input_v4, storage::INPUT, self.v4_ty],
        );
        self.ptr_output_v4 = self.id();
        self.global(
            op::TYPE_POINTER,
            &[self.ptr_output_v4, storage::OUTPUT, self.v4_ty],
        );

        let s_len = self.const_u32(SGPR_COUNT);
        self.s_array = self.id();
        self.global(op::TYPE_ARRAY, &[self.s_array, self.u32_ty, s_len]);
        let v_len = self.const_u32(VGPR_COUNT);
        self.v_array = self.id();
        self.global(op::TYPE_ARRAY, &[self.v_array, self.f32_ty, v_len]);
        self.ptr_private_s_array = self.id();
        self.global(
            op::TYPE_POINTER,
            &[self.ptr_private_s_array, storage::PRIVATE, self.s_array],
        );
        self.ptr_private_v_array = self.id();
        self.global(
            op::TYPE_POINTER,
            &[self.ptr_private_v_array, storage::PRIVATE, self.v_array],
        );

        // The uniform buffer: one array of dwords holding user data and the
        // shader's constant buffer, filled by the command processor.
        // The block is an array of `vec4`, the only layout uniform storage
        // accepts without the scalar-block extension.
        let ubo_len = self.const_u32(UBO_DWORDS / 4);
        let ubo_array = self.id();
        self.global(op::TYPE_ARRAY, &[ubo_array, self.v4_ty, ubo_len]);
        self.decorate_array(ubo_array, 16);
        let ubo_struct = self.id();
        self.global(op::TYPE_STRUCT, &[ubo_struct, ubo_array]);
        self.decorate(ubo_struct, decoration::BLOCK, None);
        self.member_decorate(ubo_struct, 0, decoration::OFFSET, 0);
        let ptr_uniform_ubo = self.id();
        self.global(
            op::TYPE_POINTER,
            &[ptr_uniform_ubo, storage::UNIFORM, ubo_struct],
        );
        self.ptr_uniform_u32 = self.id();
        self.global(
            op::TYPE_POINTER,
            &[self.ptr_uniform_u32, storage::UNIFORM, self.u32_ty],
        );
        self.ptr_uniform_v4 = self.id();
        self.global(
            op::TYPE_POINTER,
            &[self.ptr_uniform_v4, storage::UNIFORM, self.v4_ty],
        );

        self.ubo = self.id();
        self.global(op::VARIABLE, &[ptr_uniform_ubo, self.ubo, storage::UNIFORM]);
        self.decorate(self.ubo, decoration::DESCRIPTOR_SET, Some(0));
        self.decorate(self.ubo, decoration::BINDING, Some(0));

        self.main = self.id();
    }

    fn decorate(&mut self, target: u32, kind: u32, value: Option<u32>) {
        let mut words = vec![target, kind];
        if let Some(value) = value {
            words.push(value);
        }
        let mut out = Vec::new();
        self.push(&mut out, op::DECORATE, &words);
        self.annotations.extend_from_slice(&out);
    }

    fn decorate_array(&mut self, target: u32, stride: u32) {
        let mut out = Vec::new();
        self.push(
            &mut out,
            op::DECORATE,
            &[target, decoration::ARRAY_STRIDE, stride],
        );
        self.annotations.extend_from_slice(&out);
    }

    fn member_decorate(&mut self, target: u32, member: u32, kind: u32, value: u32) {
        let mut out = Vec::new();
        self.push(
            &mut out,
            op::MEMBER_DECORATE,
            &[target, member, kind, value],
        );
        self.annotations.extend_from_slice(&out);
    }

    /// Registers the private register files and opens the entry block.
    pub fn begin(&mut self) {
        let s_var = self.id();
        self.global(
            op::VARIABLE,
            &[self.ptr_private_s_array, s_var, storage::PRIVATE],
        );
        let v_var = self.id();
        self.global(
            op::VARIABLE,
            &[self.ptr_private_v_array, v_var, storage::PRIVATE],
        );
        self.s_var = s_var;
        self.v_var = v_var;
        let scc_var = self.id();
        self.global(
            op::VARIABLE,
            &[self.ptr_private_u32, scc_var, storage::PRIVATE],
        );
        self.scc_var = scc_var;

        let function_ty = self.id();
        self.global(op::TYPE_FUNCTION, &[function_ty, self.void]);

        let mut words = vec![self.void, self.main, 0];
        words.push(function_ty);
        let mut out = Vec::new();
        self.push(&mut out, op::FUNCTION, &words);
        self.body.extend_from_slice(&out);

        let label = self.id();
        let mut out = Vec::new();
        self.push(&mut out, op::LABEL, &[label]);
        self.body.extend_from_slice(&out);
        self.label_emitted = true;
    }

    /// Declares a vertex input (or fragment input) as a `vec4` at `location`.
    pub fn input(&mut self, location: u32) -> u32 {
        if let Some((_, id)) = self.inputs.iter().find(|(l, _)| *l == location) {
            return *id;
        }
        let var = self.id();
        self.global(op::VARIABLE, &[self.ptr_input_v4, var, storage::INPUT]);
        self.decorate(var, decoration::LOCATION, Some(location));
        self.inputs.push((location, var));
        var
    }

    /// Declares a vertex output (or fragment output) as a `vec4` at `location`.
    pub fn output(&mut self, location: u32) -> u32 {
        if let Some((_, id)) = self.outputs.iter().find(|(l, _)| *l == location) {
            return *id;
        }
        let var = self.id();
        self.global(op::VARIABLE, &[self.ptr_output_v4, var, storage::OUTPUT]);
        self.decorate(var, decoration::LOCATION, Some(location));
        self.outputs.push((location, var));
        var
    }

    /// Declares `gl_Position` and returns its id.
    pub fn position(&mut self) -> u32 {
        if let Some(id) = self.position {
            return id;
        }
        let var = self.id();
        self.global(op::VARIABLE, &[self.ptr_output_v4, var, storage::OUTPUT]);
        self.decorate(var, decoration::BUILT_IN, Some(builtin::POSITION));
        self.position = Some(var);
        var
    }

    pub fn is_fragment(&self) -> bool {
        self.stage == Stage::Fragment
    }

    pub fn const_u32(&mut self, value: u32) -> u32 {
        if let Some((_, id)) = self.constant_u32.iter().find(|(v, _)| *v == value) {
            return *id;
        }
        let id = self.id();
        self.global(op::CONSTANT, &[self.u32_ty, id, value]);
        self.constant_u32.push((value, id));
        id
    }

    pub fn const_i32(&mut self, value: i32) -> u32 {
        if let Some((_, id)) = self.constant_i32.iter().find(|(v, _)| *v == value) {
            return *id;
        }
        let id = self.id();
        self.global(op::CONSTANT, &[self.i32_ty, id, value as u32]);
        self.constant_i32.push((value, id));
        id
    }

    pub fn const_f32(&mut self, value: f32) -> u32 {
        let bits = value.to_bits();
        if let Some((_, id)) = self.constant_f32.iter().find(|(v, _)| *v == bits) {
            return *id;
        }
        let id = self.id();
        self.global(op::CONSTANT, &[self.f32_ty, id, bits]);
        self.constant_f32.push((bits, id));
        id
    }

    fn instr(&mut self, ty: u32, opcode: u16, words: &[u32]) -> u32 {
        let result = self.id();
        let mut all = Vec::with_capacity(words.len() + 2);
        all.push(ty);
        all.push(result);
        all.extend_from_slice(words);
        let mut out = Vec::new();
        self.push(&mut out, opcode, &all);
        self.body.extend_from_slice(&out);
        result
    }

    fn instr_void(&mut self, opcode: u16, words: &[u32]) {
        let mut out = Vec::new();
        self.push(&mut out, opcode, words);
        self.body.extend_from_slice(&out);
    }

    fn access(&mut self, base: u32, index: u32, ty: u32) -> u32 {
        self.instr(ty, op::ACCESS_CHAIN, &[base, index])
    }

    /// Loads SGPR `index` (an id of a uint value).
    pub fn s_load(&mut self, index: u32) -> u32 {
        let ptr = self.access(self.s_var, index, self.ptr_private_u32);
        self.instr(self.u32_ty, op::LOAD, &[ptr])
    }

    pub fn s_store(&mut self, index: u32, value: u32) {
        let ptr = self.access(self.s_var, index, self.ptr_private_u32);
        self.instr_void(op::STORE, &[ptr, value]);
    }

    pub fn v_load_f(&mut self, index: u32) -> u32 {
        let ptr = self.access(self.v_var, index, self.ptr_private_f32);
        self.instr(self.f32_ty, op::LOAD, &[ptr])
    }

    pub fn v_store_f(&mut self, index: u32, value: u32) {
        let ptr = self.access(self.v_var, index, self.ptr_private_f32);
        self.instr_void(op::STORE, &[ptr, value]);
    }

    pub fn scc_load(&mut self) -> u32 {
        self.instr(self.u32_ty, op::LOAD, &[self.scc_var])
    }

    pub fn scc_store(&mut self, value: u32) {
        self.instr_void(op::STORE, &[self.scc_var, value]);
    }

    /// Extracts one component of a `vec4` as a float.
    pub fn extract(&mut self, vector: u32, index: u32) -> u32 {
        let result = self.id();
        let words = vec![self.f32_ty, result, vector, index];
        let mut out = Vec::new();
        self.push(&mut out, op::COMPOSITE_EXTRACT, &words);
        self.body.extend_from_slice(&out);
        result
    }

    pub fn composite(&mut self, ty: u32, parts: &[u32]) -> u32 {
        self.instr(ty, op::COMPOSITE_CONSTRUCT, parts)
    }

    /// Reads dword `offset` of the uniform buffer.
    pub fn ubo_load(&mut self, offset: u32) -> u32 {
        let zero = self.const_u32(0);
        let index = self.const_u32(offset / 4);
        let ptr = self.instr(
            self.ptr_uniform_v4,
            op::ACCESS_CHAIN,
            &[self.ubo, zero, index],
        );
        let vector = self.instr(self.v4_ty, op::LOAD, &[ptr]);
        let value = self.extract(vector, offset % 4);
        self.bitcast_u32(value)
    }

    pub fn f32_ty(&self) -> u32 {
        self.f32_ty
    }
    pub fn u32_ty(&self) -> u32 {
        self.u32_ty
    }
    pub fn v4_ty(&self) -> u32 {
        self.v4_ty
    }
    pub fn v3_ty(&self) -> u32 {
        self.v3_ty
    }
    pub fn v2_ty(&self) -> u32 {
        self.v2_ty
    }
    pub fn bool_ty(&self) -> u32 {
        self.bool_ty
    }
    pub fn main_id(&self) -> u32 {
        self.main
    }

    pub fn bitcast_u32(&mut self, value: u32) -> u32 {
        self.instr(self.u32_ty, op::BITCAST, &[value])
    }

    pub fn bitcast_f32(&mut self, value: u32) -> u32 {
        self.instr(self.f32_ty, op::BITCAST, &[value])
    }

    pub fn f_negate(&mut self, value: u32) -> u32 {
        self.instr(self.f32_ty, op::F_NEGATE, &[value])
    }

    /// GLSL.std.450 extended instruction returning a float.
    pub fn ext(&mut self, instruction: u32, args: &[u32]) -> u32 {
        let mut words = vec![self.glsl_ext, instruction];
        words.extend_from_slice(args);
        let ty = self.f32_ty;
        self.instr(ty, op::EXT_INST, &words)
    }

    fn binary(&mut self, ty: u32, opcode: u16, a: u32, b: u32) -> u32 {
        self.instr(ty, opcode, &[a, b])
    }

    pub fn i_add(&mut self, a: u32, b: u32) -> u32 {
        let ty = self.u32_ty;
        self.binary(ty, op::I_ADD, a, b)
    }
    pub fn i_sub(&mut self, a: u32, b: u32) -> u32 {
        let ty = self.u32_ty;
        self.binary(ty, op::I_SUB, a, b)
    }
    pub fn i_mul(&mut self, a: u32, b: u32) -> u32 {
        let ty = self.u32_ty;
        self.binary(ty, op::I_MUL, a, b)
    }
    pub fn f_add(&mut self, a: u32, b: u32) -> u32 {
        let ty = self.f32_ty;
        self.binary(ty, op::F_ADD, a, b)
    }
    pub fn f_sub(&mut self, a: u32, b: u32) -> u32 {
        let ty = self.f32_ty;
        self.binary(ty, op::F_SUB, a, b)
    }
    pub fn f_mul(&mut self, a: u32, b: u32) -> u32 {
        let ty = self.f32_ty;
        self.binary(ty, op::F_MUL, a, b)
    }
    pub fn f_div(&mut self, a: u32, b: u32) -> u32 {
        let ty = self.f32_ty;
        self.binary(ty, op::F_DIV, a, b)
    }
    pub fn not(&mut self, a: u32) -> u32 {
        let ty = self.u32_ty;
        self.instr(ty, op::NOT, &[a])
    }
    pub fn shift_left(&mut self, a: u32, b: u32) -> u32 {
        let ty = self.u32_ty;
        self.binary(ty, op::SHIFT_LEFT_LOGICAL, a, b)
    }
    pub fn shift_right_logical(&mut self, a: u32, b: u32) -> u32 {
        let ty = self.u32_ty;
        self.binary(ty, op::SHIFT_RIGHT_LOGICAL, a, b)
    }
    pub fn shift_right_arithmetic(&mut self, a: u32, b: u32) -> u32 {
        let ty = self.u32_ty;
        self.binary(ty, op::SHIFT_RIGHT_ARITHMETIC, a, b)
    }
    pub fn bitwise_and(&mut self, a: u32, b: u32) -> u32 {
        let ty = self.u32_ty;
        self.binary(ty, op::BITWISE_AND, a, b)
    }
    pub fn bitwise_or(&mut self, a: u32, b: u32) -> u32 {
        let ty = self.u32_ty;
        self.binary(ty, op::BITWISE_OR, a, b)
    }
    pub fn bitwise_xor(&mut self, a: u32, b: u32) -> u32 {
        let ty = self.u32_ty;
        self.binary(ty, op::BITWISE_XOR, a, b)
    }
    pub fn i_equal(&mut self, a: u32, b: u32) -> u32 {
        let ty = self.bool_ty;
        self.binary(ty, op::I_EQUAL, a, b)
    }
    pub fn i_not_equal(&mut self, a: u32, b: u32) -> u32 {
        let ty = self.bool_ty;
        self.binary(ty, op::I_NOT_EQUAL, a, b)
    }
    pub fn s_greater_than(&mut self, a: u32, b: u32) -> u32 {
        let ty = self.bool_ty;
        self.binary(ty, op::S_GREATER_THAN, a, b)
    }
    pub fn s_greater_than_equal(&mut self, a: u32, b: u32) -> u32 {
        let ty = self.bool_ty;
        self.binary(ty, op::S_GREATER_THAN_EQUAL, a, b)
    }
    pub fn s_less_than(&mut self, a: u32, b: u32) -> u32 {
        let ty = self.bool_ty;
        self.binary(ty, op::S_LESS_THAN, a, b)
    }
    pub fn s_less_than_equal(&mut self, a: u32, b: u32) -> u32 {
        let ty = self.bool_ty;
        self.binary(ty, op::S_LESS_THAN_EQUAL, a, b)
    }
    pub fn u_greater_than(&mut self, a: u32, b: u32) -> u32 {
        let ty = self.bool_ty;
        self.binary(ty, op::U_GREATER_THAN, a, b)
    }
    pub fn u_greater_than_equal(&mut self, a: u32, b: u32) -> u32 {
        let ty = self.bool_ty;
        self.binary(ty, op::U_GREATER_THAN_EQUAL, a, b)
    }
    pub fn u_less_than(&mut self, a: u32, b: u32) -> u32 {
        let ty = self.bool_ty;
        self.binary(ty, op::U_LESS_THAN, a, b)
    }
    pub fn u_less_than_equal(&mut self, a: u32, b: u32) -> u32 {
        let ty = self.bool_ty;
        self.binary(ty, op::U_LESS_THAN_EQUAL, a, b)
    }
    pub fn f_ord_equal(&mut self, a: u32, b: u32) -> u32 {
        let ty = self.bool_ty;
        self.binary(ty, op::F_ORD_EQUAL, a, b)
    }
    pub fn f_ord_not_equal(&mut self, a: u32, b: u32) -> u32 {
        let ty = self.bool_ty;
        self.binary(ty, op::F_ORD_NOT_EQUAL, a, b)
    }
    pub fn f_ord_less_than(&mut self, a: u32, b: u32) -> u32 {
        let ty = self.bool_ty;
        self.binary(ty, op::F_ORD_LESS_THAN, a, b)
    }
    pub fn f_ord_greater_than(&mut self, a: u32, b: u32) -> u32 {
        let ty = self.bool_ty;
        self.binary(ty, op::F_ORD_GREATER_THAN, a, b)
    }
    pub fn f_ord_less_than_equal(&mut self, a: u32, b: u32) -> u32 {
        let ty = self.bool_ty;
        self.binary(ty, op::F_ORD_LESS_THAN_EQUAL, a, b)
    }
    pub fn f_ord_greater_than_equal(&mut self, a: u32, b: u32) -> u32 {
        let ty = self.bool_ty;
        self.binary(ty, op::F_ORD_GREATER_THAN_EQUAL, a, b)
    }
    pub fn convert_s_to_f(&mut self, a: u32) -> u32 {
        let ty = self.f32_ty;
        self.instr(ty, op::CONVERT_S_TO_F, &[a])
    }
    pub fn convert_u_to_f(&mut self, a: u32) -> u32 {
        let ty = self.f32_ty;
        self.instr(ty, op::CONVERT_U_TO_F, &[a])
    }
    pub fn convert_f_to_s(&mut self, a: u32) -> u32 {
        let ty = self.i32_ty;
        self.instr(ty, op::CONVERT_F_TO_S, &[a])
    }
    pub fn convert_f_to_u(&mut self, a: u32) -> u32 {
        let ty = self.u32_ty;
        self.instr(ty, op::CONVERT_F_TO_U, &[a])
    }
    pub fn load_vec4(&mut self, variable: u32) -> u32 {
        let ty = self.v4_ty;
        self.instr(ty, op::LOAD, &[variable])
    }
    pub fn store_v4(&mut self, variable: u32, value: u32) {
        self.instr_void(op::STORE, &[variable, value])
    }
    pub fn access_chain(&mut self, base: u32, index: u32, result_ty: u32) -> u32 {
        self.access(base, index, result_ty)
    }

    pub fn select(&mut self, ty: u32, condition: u32, on_true: u32, on_false: u32) -> u32 {
        self.instr(ty, op::SELECT, &[condition, on_true, on_false])
    }

    /// Emits `OpReturn`/`OpFunctionEnd`. Safe to call once.
    pub fn finish(&mut self) {
        if self.finished {
            return;
        }
        self.finished = true;
        self.instr_void(op::RETURN, &[]);
        let mut out = Vec::new();
        self.push(&mut out, op::FUNCTION_END, &[]);
        self.body.extend_from_slice(&out);
    }

    /// Serialises the module.
    pub fn build(mut self) -> Vec<u32> {
        if self.label_emitted && !self.finished {
            self.finish();
        }

        // The entry point names every interface variable the module declares.
        let model = match self.stage {
            Stage::Vertex => execution_model::VERTEX,
            Stage::Fragment => execution_model::FRAGMENT,
        };
        let mut interface: Vec<u32> = self.inputs.iter().map(|(_, id)| *id).collect();
        interface.extend(self.outputs.iter().map(|(_, id)| *id));
        if let Some(position) = self.position {
            interface.push(position);
        }

        let mut words = vec![model, self.main];
        words.extend_from_slice(&cstr_words("main"));
        words.extend_from_slice(&interface);
        let mut out = Vec::new();
        self.push(&mut out, op::ENTRY_POINT, &words);
        self.entry.extend_from_slice(&out);

        if self.stage == Stage::Fragment {
            let mut out = Vec::new();
            self.push(&mut out, op::EXECUTION_MODE, &[self.main, 7]);
            self.entry.extend_from_slice(&out);
        }

        let mut module = vec![0x0723_0203, 0x0001_0000, 0x000D_0000, self.bound, 0];
        module.extend_from_slice(&self.capabilities);
        module.extend_from_slice(&self.imports);
        module.extend_from_slice(&[
            (3 << 16) | u32::from(op::MEMORY_MODEL),
            0, // Logical
            1, // GLSL450
        ]);
        module.extend_from_slice(&self.entry);
        module.extend_from_slice(&self.annotations);
        module.extend_from_slice(&self.globals);
        module.extend_from_slice(&self.body);
        module
    }
}

/// Packs a string into SPIR-V literal words.
fn cstr_words(text: &str) -> Vec<u32> {
    let mut bytes = text.as_bytes().to_vec();
    bytes.push(0);
    while bytes.len() % 4 != 0 {
        bytes.push(0);
    }
    bytes
        .chunks(4)
        .map(|chunk| u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_minimal_vertex_module_has_a_header_and_an_entry_point() {
        let mut module = Module::new(Stage::Vertex);
        module.begin();
        module.finish();
        let words = module.build();
        assert_eq!(words[0], 0x0723_0203);
        assert!(words.len() > 20);
        // The entry point instruction must be present.
        assert!(words
            .iter()
            .any(|word| (*word & 0xFFFF) == u32::from(op::ENTRY_POINT)));
    }

    #[test]
    fn constants_are_reused() {
        let mut module = Module::new(Stage::Vertex);
        let a = module.const_u32(7);
        let b = module.const_u32(7);
        assert_eq!(a, b);
        let c = module.const_f32(1.0);
        let d = module.const_f32(1.0);
        assert_eq!(c, d);
    }

    #[test]
    fn every_instruction_has_a_legal_word_count() {
        let mut module = Module::new(Stage::Fragment);
        module.begin();
        let location = module.const_u32(0);
        let input = module.input(0);
        let zero = module.const_u32(0);
        let one = module.const_u32(1);
        let ptr = module.instr(module.ptr_input_v4, op::ACCESS_CHAIN, &[input, zero]);
        let value = module.instr(module.f32_ty, op::LOAD, &[ptr]);
        let _ = (location, one, value);
        module.finish();
        let words = module.build();
        let mut pc = 5;
        while pc < words.len() {
            let total = (words[pc] >> 16) as usize;
            assert!(total >= 1, "instruction at {pc} declares no words");
            assert!(
                pc + total <= words.len(),
                "instruction at {pc} runs past the end"
            );
            pc += total;
        }
        assert_eq!(pc, words.len(), "the module is not word aligned");
    }
}
