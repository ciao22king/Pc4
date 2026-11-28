//! AES-CBC for container payloads.
//!
//! Self and Pkg files encrypt their payload with AES-CBC. Decryption exists
//! twice: a pure Rust reference here, and an AES-NI path in
//! `cpp/crypto/aes_cbc.cpp` reached through FFI. The reference is what runs when
//! the C++ path is missing or the CPU lacks AES-NI, and it is what the tests
//! compare against, so the two can never drift apart.

use std::sync::OnceLock;

/// AES key size in bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyBits {
    Bits128,
    Bits192,
    Bits256,
}

impl KeyBits {
    pub fn from_bytes(len: usize) -> Option<Self> {
        match len {
            16 => Some(KeyBits::Bits128),
            24 => Some(KeyBits::Bits192),
            32 => Some(KeyBits::Bits256),
            _ => None,
        }
    }

    pub fn rounds(self) -> usize {
        match self {
            KeyBits::Bits128 => 10,
            KeyBits::Bits192 => 12,
            KeyBits::Bits256 => 14,
        }
    }

    fn bits(self) -> i32 {
        match self {
            KeyBits::Bits128 => 128,
            KeyBits::Bits192 => 192,
            KeyBits::Bits256 => 256,
        }
    }
}

/// Which implementation will decrypt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    /// C++ with the AES-NI instructions.
    AesNi,
    /// C++ portable tables.
    Portable,
    /// The pure Rust reference.
    Rust,
}

impl Backend {
    pub fn detect() -> Self {
        match std::env::var("PC4_AES").as_deref() {
            Ok("rust") => return Backend::Rust,
            // Pins the C++ tables, which is how the portable kernel is tested on
            // machines that do have AES-NI.
            Ok("portable") => return Backend::Portable,
            _ => {}
        }
        // Without AES-NI the C++ tables are no faster than the Rust reference,
        // so the smaller of the two implementations gets the job.
        if native::caps() & native::CAP_NI != 0 {
            Backend::AesNi
        } else {
            Backend::Rust
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Backend::AesNi => "C++ AES-NI",
            Backend::Portable => "C++ portable",
            Backend::Rust => "Rust reference",
        }
    }

    fn uses_native(self) -> bool {
        !matches!(self, Backend::Rust)
    }
}

mod native {
    use std::ffi::CStr;
    use std::sync::OnceLock;

    pub const CAP_NI: u32 = 1;

    extern "C" {
        fn pc4_aes_caps() -> u32;
        fn pc4_aes_backend() -> *const std::os::raw::c_char;
        fn pc4_aes_cbc_decrypt(
            key: *const u8,
            key_bits: i32,
            iv: *const u8,
            src: *const u8,
            dst: *mut u8,
            len: u64,
        ) -> i32;
    }

    pub fn caps() -> u32 {
        static CAPS: OnceLock<u32> = OnceLock::new();
        *CAPS.get_or_init(|| unsafe { pc4_aes_caps() })
    }

    /// Name reported by the C++ half, for diagnostics.
    pub fn label() -> String {
        unsafe {
            let ptr = pc4_aes_backend();
            if ptr.is_null() {
                "unavailable".to_string()
            } else {
                CStr::from_ptr(ptr).to_string_lossy().into_owned()
            }
        }
    }

    /// Decrypts with the C++ kernel. Returns false when the call was rejected.
    pub fn decrypt_cbc(key: &[u8], key_bits: i32, iv: &[u8], src: &[u8], dst: &mut [u8]) -> bool {
        if iv.len() != 16 || src.len() != dst.len() || !src.len().is_multiple_of(16) {
            return false;
        }
        unsafe {
            pc4_aes_cbc_decrypt(
                key.as_ptr(),
                key_bits,
                iv.as_ptr(),
                src.as_ptr(),
                dst.as_mut_ptr(),
                src.len() as u64,
            ) == 0
        }
    }
}

/// S-boxes and multiplication tables, derived once instead of pasted in.
struct Tables {
    sbox: [u8; 256],
    inv_sbox: [u8; 256],
    mul2: [u8; 256],
    mul3: [u8; 256],
    mul9: [u8; 256],
    mul11: [u8; 256],
    mul13: [u8; 256],
    mul14: [u8; 256],
}

