//! Bindings to the C++ frame-scaling kernels.
//!
//! The C++ side (`cpp/perf/upscale_kernels.cpp`) holds the AVX2 hot loops; the
//! Rust side owns the model and the fallback. Both implementations follow the
//! same specification, and `upscale::tests` compares them byte for byte.
//!
//! The C++ library is always linked, because it is compiled by `build.rs`
//! anyway. Whether it is *used* depends on the CPU: without AVX2 the scalar
//! path is no faster than the Rust one, so the Rust reference stays in charge.

use std::ffi::CStr;
use std::sync::OnceLock;

/// Instruction sets the linked kernels were able to detect at runtime.
const CAP_AVX2: u32 = 1;

extern "C" {
    fn pc4_perf_caps() -> u32;
    fn pc4_perf_backend() -> *const std::os::raw::c_char;
    fn pc4_resample_h(
        src: *const u8,
        src_w: i32,
        dst_w: i32,
        indices: *const u32,
        weights: *const f32,
        max_taps: i32,
        counts: *const u32,
        out: *mut f32,
    );

    fn pc4_resample_v(
        src: *const f32,
        dst_w: i32,
        indices: *const u32,
        weights: *const f32,
        counts: *const u32,
        max_taps: i32,
        row_begin: i32,
        row_end: i32,
        out: *mut u8,
    );
    fn pc4_sharpen_row(
        prev: *const u8,
        cur: *const u8,
        next: *const u8,
        out: *mut u8,
        width: i32,
        amount: f32,
    );
}

fn caps() -> u32 {
    static CAPS: OnceLock<u32> = OnceLock::new();
    *CAPS.get_or_init(|| unsafe { pc4_perf_caps() })
}

/// True when the kernels can use AVX2 on this CPU.
pub fn available() -> bool {
    caps() & CAP_AVX2 != 0
}

/// Name of the kernel path that will run, ready for the UI and the report:
/// "C++ AVX2" or, without the features, "Rust reference".
pub fn backend_label() -> &'static str {
    static LABEL: OnceLock<String> = OnceLock::new();
    LABEL
        .get_or_init(|| unsafe {
            let ptr = pc4_perf_backend();
            if ptr.is_null() {
                "Rust reference".to_string()
            } else {
                let feature = CStr::from_ptr(ptr).to_string_lossy();
                if feature == "scalar" {
                    "Rust reference".to_string()
                } else {
                    format!("C++ {}", feature.to_ascii_uppercase())
                }
            }
        })
        .as_str()
}

/// Horizontal resampling: one RGBA8 source row into one f32 scratch row.
///
/// `src` holds `src_w * 4` bytes, `out` holds `dst_w * 4` floats and the tables
/// describe `dst_w` output columns.
///
/// # Safety
///
/// Both buffers must be valid for the sizes above, and `out` must not overlap
/// `src` or any buffer handed to a concurrent call.
// The argument list mirrors the C signature; see `resample_v`.
#[allow(clippy::too_many_arguments)]
pub unsafe fn resample_h(
    src: *const u8,
    src_w: u32,
    dst_w: u32,
    indices: &[u32],
    weights: &[f32],
    max_taps: u32,
    counts: &[u32],
    out: *mut f32,
) {
    pc4_resample_h(
        src,
        src_w as i32,
        dst_w as i32,
        indices.as_ptr(),
        weights.as_ptr(),
        max_taps as i32,
        counts.as_ptr(),
        out,
    );
}

/// Vertical resampling over the rows `row_begin..row_end`.
///
/// `out` must point at the first byte of `row_begin` and hold
/// `(row_end - row_begin) * dst_w * 4` bytes. `src` holds `dst_w * src_h * 4`
/// floats, `indices`/`weights` hold `dst_h * max_taps` entries and `counts` has
/// one entry per destination row.
///
/// # Safety
///
/// The table pointers must be valid for the sizes above, and `out` must not
/// overlap `src` or any other band handed to a concurrent call.
// The argument list mirrors the C signature; grouping it into a struct would
// only add a conversion step at the FFI boundary.
#[allow(clippy::too_many_arguments)]
pub unsafe fn resample_v(
    src: &[f32],
    dst_w: u32,
    indices: &[u32],
    weights: &[f32],
    counts: &[u32],
    max_taps: u32,
    row_begin: u32,
    row_end: u32,
    out: &mut [u8],
) {
    if out.len() < (row_end - row_begin) as usize * dst_w as usize * 4 {
        return;
    }
    pc4_resample_v(
        src.as_ptr(),
        dst_w as i32,
        indices.as_ptr(),
        weights.as_ptr(),
        counts.as_ptr(),
        max_taps as i32,
        row_begin as i32,
        row_end as i32,
        out.as_mut_ptr(),
    );
}

/// Clamped unsharp mask for a single row.
///
/// # Safety
///
/// All four pointers must reference at least `width * 4` bytes.
pub unsafe fn sharpen_row(
    prev: *const u8,
    cur: *const u8,
    next: *const u8,
    out: *mut u8,
    width: u32,
    amount: f32,
) {
    pc4_sharpen_row(prev, cur, next, out, width as i32, amount);
}
