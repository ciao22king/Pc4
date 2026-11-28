// Hot loops for frame scaling: vertical resampling and clamped sharpening.
//
// Everything here mirrors the Rust reference in src/perf/upscale.rs operation
// for operation -- multiply, then add, clamp to 0..255, add 0.5, truncate -- so
// that both paths can be compared for bit equality in the test suite. No FMA is
// used on purpose: it would round differently from the scalar code.

#include "upscale_kernels.h"

#include <string.h>

#if defined(__x86_64__) || defined(__i386__) || defined(_M_X64) || defined(_M_IX86)
#  define PC4_X86 1
#  include <immintrin.h>
#endif

#if defined(__GNUC__) || defined(__clang__)
#  define PC4_TARGET_AVX2 __attribute__((target("avx2")))
#else
#  define PC4_TARGET_AVX2
#endif

namespace {

bool cpu_has_avx2() {
#if defined(PC4_X86) && (defined(__GNUC__) || defined(__clang__))
    __builtin_cpu_init();
    return __builtin_cpu_supports("avx2");
#else
    return false;
#endif
}

bool avx2_available() {
    static const bool available = cpu_has_avx2();
    return available;
}

inline float clamp01_255(float value) {
    if (!(value > 0.0f)) {  // also catches NaN
        return 0.0f;
    }
    return value < 255.0f ? value : 255.0f;
}

inline uint8_t round_u8(float value) {
    return static_cast<uint8_t>(value + 0.5f);
}

// --- scalar reference paths -------------------------------------------------

void resample_h_scalar(const uint8_t* src, int32_t src_w, int32_t dst_w,
                       const uint32_t* indices, const float* weights,
                       int32_t max_taps, const uint32_t* counts, float* out) {
    (void)src_w;

    for (int32_t x = 0; x < dst_w; ++x) {
        const uint32_t taps = counts[x];
        const uint32_t* idx = indices + static_cast<int64_t>(x) * max_taps;
        const float* weight = weights + static_cast<int64_t>(x) * max_taps;
        float acc[4] = {0.0f, 0.0f, 0.0f, 0.0f};

        for (uint32_t k = 0; k < taps; ++k) {
            const uint8_t* sample = src + static_cast<int64_t>(idx[k]) * 4;
            const float w = weight[k];
            for (int c = 0; c < 4; ++c) {
                acc[c] += static_cast<float>(sample[c]) * w;
            }
        }

        float* pixel = out + static_cast<int64_t>(x) * 4;
        for (int c = 0; c < 4; ++c) {
            pixel[c] = acc[c];
        }
    }
}

void resample_v_scalar(const float* src, int32_t dst_w,
                       const uint32_t* indices, const float* weights,
                       const uint32_t* counts, int32_t max_taps,
                       int32_t row_begin, int32_t row_end, uint8_t* out) {
    const int64_t stride = static_cast<int64_t>(dst_w) * 4;

    for (int32_t y = row_begin; y < row_end; ++y) {
        const uint32_t* idx = indices + static_cast<int64_t>(y) * max_taps;
        const float* weight = weights + static_cast<int64_t>(y) * max_taps;
        const uint32_t taps = counts[y];
        uint8_t* dst = out + (static_cast<int64_t>(y) - row_begin) * stride;

        for (int32_t x = 0; x < dst_w; ++x) {
            float acc[4] = {0.0f, 0.0f, 0.0f, 0.0f};
            for (uint32_t k = 0; k < taps; ++k) {
                const float* sample = src + (static_cast<int64_t>(idx[k]) * dst_w + x) * 4;
                const float w = weight[k];
                for (int c = 0; c < 4; ++c) {
                    acc[c] += sample[c] * w;
                }
            }
            uint8_t* pixel = dst + static_cast<int64_t>(x) * 4;
            for (int c = 0; c < 4; ++c) {
                pixel[c] = round_u8(clamp01_255(acc[c]));
            }
        }
    }
}

// Sharpens the pixels in [x0, x1); neighbours outside the row are clamped.
void sharpen_range_scalar(const uint8_t* prev, const uint8_t* cur, const uint8_t* next,
                          uint8_t* out, int32_t width, int32_t x0, int32_t x1,
                          float amount) {
    for (int32_t x = x0; x < x1; ++x) {
        const int32_t left = x == 0 ? 0 : x - 1;
        const int32_t right = x + 1 < width ? x + 1 : x;
        const int32_t centre = x * 4;

        for (int c = 0; c < 4; ++c) {
            const float value = static_cast<float>(cur[centre + c]);
            const float l = static_cast<float>(cur[left * 4 + c]);
            const float r = static_cast<float>(cur[right * 4 + c]);
            const float u = static_cast<float>(prev[centre + c]);
            const float d = static_cast<float>(next[centre + c]);

            const float average = (l + r + u + d) * 0.25f;
            float low = value < l ? value : l;
            low = low < r ? low : r;
            low = low < u ? low : u;
            low = low < d ? low : d;
            float high = value > l ? value : l;
            high = high > r ? high : r;
            high = high > u ? high : u;
            high = high > d ? high : d;

            float sharpened = value + amount * (value - average);
            sharpened = sharpened < low ? low : sharpened;
            sharpened = sharpened > high ? high : sharpened;

            out[centre + c] = round_u8(sharpened);
        }
    }
}

void sharpen_row_scalar(const uint8_t* prev, const uint8_t* cur, const uint8_t* next,
                        uint8_t* out, int32_t width, float amount) {
    sharpen_range_scalar(prev, cur, next, out, width, 0, width, amount);
}

#ifdef PC4_X86

// --- AVX2 paths -------------------------------------------------------------

PC4_TARGET_AVX2 inline __m256 load_u8x8_as_ps(const uint8_t* p) {
    const __m128i bytes = _mm_loadl_epi64(reinterpret_cast<const __m128i*>(p));
    return _mm256_cvtepi32_ps(_mm256_cvtepu8_epi32(bytes));
}

// Converts 32 bytes (8 RGBA pixels) into four vectors of 8 floats.
PC4_TARGET_AVX2 inline void load_rgba8(const uint8_t* p, __m256 out[4]) {
    out[0] = load_u8x8_as_ps(p);
    out[1] = load_u8x8_as_ps(p + 8);
    out[2] = load_u8x8_as_ps(p + 16);
    out[3] = load_u8x8_as_ps(p + 24);
}

// Clamp, offset and truncate four float vectors, then pack them as 8 RGBA
// pixels in memory order.
PC4_TARGET_AVX2 inline __m256i pack_rgba8(__m256 a, __m256 b, __m256 c, __m256 d) {
    const __m256 zero = _mm256_setzero_ps();
    const __m256 maxv = _mm256_set1_ps(255.0f);
    const __m256 half = _mm256_set1_ps(0.5f);

    a = _mm256_add_ps(_mm256_min_ps(_mm256_max_ps(a, zero), maxv), half);
    b = _mm256_add_ps(_mm256_min_ps(_mm256_max_ps(b, zero), maxv), half);
    c = _mm256_add_ps(_mm256_min_ps(_mm256_max_ps(c, zero), maxv), half);
    d = _mm256_add_ps(_mm256_min_ps(_mm256_max_ps(d, zero), maxv), half);

    const __m256i ia = _mm256_cvttps_epi32(a);
    const __m256i ib = _mm256_cvttps_epi32(b);
    const __m256i ic = _mm256_cvttps_epi32(c);
    const __m256i id = _mm256_cvttps_epi32(d);

    __m256i lo = _mm256_permute4x64_epi64(_mm256_packus_epi32(ia, ib), 0xD8);
    __m256i hi = _mm256_permute4x64_epi64(_mm256_packus_epi32(ic, id), 0xD8);
    return _mm256_permute4x64_epi64(_mm256_packus_epi16(lo, hi), 0xD8);
}

PC4_TARGET_AVX2 void resample_h_avx2(const uint8_t* src, int32_t src_w,
                                     int32_t dst_w, const uint32_t* indices,
                                     const float* weights, int32_t max_taps,
                                     const uint32_t* counts, float* out) {
    (void)src_w;

    for (int32_t x = 0; x < dst_w; ++x) {
        const uint32_t taps = counts[x];
        const uint32_t* idx = indices + static_cast<int64_t>(x) * max_taps;
        const float* weight = weights + static_cast<int64_t>(x) * max_taps;
        __m128 acc = _mm_setzero_ps();

        for (uint32_t k = 0; k < taps; ++k) {
            const uint8_t* sample = src + static_cast<int64_t>(idx[k]) * 4;
            // Four channels at once: widen the RGBA bytes to f32, then a
            // broadcast multiply and an add. No FMA, the reference has none.
            int32_t packed;
            memcpy(&packed, sample, sizeof(packed));
            const __m128 rgba = _mm_cvtepi32_ps(
                _mm_cvtepu8_epi32(_mm_cvtsi32_si128(packed)));
            acc = _mm_add_ps(acc, _mm_mul_ps(rgba, _mm_set1_ps(weight[k])));
        }

        _mm_storeu_ps(out + static_cast<int64_t>(x) * 4, acc);
    }
}

PC4_TARGET_AVX2 void resample_v_avx2(const float* src, int32_t dst_w,
                                     const uint32_t* indices, const float* weights,
                                     const uint32_t* counts, int32_t max_taps,
                                     int32_t row_begin, int32_t row_end, uint8_t* out) {
    const int64_t stride = static_cast<int64_t>(dst_w) * 4;

    for (int32_t y = row_begin; y < row_end; ++y) {
        const uint32_t* idx = indices + static_cast<int64_t>(y) * max_taps;
        const float* weight = weights + static_cast<int64_t>(y) * max_taps;
        const uint32_t taps = counts[y];
        uint8_t* dst = out + (static_cast<int64_t>(y) - row_begin) * stride;

        int32_t x = 0;
        for (; x + 8 <= dst_w; x += 8) {
            __m256 acc0 = _mm256_setzero_ps();
            __m256 acc1 = _mm256_setzero_ps();
            __m256 acc2 = _mm256_setzero_ps();
            __m256 acc3 = _mm256_setzero_ps();

            for (uint32_t k = 0; k < taps; ++k) {
                const float* sample =
                    src + (static_cast<int64_t>(idx[k]) * dst_w + x) * 4;
                const __m256 w = _mm256_set1_ps(weight[k]);
                acc0 = _mm256_add_ps(acc0, _mm256_mul_ps(_mm256_loadu_ps(sample), w));
                acc1 = _mm256_add_ps(acc1, _mm256_mul_ps(_mm256_loadu_ps(sample + 8), w));
                acc2 = _mm256_add_ps(acc2, _mm256_mul_ps(_mm256_loadu_ps(sample + 16), w));
                acc3 = _mm256_add_ps(acc3, _mm256_mul_ps(_mm256_loadu_ps(sample + 24), w));
            }

            _mm256_storeu_si256(reinterpret_cast<__m256i*>(dst + static_cast<int64_t>(x) * 4),
                                pack_rgba8(acc0, acc1, acc2, acc3));
        }

        // Remaining columns and the last rows of the table run scalar; the tap
        // order is the same, so the output stays identical.
        for (; x < dst_w; ++x) {
            float acc[4] = {0.0f, 0.0f, 0.0f, 0.0f};
            for (uint32_t k = 0; k < taps; ++k) {
                const float* sample =
                    src + (static_cast<int64_t>(idx[k]) * dst_w + x) * 4;
                const float w = weight[k];
                for (int c = 0; c < 4; ++c) {
                    acc[c] += sample[c] * w;
                }
            }
            uint8_t* pixel = dst + static_cast<int64_t>(x) * 4;
            for (int c = 0; c < 4; ++c) {
                pixel[c] = round_u8(clamp01_255(acc[c]));
            }
        }
    }
}

PC4_TARGET_AVX2 void sharpen_row_avx2(const uint8_t* prev, const uint8_t* cur,
                                      const uint8_t* next, uint8_t* out,
                                      int32_t width, float amount) {
    if (width < 10) {
        sharpen_row_scalar(prev, cur, next, out, width, amount);
        return;
    }

    const __m256 zero = _mm256_setzero_ps();
    const __m256 maxv = _mm256_set1_ps(255.0f);
    const __m256 half = _mm256_set1_ps(0.5f);
    const __m256 quarter = _mm256_set1_ps(0.25f);
    const __m256 gain = _mm256_set1_ps(amount);

    // Pixel 0 has no left neighbour; the scalar range handles the clamping.
    sharpen_range_scalar(prev, cur, next, out, width, 0, 1, amount);

    int32_t x = 1;
    for (; x + 8 <= width - 1; x += 8) {
        const int64_t centre = static_cast<int64_t>(x) * 4;
        __m256 value[4], left[4], right[4], up[4], down[4];
        load_rgba8(cur + centre, value);
        load_rgba8(cur + centre - 4, left);
        load_rgba8(cur + centre + 4, right);
        load_rgba8(prev + centre, up);
        load_rgba8(next + centre, down);

        __m256 result[4];
        for (int i = 0; i < 4; ++i) {
            const __m256 average = _mm256_mul_ps(
                _mm256_add_ps(_mm256_add_ps(left[i], right[i]),
                              _mm256_add_ps(up[i], down[i])),
                quarter);
            const __m256 low = _mm256_min_ps(
                _mm256_min_ps(value[i], left[i]),
                _mm256_min_ps(right[i], _mm256_min_ps(up[i], down[i])));
            const __m256 high = _mm256_max_ps(
                _mm256_max_ps(value[i], left[i]),
                _mm256_max_ps(right[i], _mm256_max_ps(up[i], down[i])));
            __m256 sharpened = _mm256_add_ps(
                value[i], _mm256_mul_ps(gain, _mm256_sub_ps(value[i], average)));
            sharpened = _mm256_max_ps(sharpened, low);
            sharpened = _mm256_min_ps(sharpened, high);
            sharpened = _mm256_max_ps(sharpened, zero);
            sharpened = _mm256_min_ps(sharpened, maxv);
            result[i] = _mm256_add_ps(sharpened, half);
        }

        const __m256i ia = _mm256_cvttps_epi32(result[0]);
        const __m256i ib = _mm256_cvttps_epi32(result[1]);
        const __m256i ic = _mm256_cvttps_epi32(result[2]);
        const __m256i id = _mm256_cvttps_epi32(result[3]);
        __m256i lo = _mm256_permute4x64_epi64(_mm256_packus_epi32(ia, ib), 0xD8);
        __m256i hi = _mm256_permute4x64_epi64(_mm256_packus_epi32(ic, id), 0xD8);
        _mm256_storeu_si256(
            reinterpret_cast<__m256i*>(out + centre),
            _mm256_permute4x64_epi64(_mm256_packus_epi16(lo, hi), 0xD8));
    }

    // Tail columns run scalar; the scalar path reads only the untouched source
    // rows, so mixing the two never feeds a sharpened pixel back in.
    if (x < width) {
        sharpen_range_scalar(prev, cur, next, out, width, x, width, amount);
    }
}

#endif // PC4_X86

} // namespace