fn gf_mul(mut a: u8, mut b: u8) -> u8 {
    let mut result = 0u8;
    while b != 0 {
        if b & 1 != 0 {
            result ^= a;
        }
        let high = a & 0x80;
        a <<= 1;
        if high != 0 {
            a ^= 0x1b;
        }
        b >>= 1;
    }
    result
}

fn gf_inv(a: u8) -> u8 {
    if a == 0 {
        return 0;
    }
    (1..=255u8)
        .find(|candidate| gf_mul(a, *candidate) == 1)
        .expect("every non-zero byte has an inverse")
}

fn multiplication_table(multiplier: u8) -> [u8; 256] {
    let mut table = [0u8; 256];
    for (byte, slot) in table.iter_mut().enumerate() {
        *slot = gf_mul(byte as u8, multiplier);
    }
    table
}

fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(|| {
        let mut sbox = [0u8; 256];
        let mut inv_sbox = [0u8; 256];
        for (byte, slot) in sbox.iter_mut().enumerate() {
            let inverse = gf_inv(byte as u8);
            let mixed = inverse
                ^ inverse.rotate_left(1)
                ^ inverse.rotate_left(2)
                ^ inverse.rotate_left(3)
                ^ inverse.rotate_left(4)
                ^ 0x63;
            *slot = mixed;
            inv_sbox[mixed as usize] = byte as u8;
        }

        Tables {
            sbox,
            inv_sbox,
            mul2: multiplication_table(2),
            mul3: multiplication_table(3),
            mul9: multiplication_table(9),
            mul11: multiplication_table(11),
            mul13: multiplication_table(13),
            mul14: multiplication_table(14),
        }
    })
}

/// Expanded key: the encryption schedule plus the inverse-mixed one.
struct Schedule {
    enc: Vec<[u8; 16]>,
    dec: Vec<[u8; 16]>,
    rounds: usize,
}

impl Schedule {
    fn new(key: &[u8]) -> Option<Self> {
        let bits = KeyBits::from_bytes(key.len())?;
        let tables = tables();
        let rounds = bits.rounds();
        let nk = key.len() / 4;
        let total_words = 4 * (rounds + 1);

        let mut words = vec![[0u8; 4]; total_words];
        for (index, word) in words.iter_mut().enumerate().take(nk) {
            word.copy_from_slice(&key[index * 4..index * 4 + 4]);
        }

        let mut rcon = 1u8;
        for index in nk..total_words {
            let mut temp = words[index - 1];
            if index % nk == 0 {
                temp = [
                    tables.sbox[temp[1] as usize] ^ rcon,
                    tables.sbox[temp[2] as usize],
                    tables.sbox[temp[3] as usize],
                    tables.sbox[temp[0] as usize],
                ];
                rcon = gf_mul(rcon, 2);
            } else if nk > 6 && index % nk == 4 {
                for byte in &mut temp {
                    *byte = tables.sbox[*byte as usize];
                }
            }
            for slot in 0..4 {
                words[index][slot] = words[index - nk][slot] ^ temp[slot];
            }
        }

        let mut enc = vec![[0u8; 16]; rounds + 1];
        for (round, round_key) in enc.iter_mut().enumerate() {
            for column in 0..4 {
                round_key[column * 4..column * 4 + 4]
                    .copy_from_slice(&words[round * 4 + column]);
            }
        }

        let mut dec = enc.clone();
        for round in 1..rounds {
            dec[round] = inv_mix_columns(&enc[round], tables);
        }

        Some(Self { enc, dec, rounds })
    }

    fn add_round_key(&self, state: &mut [u8; 16], round: usize, key: &[[u8; 16]]) {
        for index in 0..16 {
            state[index] ^= key[round][index];
        }
    }

    fn encrypt_block(&self, block: &mut [u8; 16]) {
        let tables = tables();
        self.add_round_key(block, 0, &self.enc);

        for round in 1..self.rounds {
            for byte in block.iter_mut() {
                *byte = tables.sbox[*byte as usize];
            }
            shift_rows(block);
            mix_columns(block, tables);
            self.add_round_key(block, round, &self.enc);
        }

        for byte in block.iter_mut() {
            *byte = tables.sbox[*byte as usize];
        }
        shift_rows(block);
        self.add_round_key(block, self.rounds, &self.enc);
    }

