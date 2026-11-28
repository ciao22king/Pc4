// Math utilities per emulazione GPU

pub fn f16_to_f32(half: u16) -> f32 {
    let sign = ((half >> 15) & 1) as u32;
    let exp = ((half >> 10) & 0x1F) as u32;
    let mant = (half & 0x3FF) as u32;
    
    let f32_bits = match exp {
        0 => (sign << 31) | (mant << 13),
        0x1F => (sign << 31) | 0x7F800000 | (mant << 13),
        _ => (sign << 31) | ((exp + 112) << 23) | (mant << 13),
    };
    
    f32::from_bits(f32_bits)
}
