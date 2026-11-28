// x86 feature detection through CPUID.
//
// __builtin_cpu_supports() is what most code uses, but it cannot be used here:
// on Apple's x86_64 toolchain it lowers to __cpu_model and __cpu_indicator_init,
// which libSystem does not export, so the link fails. CPUID works everywhere,
// and asking the operating system for the XCR0 bits is needed anyway before
// letting AVX2 instructions run.

#pragma once

#include <stdint.h>

#if defined(__x86_64__) || defined(__i386__) || defined(_M_X64) || defined(_M_IX86)
#  define PC4_CPU_X86 1
#endif

#if defined(PC4_CPU_X86)
#  if defined(_MSC_VER)
#    include <intrin.h>
#  endif
#endif

namespace pc4::cpu {

#if defined(PC4_CPU_X86)
inline void cpuid(unsigned leaf, unsigned subleaf, unsigned out[4]) {
#if defined(_MSC_VER)
    __cpuidex(reinterpret_cast<int*>(out), static_cast<int>(leaf),
              static_cast<int>(subleaf));
#elif defined(__i386__) && defined(__PIC__)
    // ebx is reserved by the PIC register on 32-bit, so it is swapped round.
    __asm__ __volatile__("xchgl %%ebx, %1\n\tcpuid\n\txchgl %%ebx, %1"
                         : "=a"(out[0]), "=r"(out[1]), "=c"(out[2]), "=d"(out[3])
                         : "a"(leaf), "c"(subleaf));
#else
    __asm__ __volatile__("cpuid"
                         : "=a"(out[0]), "=b"(out[1]), "=c"(out[2]), "=d"(out[3])
                         : "a"(leaf), "c"(subleaf));
#endif
}

inline uint64_t xcr0() {
#if defined(_MSC_VER)
    return _xgetbv(0);
#else
    uint32_t low = 0;
    uint32_t high = 0;
    __asm__ __volatile__("xgetbv" : "=a"(low), "=d"(high) : "c"(0));
    return (static_cast<uint64_t>(high) << 32) | low;
#endif
}
#endif  // PC4_CPU_X86

/// True when the CPU has AVX2 and the OS saves the vector state for it.
inline bool has_avx2() {
#if defined(PC4_CPU_X86) && !defined(_MSC_VER)
    unsigned leaf1[4] = {0, 0, 0, 0};
    cpuid(1, 0, leaf1);
    const bool osxsave = (leaf1[2] & (1u << 27)) != 0;
    const bool avx = (leaf1[2] & (1u << 28)) != 0;
    if (!osxsave || !avx) {
        return false;
    }
    // XCR0 bits 1 and 2: the OS keeps the SSE and the AVX state.
    if ((xcr0() & 0x6) != 0x6) {
        return false;
    }
    unsigned leaf7[4] = {0, 0, 0, 0};
    cpuid(7, 0, leaf7);
    return (leaf7[1] & (1u << 5)) != 0;  // AVX2
#else
    // MSVC compiles the AVX2 kernels reliably only with /arch:AVX2, which this
    // build does not set, so Windows keeps to the portable path.
    return false;
#endif
}

/// True when the CPU has AES-NI and SSE4.1, which the AES kernels rely on.
inline bool has_aes_ni() {
#if defined(PC4_CPU_X86) && !defined(_MSC_VER)
    unsigned leaf1[4] = {0, 0, 0, 0};
    cpuid(1, 0, leaf1);
    const bool aes = (leaf1[2] & (1u << 25)) != 0;
    const bool sse41 = (leaf1[2] & (1u << 19)) != 0;
    return aes && sse41;
#else
    return false;
#endif
}

}  // namespace pc4::cpu