uint32_t pc4_perf_caps(void) {
    uint32_t caps = 0;
    if (avx2_available()) {
        caps |= PC4_CAP_AVX2;
    }
    return caps;
}

const char* pc4_perf_backend(void) {
    return avx2_available() ? "avx2" : "scalar";
}

void pc4_resample_h(const uint8_t* src, int32_t src_w, int32_t dst_w,
                    const uint32_t* indices, const float* weights,
                    int32_t max_taps, const uint32_t* counts, float* out) {
    if (src == nullptr || indices == nullptr || weights == nullptr ||
        counts == nullptr || out == nullptr || src_w <= 0 || dst_w <= 0 ||
        max_taps <= 0) {
        return;
    }

#ifdef PC4_X86
    if (avx2_available()) {
        resample_h_avx2(src, src_w, dst_w, indices, weights, max_taps, counts, out);
        return;
    }
#endif

    resample_h_scalar(src, src_w, dst_w, indices, weights, max_taps, counts, out);
}

void pc4_resample_v(const float* src, int32_t dst_w,
                    const uint32_t* indices, const float* weights,
                    const uint32_t* counts, int32_t max_taps,
                    int32_t row_begin, int32_t row_end, uint8_t* out) {
    if (src == nullptr || indices == nullptr || weights == nullptr ||
        counts == nullptr || out == nullptr || dst_w <= 0 || max_taps <= 0 ||
        row_begin >= row_end) {
        return;
    }

#ifdef PC4_X86
    if (avx2_available()) {
        resample_v_avx2(src, dst_w, indices, weights, counts, max_taps,
                        row_begin, row_end, out);
        return;
    }
#endif

    resample_v_scalar(src, dst_w, indices, weights, counts, max_taps,
                      row_begin, row_end, out);
}

void pc4_sharpen_row(const uint8_t* prev, const uint8_t* cur, const uint8_t* next,
                     uint8_t* out, int32_t width, float amount) {
    if (prev == nullptr || cur == nullptr || next == nullptr || out == nullptr ||
        width <= 0) {
        return;
    }

#ifdef PC4_X86
    if (avx2_available()) {
        sharpen_row_avx2(prev, cur, next, out, width, amount);
        return;
    }
#endif

    sharpen_row_scalar(prev, cur, next, out, width, amount);
}