    fn decrypt_block(&self, block: &mut [u8; 16]) {
        let tables = tables();
        self.add_round_key(block, self.rounds, &self.enc);

        for round in (1..self.rounds).rev() {
            inv_shift_rows(block);
            for byte in block.iter_mut() {
                *byte = tables.inv_sbox[*byte as usize];
            }
            // InvMixColumns applied to the state, then the pre-mixed round
            // key: InvMix(s) ^ InvMix(k) equals InvMix(s ^ k), which is what
            // the straight inverse cipher does in one step.
            *block = inv_mix_columns(block, tables);
            self.add_round_key(block, round, &self.dec);
        }

        inv_shift_rows(block);
        for byte in block.iter_mut() {
            *byte = tables.inv_sbox[*byte as usize];
        }
        self.add_round_key(block, 0, &self.enc);
    }
}

fn shift_rows(state: &mut [u8; 16]) {
    let copy = *state;
    for column in 0..4 {
        for row in 0..4 {
            state[column * 4 + row] = copy[((column + row) % 4) * 4 + row];
        }
    }
}

fn inv_shift_rows(state: &mut [u8; 16]) {
    let copy = *state;
    for column in 0..4 {
        for row in 0..4 {
            state[column * 4 + row] = copy[((column + 4 - row) % 4) * 4 + row];
        }
    }
}

fn mix_columns(state: &mut [u8; 16], tables: &Tables) {
    for column in 0..4 {
        let a = [
            state[column * 4],
            state[column * 4 + 1],
            state[column * 4 + 2],
            state[column * 4 + 3],
        ];
        state[column * 4] =
            tables.mul2[a[0] as usize] ^ tables.mul3[a[1] as usize] ^ a[2] ^ a[3];
        state[column * 4 + 1] =
            a[0] ^ tables.mul2[a[1] as usize] ^ tables.mul3[a[2] as usize] ^ a[3];
        state[column * 4 + 2] =
            a[0] ^ a[1] ^ tables.mul2[a[2] as usize] ^ tables.mul3[a[3] as usize];
        state[column * 4 + 3] =
            tables.mul3[a[0] as usize] ^ a[1] ^ a[2] ^ tables.mul2[a[3] as usize];
    }
}

fn inv_mix_columns(state: &[u8; 16], tables: &Tables) -> [u8; 16] {
    let mut out = [0u8; 16];
    for column in 0..4 {
        let a = [
            state[column * 4],
            state[column * 4 + 1],
            state[column * 4 + 2],
            state[column * 4 + 3],
        ];
        out[column * 4] = tables.mul14[a[0] as usize]
            ^ tables.mul11[a[1] as usize]
            ^ tables.mul13[a[2] as usize]
            ^ tables.mul9[a[3] as usize];
        out[column * 4 + 1] = tables.mul9[a[0] as usize]
            ^ tables.mul14[a[1] as usize]
            ^ tables.mul11[a[2] as usize]
            ^ tables.mul13[a[3] as usize];
        out[column * 4 + 2] = tables.mul13[a[0] as usize]
            ^ tables.mul9[a[1] as usize]
            ^ tables.mul14[a[2] as usize]
            ^ tables.mul11[a[3] as usize];
        out[column * 4 + 3] = tables.mul11[a[0] as usize]
            ^ tables.mul13[a[1] as usize]
            ^ tables.mul9[a[2] as usize]
            ^ tables.mul14[a[3] as usize];
    }
    out
}

/// Encrypts `data` with AES-CBC. `data` must be a positive multiple of 16.
pub fn encrypt_cbc(key: &[u8], iv: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    if iv.len() != 16 || data.is_empty() || !data.len().is_multiple_of(16) {
        return None;
    }
    let schedule = Schedule::new(key)?;
    let mut chain = [0u8; 16];
    chain.copy_from_slice(iv);
    let mut out = Vec::with_capacity(data.len());

    for chunk in data.chunks(16) {
        let mut block = [0u8; 16];
        for index in 0..16 {
            block[index] = chunk[index] ^ chain[index];
        }
        schedule.encrypt_block(&mut block);
        out.extend_from_slice(&block);
        chain = block;
    }

    Some(out)
}

