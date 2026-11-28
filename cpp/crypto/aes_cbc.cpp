// AES-CBC decryption for Self and Pkg payloads.
//
// Two implementations of the same cipher: a portable table-driven one and an
// AES-NI one. Both use the equivalent inverse cipher (decryption round keys
// pre-mixed with InvMixColumns), which is what the AES-NI instruction sequence
// expects, so the two paths differ in speed only. The Rust reference in
// src/crypto/mod.rs decrypts the same bytes, and the tests compare all three.

#include "aes_cbc.h"

#include <stdlib.h>
#include <string.h>

#if defined(__x86_64__) || defined(__i386__) || defined(_M_X64) || defined(_M_IX86)
#  define PC4_X86 1
#  include <immintrin.h>
#endif

#if defined(__GNUC__) || defined(__clang__)
#  define PC4_TARGET_NI __attribute__((target("aes,sse4.1")))
#else
#  define PC4_TARGET_NI
#endif

namespace {

const uint8_t SBOX[256] = {
    0x63, 0x7c, 0x77, 0x7b, 0xf2, 0x6b, 0x6f, 0xc5, 0x30, 0x01, 0x67, 0x2b, 0xfe, 0xd7, 0xab, 0x76,
    0xca, 0x82, 0xc9, 0x7d, 0xfa, 0x59, 0x47, 0xf0, 0xad, 0xd4, 0xa2, 0xaf, 0x9c, 0xa4, 0x72, 0xc0,
    0xb7, 0xfd, 0x93, 0x26, 0x36, 0x3f, 0xf7, 0xcc, 0x34, 0xa5, 0xe5, 0xf1, 0x71, 0xd8, 0x31, 0x15,
    0x04, 0xc7, 0x23, 0xc3, 0x18, 0x96, 0x05, 0x9a, 0x07, 0x12, 0x80, 0xe2, 0xeb, 0x27, 0xb2, 0x75,
    0x09, 0x83, 0x2c, 0x1a, 0x1b, 0x6e, 0x5a, 0xa0, 0x52, 0x3b, 0xd6, 0xb3, 0x29, 0xe3, 0x2f, 0x84,
    0x53, 0xd1, 0x00, 0xed, 0x20, 0xfc, 0xb1, 0x5b, 0x6a, 0xcb, 0xbe, 0x39, 0x4a, 0x4c, 0x58, 0xcf,
    0xd0, 0xef, 0xaa, 0xfb, 0x43, 0x4d, 0x33, 0x85, 0x45, 0xf9, 0x02, 0x7f, 0x50, 0x3c, 0x9f, 0xa8,
    0x51, 0xa3, 0x40, 0x8f, 0x92, 0x9d, 0x38, 0xf5, 0xbc, 0xb6, 0xda, 0x21, 0x10, 0xff, 0xf3, 0xd2,
    0xcd, 0x0c, 0x13, 0xec, 0x5f, 0x97, 0x44, 0x17, 0xc4, 0xa7, 0x7e, 0x3d, 0x64, 0x5d, 0x19, 0x73,
    0x60, 0x81, 0x4f, 0xdc, 0x22, 0x2a, 0x90, 0x88, 0x46, 0xee, 0xb8, 0x14, 0xde, 0x5e, 0x0b, 0xdb,
    0xe0, 0x32, 0x3a, 0x0a, 0x49, 0x06, 0x24, 0x5c, 0xc2, 0xd3, 0xac, 0x62, 0x91, 0x95, 0xe4, 0x79,
    0xe7, 0xc8, 0x37, 0x6d, 0x8d, 0xd5, 0x4e, 0xa9, 0x6c, 0x56, 0xf4, 0xea, 0x65, 0x7a, 0xae, 0x08,
    0xba, 0x78, 0x25, 0x2e, 0x1c, 0xa6, 0xb4, 0xc6, 0xe8, 0xdd, 0x74, 0x1f, 0x4b, 0xbd, 0x8b, 0x8a,
    0x70, 0x3e, 0xb5, 0x66, 0x48, 0x03, 0xf6, 0x0e, 0x61, 0x35, 0x57, 0xb9, 0x86, 0xc1, 0x1d, 0x9e,
    0xe1, 0xf8, 0x98, 0x11, 0x69, 0xd9, 0x8e, 0x94, 0x9b, 0x1e, 0x87, 0xe9, 0xce, 0x55, 0x28, 0xdf,
    0x8c, 0xa1, 0x89, 0x0d, 0xbf, 0xe6, 0x42, 0x68, 0x41, 0x99, 0x2d, 0x0f, 0xb0, 0x54, 0xbb, 0x16,
};

const uint8_t INV_SBOX[256] = {
    0x52, 0x09, 0x6a, 0xd5, 0x30, 0x36, 0xa5, 0x38, 0xbf, 0x40, 0xa3, 0x9e, 0x81, 0xf3, 0xd7, 0xfb,
    0x7c, 0xe3, 0x39, 0x82, 0x9b, 0x2f, 0xff, 0x87, 0x34, 0x8e, 0x43, 0x44, 0xc4, 0xde, 0xe9, 0xcb,
    0x54, 0x7b, 0x94, 0x32, 0xa6, 0xc2, 0x23, 0x3d, 0xee, 0x4c, 0x95, 0x0b, 0x42, 0xfa, 0xc3, 0x4e,
    0x08, 0x2e, 0xa1, 0x66, 0x28, 0xd9, 0x24, 0xb2, 0x76, 0x5b, 0xa2, 0x49, 0x6d, 0x8b, 0xd1, 0x25,
    0x72, 0xf8, 0xf6, 0x64, 0x86, 0x68, 0x98, 0x16, 0xd4, 0xa4, 0x5c, 0xcc, 0x5d, 0x65, 0xb6, 0x92,
    0x6c, 0x70, 0x48, 0x50, 0xfd, 0xed, 0xb9, 0xda, 0x5e, 0x15, 0x46, 0x57, 0xa7, 0x8d, 0x9d, 0x84,
    0x90, 0xd8, 0xab, 0x00, 0x8c, 0xbc, 0xd3, 0x0a, 0xf7, 0xe4, 0x58, 0x05, 0xb8, 0xb3, 0x45, 0x06,
    0xd0, 0x2c, 0x1e, 0x8f, 0xca, 0x3f, 0x0f, 0x02, 0xc1, 0xaf, 0xbd, 0x03, 0x01, 0x13, 0x8a, 0x6b,
    0x3a, 0x91, 0x11, 0x41, 0x4f, 0x67, 0xdc, 0xea, 0x97, 0xf2, 0xcf, 0xce, 0xf0, 0xb4, 0xe6, 0x73,
    0x96, 0xac, 0x74, 0x22, 0xe7, 0xad, 0x35, 0x85, 0xe2, 0xf9, 0x37, 0xe8, 0x1c, 0x75, 0xdf, 0x6e,
    0x47, 0xf1, 0x1a, 0x71, 0x1d, 0x29, 0xc5, 0x89, 0x6f, 0xb7, 0x62, 0x0e, 0xaa, 0x18, 0xbe, 0x1b,
    0xfc, 0x56, 0x3e, 0x4b, 0xc6, 0xd2, 0x79, 0x20, 0x9a, 0xdb, 0xc0, 0xfe, 0x78, 0xcd, 0x5a, 0xf4,
    0x1f, 0xdd, 0xa8, 0x33, 0x88, 0x07, 0xc7, 0x31, 0xb1, 0x12, 0x10, 0x59, 0x27, 0x80, 0xec, 0x5f,
    0x60, 0x51, 0x7f, 0xa9, 0x19, 0xb5, 0x4a, 0x0d, 0x2d, 0xe5, 0x7a, 0x9f, 0x93, 0xc9, 0x9c, 0xef,
    0xa0, 0xe0, 0x3b, 0x4d, 0xae, 0x2a, 0xf5, 0xb0, 0xc8, 0xeb, 0xbb, 0x3c, 0x83, 0x53, 0x99, 0x61,
    0x17, 0x2b, 0x04, 0x7e, 0xba, 0x77, 0xd6, 0x26, 0xe1, 0x69, 0x14, 0x63, 0x55, 0x21, 0x0c, 0x7d,
};

/// Multiplication tables for InvMixColumns, filled on first use.
struct MulTables {
    uint8_t m9[256], m11[256], m13[256], m14[256];

