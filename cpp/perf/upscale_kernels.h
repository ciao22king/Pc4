// Frame scaling kernels shared between the C++ and Rust halves of Pc4.
//
// The Rust side owns the model: it decides the filter, builds the tap tables
// and orchestrates the passes. These kernels are the hot loops, written in C++
// with AVX2 intrinsics and a scalar fallback. Both are expected to produce
// bit-identical output to the Rust reference implementation, which the test
// suite enforces.

#ifndef PC4_UPSCALE_KERNELS_H
#define PC4_UPSCALE_KERNELS_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/// Instruction sets this build can use at runtime.
#define PC4_CAP_AVX2 1u

/// Bit mask of usable instruction set extensions.
uint32_t pc4_perf_caps(void);

/// Name of the path that will actually run: "avx2" or "scalar".
const char* pc4_perf_backend(void);

/// Horizontal resampling pass: one RGBA8 source row -> one f32 scratch row.
///
/// `indices`/`weights` are column-major tap tables of `dst_w * max_taps`
/// entries and `counts` holds the tap count of each output column. The result
/// stays in floating point: the frame is quantised once, after the vertical
/// pass, so the two halves of the scaling cannot drift apart.
void pc4_resample_h(const uint8_t* src,
                    int32_t src_w,
                    int32_t dst_w,
                    const uint32_t* indices,
                    const float* weights,
                    int32_t max_taps,
                    const uint32_t* counts,
                    float* out);

/// Vertical resampling pass: f32 scratch -> RGBA8 rows.
///
/// `indices`/`weights` are row-major tap tables of `dst_h * max_taps` entries;
/// `counts` holds the real tap count of each row. `out` points at the first
/// byte of row `row_begin`, and rows are written relative to it, so callers can
/// hand out disjoint row bands to worker threads.
void pc4_resample_v(const float* src,
                    int32_t dst_w,
                    const uint32_t* indices,
                    const float* weights,
                    const uint32_t* counts,
                    int32_t max_taps,
                    int32_t row_begin,
                    int32_t row_end,
                    uint8_t* out);

/// Clamped unsharp mask for one row.
///
/// `prev`/`cur`/`next` are the untouched source rows (read-only), `out`
/// receives the sharpened row. Neighbours outside the row are clamped to the
/// edge, matching the Rust implementation.
void pc4_sharpen_row(const uint8_t* prev,
                     const uint8_t* cur,
                     const uint8_t* next,
                     uint8_t* out,
                     int32_t width,
                     float amount);

#ifdef __cplusplus
}
#endif

#endif // PC4_UPSCALE_KERNELS_H
