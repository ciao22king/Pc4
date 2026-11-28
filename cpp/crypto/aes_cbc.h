// AES-CBC decryption shared between the C++ and Rust halves of Pc4.
//
// Self and Pkg containers encrypt their payload with AES-CBC. The Rust side
// owns the container formats and the pure-Rust reference implementation; this
// file is the fast path, with a portable core and an AES-NI variant picked at
// runtime. Decrypting in place is allowed: `dst` may equal `src`.

#ifndef PC4_AES_CBC_H
#define PC4_AES_CBC_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/// Instruction sets the AES code can use at runtime.
#define PC4_AES_CAP_NI 1u

/// Bit mask of usable instruction set extensions for AES.
uint32_t pc4_aes_caps(void);

/// Path that will actually run: "aes-ni" or "portable".
const char* pc4_aes_backend(void);

/// Decrypts `len` bytes from `src` into `dst` with AES-`key_bits`-CBC.
///
/// `key_bits` must be 128, 192 or 256, `len` must be a positive multiple of 16
/// and `iv` holds 16 bytes. Returns 0 on success, -1 on bad arguments.
int32_t pc4_aes_cbc_decrypt(const uint8_t* key,
                            int32_t key_bits,
                            const uint8_t* iv,
                            const uint8_t* src,
                            uint8_t* dst,
                            uint64_t len);

#ifdef __cplusplus
}
#endif

#endif // PC4_AES_CBC_H