    MulTables() {
        for (int i = 0; i < 256; ++i) {
            m9[i] = gf_mul(static_cast<uint8_t>(i), 9);
            m11[i] = gf_mul(static_cast<uint8_t>(i), 11);
            m13[i] = gf_mul(static_cast<uint8_t>(i), 13);
            m14[i] = gf_mul(static_cast<uint8_t>(i), 14);
        }
    }

    static uint8_t xtime(uint8_t x) {
        return static_cast<uint8_t>((x << 1) ^ ((x & 0x80) ? 0x1b : 0x00));
    }

    static uint8_t gf_mul(uint8_t a, uint8_t b) {
        uint8_t result = 0;
        while (b != 0) {
            if (b & 1) {
                result ^= a;
            }
            a = xtime(a);
            b >>= 1;
        }
        return result;
    }
};

const MulTables& mul_tables() {
    static const MulTables tables;
    return tables;
}

/// Maximum round count of AES-256 plus the initial key, 15 round keys.
constexpr int MAX_ROUND_KEYS = 15;

struct Schedule {
    uint8_t enc[MAX_ROUND_KEYS][16];
    uint8_t dec[MAX_ROUND_KEYS][16];
    int rounds;
    bool valid;
};

void expand_key(const uint8_t* key, int key_bits, Schedule& schedule) {
    const int nk = key_bits / 32;
    const int nr = nk + 6;
    const int total_words = 4 * (nr + 1);

    uint8_t w[MAX_ROUND_KEYS * 4][4] = {};
    for (int i = 0; i < nk; ++i) {
        memcpy(w[i], key + 4 * i, 4);
    }

    uint8_t rcon = 1;
    for (int i = nk; i < total_words; ++i) {
        uint8_t t[4];
        memcpy(t, w[i - 1], 4);
        if (i % nk == 0) {
            const uint8_t first = t[0];
            t[0] = static_cast<uint8_t>(SBOX[t[1]] ^ rcon);
            t[1] = SBOX[t[2]];
            t[2] = SBOX[t[3]];
            t[3] = SBOX[first];
            rcon = static_cast<uint8_t>(MulTables::xtime(rcon));
        } else if (nk > 6 && i % nk == 4) {
            for (int j = 0; j < 4; ++j) {
                t[j] = SBOX[t[j]];
            }
        }
        for (int j = 0; j < 4; ++j) {
            w[i][j] = static_cast<uint8_t>(w[i - nk][j] ^ t[j]);
        }
    }

    for (int r = 0; r <= nr; ++r) {
        for (int c = 0; c < 4; ++c) {
            memcpy(&schedule.enc[r][c * 4], w[4 * r + c], 4);
        }
    }

    // The equivalent inverse cipher wants InvMixColumns applied to the middle
    // round keys; the first and the last keep their plain form.
    const MulTables& tables = mul_tables();
    memcpy(schedule.dec[0], schedule.enc[0], 16);
    memcpy(schedule.dec[nr], schedule.enc[nr], 16);
    for (int r = 1; r < nr; ++r) {
        const uint8_t* in = schedule.enc[r];
        uint8_t* out = schedule.dec[r];
        for (int c = 0; c < 4; ++c) {
            const uint8_t a0 = in[c * 4 + 0];
            const uint8_t a1 = in[c * 4 + 1];
            const uint8_t a2 = in[c * 4 + 2];
            const uint8_t a3 = in[c * 4 + 3];
            out[c * 4 + 0] = static_cast<uint8_t>(
                tables.m14[a0] ^ tables.m11[a1] ^ tables.m13[a2] ^ tables.m9[a3]);
            out[c * 4 + 1] = static_cast<uint8_t>(
                tables.m9[a0] ^ tables.m14[a1] ^ tables.m11[a2] ^ tables.m13[a3]);
            out[c * 4 + 2] = static_cast<uint8_t>(
                tables.m13[a0] ^ tables.m9[a1] ^ tables.m14[a2] ^ tables.m11[a3]);
            out[c * 4 + 3] = static_cast<uint8_t>(
                tables.m11[a0] ^ tables.m13[a1] ^ tables.m9[a2] ^ tables.m14[a3]);
        }
    }

    schedule.rounds = nr;
    schedule.valid = true;
}

void inv_shift_rows(uint8_t s[16]) {
    // Row `row` moves right by `row` columns, the inverse of ShiftRows.
    uint8_t t[16];
    for (int c = 0; c < 4; ++c) {
        for (int row = 0; row < 4; ++row) {
            t[c * 4 + row] = s[((c + 4 - row) % 4) * 4 + row];
        }
    }
    memcpy(s, t, 16);
}

void inv_mix_columns(uint8_t s[16], const MulTables& tables) {
    for (int c = 0; c < 4; ++c) {
        const uint8_t a0 = s[c * 4 + 0];
        const uint8_t a1 = s[c * 4 + 1];
        const uint8_t a2 = s[c * 4 + 2];
        const uint8_t a3 = s[c * 4 + 3];
        s[c * 4 + 0] = static_cast<uint8_t>(
            tables.m14[a0] ^ tables.m11[a1] ^ tables.m13[a2] ^ tables.m9[a3]);
        s[c * 4 + 1] = static_cast<uint8_t>(
            tables.m9[a0] ^ tables.m14[a1] ^ tables.m11[a2] ^ tables.m13[a3]);
        s[c * 4 + 2] = static_cast<uint8_t>(
            tables.m13[a0] ^ tables.m9[a1] ^ tables.m14[a2] ^ tables.m11[a3]);
        s[c * 4 + 3] = static_cast<uint8_t>(
            tables.m11[a0] ^ tables.m13[a1] ^ tables.m9[a2] ^ tables.m14[a3]);
    }
}

void decrypt_block_portable(const Schedule& schedule, const MulTables& tables,
                           const uint8_t in[16], uint8_t out[16]) {
    uint8_t s[16];
    memcpy(s, in, 16);

    for (int i = 0; i < 16; ++i) {
        s[i] ^= schedule.enc[schedule.rounds][i];
    }

    for (int round = schedule.rounds - 1; round >= 1; --round) {
        inv_shift_rows(s);
        for (int i = 0; i < 16; ++i) {
            s[i] = INV_SBOX[s[i]];
        }
        // InvMixColumns on the state, then the pre-mixed key, so that
        // InvMix(s) ^ InvMix(k) == InvMix(s ^ k).
        inv_mix_columns(s, tables);
        for (int i = 0; i < 16; ++i) {
            s[i] ^= schedule.dec[round][i];
        }
    }

    inv_shift_rows(s);
    for (int i = 0; i < 16; ++i) {
        s[i] = INV_SBOX[s[i]];
    }
    for (int i = 0; i < 16; ++i) {
        s[i] ^= schedule.enc[0][i];
    }

    memcpy(out, s, 16);
}

void cbc_decrypt_portable(const Schedule& schedule, const uint8_t iv[16],
                          const uint8_t* src, uint8_t* dst, uint64_t len) {
    const MulTables& tables = mul_tables();
    uint8_t chain[16];
    memcpy(chain, iv, 16);

    for (uint64_t offset = 0; offset < len; offset += 16) {
        uint8_t cipher[16];
        uint8_t plain[16];
        memcpy(cipher, src + offset, 16);
        decrypt_block_portable(schedule, tables, cipher, plain);
        for (int i = 0; i < 16; ++i) {
            dst[offset + i] = static_cast<uint8_t>(plain[i] ^ chain[i]);
        }
        memcpy(chain, cipher, 16);
    }
}

#if defined(PC4_X86) && (defined(__GNUC__) || defined(__clang__))

bool cpu_has_aes() {
    __builtin_cpu_init();
    return __builtin_cpu_supports("aes") && __builtin_cpu_supports("sse4.1");
}

bool aes_ni_available() {
    // PC4_AES=portable pins the table-driven path, so both implementations can
    // be exercised and compared on machines that have AES-NI.
    static const bool available = [] {
        if (const char* mode = getenv("PC4_AES")) {
            if (strcmp(mode, "portable") == 0 || strcmp(mode, "rust") == 0) {
                return false;
            }
        }
        return cpu_has_aes();
    }();
    return available;
}

PC4_TARGET_NI void cbc_decrypt_ni(const Schedule& schedule, const uint8_t iv[16],
                                  const uint8_t* src, uint8_t* dst, uint64_t len) {
    __m128i chain = _mm_loadu_si128(reinterpret_cast<const __m128i*>(iv));
    const __m128i last_key =
        _mm_loadu_si128(reinterpret_cast<const __m128i*>(schedule.enc[schedule.rounds]));
    const __m128i first_key =
        _mm_loadu_si128(reinterpret_cast<const __m128i*>(schedule.enc[0]));

    for (uint64_t offset = 0; offset < len; offset += 16) {
        __m128i block = _mm_loadu_si128(reinterpret_cast<const __m128i*>(src + offset));
        const __m128i cipher = block;
        block = _mm_xor_si128(block, last_key);
        for (int round = schedule.rounds - 1; round >= 1; --round) {
            block = _mm_aesdec_si128(
                block, _mm_loadu_si128(reinterpret_cast<const __m128i*>(schedule.dec[round])));
        }
        block = _mm_aesdeclast_si128(block, first_key);
        block = _mm_xor_si128(block, chain);
        _mm_storeu_si128(reinterpret_cast<__m128i*>(dst + offset), block);
        chain = cipher;
    }
}

#else

bool aes_ni_available() {
    return false;
}

#endif // PC4_X86

} // namespace

uint32_t pc4_aes_caps(void) {
    return aes_ni_available() ? PC4_AES_CAP_NI : 0u;
}

const char* pc4_aes_backend(void) {
    return aes_ni_available() ? "aes-ni" : "portable";
}

int32_t pc4_aes_cbc_decrypt(const uint8_t* key, int32_t key_bits, const uint8_t* iv,
                            const uint8_t* src, uint8_t* dst, uint64_t len) {
    if (key == nullptr || iv == nullptr || src == nullptr || dst == nullptr) {
        return -1;
    }
    if (key_bits != 128 && key_bits != 192 && key_bits != 256) {
        return -1;
    }
    if (len == 0 || len % 16 != 0) {
        return -1;
    }

    Schedule schedule = {};
    expand_key(key, key_bits, schedule);
    if (!schedule.valid) {
        return -1;
    }

#if defined(PC4_X86) && (defined(__GNUC__) || defined(__clang__))
    if (aes_ni_available()) {
        cbc_decrypt_ni(schedule, iv, src, dst, len);
        return 0;
    }
#endif

    cbc_decrypt_portable(schedule, iv, src, dst, len);
    return 0;
}