/// Decrypts `data` with AES-CBC using the pure Rust reference.
pub fn decrypt_cbc_reference(key: &[u8], iv: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    if iv.len() != 16 || data.is_empty() || !data.len().is_multiple_of(16) {
        return None;
    }
    let schedule = Schedule::new(key)?;
    let mut chain = [0u8; 16];
    chain.copy_from_slice(iv);
    let mut out = Vec::with_capacity(data.len());

    for chunk in data.chunks(16) {
        let mut block = [0u8; 16];
        block.copy_from_slice(chunk);
        let cipher = block;
        schedule.decrypt_block(&mut block);
        for index in 0..16 {
            block[index] ^= chain[index];
        }
        out.extend_from_slice(&block);
        chain = cipher;
    }

    Some(out)
}

/// Decrypts `data` with AES-CBC, using the C++ path when the host allows it.
pub fn decrypt_cbc(key: &[u8], iv: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    let bits = KeyBits::from_bytes(key.len())?;
    if Backend::detect().uses_native() {
        let mut out = vec![0u8; data.len()];
        if native::decrypt_cbc(key, bits.bits(), iv, data, &mut out) {
            return Some(out);
        }
        return None;
    }
    decrypt_cbc_reference(key, iv, data)
}

/// Name of the implementation that will decrypt, for diagnostics and the GUI.
pub fn backend_label() -> &'static str {
    static LABEL: OnceLock<String> = OnceLock::new();
    LABEL
        .get_or_init(|| {
            let backend = Backend::detect();
            match backend {
                Backend::Rust => "Rust reference".to_string(),
                _ => format!("{} ({})", backend.label(), native::label()),
            }
        })
        .as_str()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(text: &str) -> Vec<u8> {
        let cleaned: String = text.split_whitespace().collect();
        (0..cleaned.len())
            .step_by(2)
            .map(|index| u8::from_str_radix(&cleaned[index..index + 2], 16).unwrap())
            .collect()
    }

    const NIST_IV: &str = "000102030405060708090a0b0c0d0e0f";
    const NIST_PLAIN: &str = "6bc1bee22e409f96e93d7e117393172a\
                              ae2d8a571e03ac9c9eb76fac45af8e51\
                              30c81c46a35ce411e5fbc1191a0a52ef\
                              f69f2445df4f9b17ad2b417be66c3710";

    #[test]
    fn sbox_matches_the_published_constants() {
        let t = tables();
        assert_eq!(t.sbox[0x00], 0x63);
        assert_eq!(t.sbox[0x01], 0x7c);
        assert_eq!(t.sbox[0x53], 0xed);
        assert_eq!(t.sbox[0xff], 0x16);
        for byte in 0u16..256 {
            let forward = t.sbox[byte as usize];
            assert_eq!(t.inv_sbox[forward as usize], byte as u8);
        }
    }

    #[test]
    fn nist_cbc_aes128_vectors() {
        let key = hex("2b7e151628aed2a6abf7158809cf4f3c");
        let plain = hex(NIST_PLAIN);
        let expected = hex("7649abac8119b246cee98e9b12e9197d\
                            5086cb9b507219ee95db113a917678b2\
                            73bed6b8e3c1743b7116e69e22229516\
                            3ff1caa1681fac09120eca307586e1a7");

        assert_eq!(encrypt_cbc(&key, &hex(NIST_IV), &plain).unwrap(), expected);
        assert_eq!(
            decrypt_cbc_reference(&key, &hex(NIST_IV), &expected).unwrap(),
            plain
        );
    }

    #[test]
    fn nist_cbc_aes192_vectors() {
        let key = hex("8e73b0f7da0e6452c810f32b809079e562f8ead2522c6b7b");
        let plain = hex(NIST_PLAIN);
        let expected = hex("4f021db243bc633d7178183a9fa071e8\
                            b4d9ada9ad7dedf4e5e738763f69145a\
                            571b242012fb7ae07fa9baac3df102e0\
                            08b0e27988598881d920a9e64f5615cd");

        assert_eq!(encrypt_cbc(&key, &hex(NIST_IV), &plain).unwrap(), expected);
        assert_eq!(
            decrypt_cbc_reference(&key, &hex(NIST_IV), &expected).unwrap(),
            plain
        );
    }

    #[test]
    fn nist_cbc_aes256_vectors() {
        let key = hex("603deb1015ca71be2b73aef0857d77811f352c073b6108d72d9810a30914dff4");
        let plain = hex(NIST_PLAIN);
        let expected = hex("f58c4c04d6e5f1ba779eabfb5f7bfbd6\
                            9cfc4e967edb808d679f777bc6702c7d\
                            39f23369a9d9bacfa530e26304231461\
                            b2eb05e2c39be9fcda6c19078c6a9d1b");

        assert_eq!(encrypt_cbc(&key, &hex(NIST_IV), &plain).unwrap(), expected);
        assert_eq!(
            decrypt_cbc_reference(&key, &hex(NIST_IV), &expected).unwrap(),
            plain
        );
    }

    #[test]
    fn a_single_zero_block_matches_fips197() {
        // FIPS-197 appendix C.1: AES-128 of the zero block with the zero key.
        let cipher = encrypt_cbc(&[0u8; 16], &[0u8; 16], &[0u8; 16]).unwrap();
        assert_eq!(cipher, hex("66e94bd4ef8a2c3b884cfa59ca342b2e"));
    }

    fn pseudo_random(len: usize, seed: u64) -> Vec<u8> {
        let mut state = seed | 1;
        (0..len)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                (state >> 24) as u8
            })
            .collect()
    }

    #[test]
    fn round_trip_for_every_key_size() {
        for key_len in [16usize, 24, 32] {
            let key = pseudo_random(key_len, 0x1234 + key_len as u64);
            let iv = pseudo_random(16, 99);
            let plain = pseudo_random(16 * 40, 7);
            let cipher = encrypt_cbc(&key, &iv, &plain).unwrap();
            assert_ne!(cipher, plain);
            assert_eq!(decrypt_cbc_reference(&key, &iv, &cipher).unwrap(), plain);
        }
    }

    #[test]
    fn native_and_reference_agree_byte_for_byte() {
        for key_len in [16usize, 24, 32] {
            let key = pseudo_random(key_len, 0xabc + key_len as u64);
            let iv = pseudo_random(16, 0x55);
            let bits = KeyBits::from_bytes(key_len).unwrap();
            for blocks in [1usize, 2, 7, 64, 257] {
                let plain = pseudo_random(16 * blocks, blocks as u64);
                let cipher = encrypt_cbc(&key, &iv, &plain).unwrap();

                let mut native_out = vec![0u8; cipher.len()];
                let ok = native::decrypt_cbc(&key, bits.bits(), &iv, &cipher, &mut native_out);
                assert!(ok, "the C++ path rejected a valid call");
                assert_eq!(
                    native_out,
                    decrypt_cbc_reference(&key, &iv, &cipher).unwrap(),
                    "key {key_len} bytes, {blocks} blocks"
                );
            }
        }
    }

    #[test]
    fn rejects_malformed_requests() {
        let key = [0u8; 16];
        assert!(encrypt_cbc(&key, &[0u8; 16], &[]).is_none());
        assert!(encrypt_cbc(&key, &[0u8; 16], &[0u8; 15]).is_none());
        assert!(encrypt_cbc(&key, &[0u8; 15], &[0u8; 16]).is_none());
        assert!(encrypt_cbc(&[0u8; 17], &[0u8; 16], &[0u8; 16]).is_none());
        assert!(decrypt_cbc(&key, &[0u8; 16], &[0u8; 33]).is_none());

        let mut out = vec![0u8; 32];
        assert!(!native::decrypt_cbc(&key, 100, &[0u8; 16], &[0u8; 16], &mut out));
        assert!(!native::decrypt_cbc(&key, 128, &[0u8; 16], &[0u8; 32], &mut out[..16]));
    }

    #[test]
    fn decrypt_cbc_dispatches_to_a_working_implementation() {
        let key = pseudo_random(16, 42);
        let iv = pseudo_random(16, 43);
        let plain = pseudo_random(16 * 9, 44);
        let cipher = encrypt_cbc(&key, &iv, &plain).unwrap();
        assert_eq!(decrypt_cbc(&key, &iv, &cipher).unwrap(), plain);
        assert!(!backend_label().is_empty());
    }
}

