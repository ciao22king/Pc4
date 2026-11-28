//! HLE libc - the slice of the C library titles link against.
//!
//! These are real implementations now: they read and write guest memory
//! through the [`HleContext`](super::HleContext) instead of returning dummy
//! addresses. Anything a title calls at start-up that is missing here will be
//! reported by the registry as unimplemented, which is visible in the log.

use tracing::debug;

use super::HleContext;

/// Largest buffer copied in one go, so a bad length cannot blow up the host.
const CHUNK: usize = 64 * 1024;

pub fn hle_malloc(ctx: &HleContext, args: &[u64]) -> u64 {
    let size = args.first().copied().unwrap_or(0);
    let ptr = ctx.malloc(size);
    debug!("malloc({}) -> {:#x}", size, ptr);
    ptr
}

/// The heap is a bump allocator, so releasing an individual block is a no-op.
pub fn hle_free(_ctx: &HleContext, args: &[u64]) -> u64 {
    debug!("free({:#x})", args.first().copied().unwrap_or(0));
    0
}

pub fn hle_memset(ctx: &HleContext, args: &[u64]) -> u64 {
    let dst = args.first().copied().unwrap_or(0);
    let value = args.get(1).copied().unwrap_or(0) as u8;
    let len = args.get(2).copied().unwrap_or(0);

    if len == 0 {
        return dst;
    }

    let chunk = vec![value; (len as usize).min(CHUNK)];
    let mut written = 0u64;
    while written < len {
        let take = ((len - written) as usize).min(chunk.len());
        if ctx
            .memory()
            .write_bytes(dst + written, &chunk[..take])
            .is_err()
        {
            return 0;
        }
        written += take as u64;
    }

    dst
}

pub fn hle_memcpy(ctx: &HleContext, args: &[u64]) -> u64 {
    let dst = args.first().copied().unwrap_or(0);
    let src = args.get(1).copied().unwrap_or(0);
    let len = args.get(2).copied().unwrap_or(0);

    if len == 0 {
        return dst;
    }

    let mut copied = 0u64;
    while copied < len {
        let take = ((len - copied) as usize).min(CHUNK);
        let data = match ctx.memory().read_bytes(src + copied, take) {
            Ok(data) => data,
            Err(_) => return 0,
        };
        if ctx
            .memory()
            .write_bytes(dst + copied, &data)
            .is_err()
        {
            return 0;
        }
        copied += take as u64;
    }

    dst
}

pub fn hle_strlen(ctx: &HleContext, args: &[u64]) -> u64 {
    let addr = args.first().copied().unwrap_or(0);
    match ctx.read_cstring(addr) {
        Ok(text) => text.len() as u64,
        Err(_) => 0,
    }
}

/// Formats a guest string and writes it to the host console.
///
/// Supported conversions: `%d`, `%i`, `%u`, `%x`, `%X`, `%s`, `%c` and `%%`.
/// A length modifier of `l` or `ll` switches the argument to 64 bits. Floating
/// point is not implemented yet, and `%f` prints literally so that the failure
/// is visible rather than silent.
pub fn hle_printf(ctx: &HleContext, args: &[u64]) -> u64 {
    let fmt = args.first().copied().unwrap_or(0);
    let text = match format_from_guest(ctx, fmt, &args[1..]) {
        Some(text) => text,
        None => return u64::MAX,
    };

    print!("{text}");
    use std::io::Write;
    let _ = std::io::stdout().flush();
    text.len() as u64
}

/// `sprintf(dst, fmt, ...)`: formats into guest memory instead of the console.
pub fn hle_sprintf(ctx: &HleContext, args: &[u64]) -> u64 {
    let dst = args.first().copied().unwrap_or(0);
    let fmt = args.get(1).copied().unwrap_or(0);

    let text = match format_from_guest(ctx, fmt, &args[2..]) {
        Some(text) => text,
        None => return 0,
    };

    let mut bytes = text.into_bytes();
    bytes.push(0);
    let written = bytes.len() as u64 - 1;
    if ctx.memory().write_bytes(dst, &bytes).is_err() {
        return 0;
    }

    written
}

fn format_from_guest(ctx: &HleContext, fmt_addr: u64, args: &[u64]) -> Option<String> {
    let format = ctx.read_cstring(fmt_addr).ok()?;
    Some(format_guest(&String::from_utf8_lossy(&format), args, |addr| {
        ctx.read_cstring(addr).ok()
    }))
}

/// Expands one printf format string. Split out so it can be tested without
/// guest memory.
pub(crate) fn format_guest(
    format: &str,
    args: &[u64],
    string_at: impl Fn(u64) -> Option<Vec<u8>>,
) -> String {
    let mut out = String::new();
    let mut next = 0usize;
    let mut chars = format.chars().peekable();

    while let Some(ch) = chars.next() {
        if ch != '%' {
            out.push(ch);
            continue;
        }

        // Length modifier, then the conversion.
        let mut wide = false;
        while let Some(modifier) = chars.peek() {
            if *modifier == 'l' || *modifier == 'z' {
                wide = true;
                chars.next();
            } else {
                break;
            }
        }

        let Some(conversion) = chars.next() else {
            out.push('%');
            break;
        };

        let argument = args.get(next).copied().unwrap_or(0);
        next += 1;

        match conversion {
            'd' | 'i' => {
                if wide {
                    out.push_str(&(argument as i64).to_string());
                } else {
                    out.push_str(&(argument as u32 as i32).to_string());
                }
            }
            'u' => {
                if wide {
                    out.push_str(&argument.to_string());
                } else {
                    out.push_str(&(argument as u32).to_string());
                }
            }
            'x' => {
                if wide {
                    out.push_str(&format!("{argument:x}"));
                } else {
                    out.push_str(&format!("{:x}", argument as u32));
                }
            }
            'X' => {
                if wide {
                    out.push_str(&format!("{argument:X}"));
                } else {
                    out.push_str(&format!("{:X}", argument as u32));
                }
            }
            'c' => out.push(argument as u8 as char),
            's' => match string_at(argument) {
                Some(bytes) => out.push_str(&String::from_utf8_lossy(&bytes)),
                None => out.push_str("(null)"),
            },
            '%' => out.push('%'),
            other => {
                out.push('%');
                out.push(other);
            }
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::MemorySystem;
    use std::sync::Arc;

    fn context() -> HleContext {
        let memory = Arc::new(MemorySystem::new(64 * 1024 * 1024).unwrap());
        HleContext::new(memory).unwrap()
    }

    #[test]
    fn memset_and_memcpy_move_real_bytes() {
        let ctx = context();
        let src = ctx.malloc(16);
        let dst = ctx.malloc(16);
        ctx.memory().write_bytes(src, b"0123456789").unwrap();

        assert_eq!(hle_memset(&ctx, &[dst, b'.' as u64, 16]), dst);
        assert_eq!(ctx.memory().read_bytes(dst, 4).unwrap(), b"....".to_vec());

        assert_eq!(hle_memcpy(&ctx, &[dst, src, 10]), dst);
        assert_eq!(ctx.memory().read_bytes(dst, 10).unwrap(), b"0123456789".to_vec());
    }

    #[test]
    fn strlen_counts_up_to_the_terminator() {
        let ctx = context();
        let text = ctx.malloc(32);
        ctx.memory().write_bytes(text, b"Pc4\0garbage").unwrap();

        assert_eq!(hle_strlen(&ctx, &[text]), 3);
        assert_eq!(hle_strlen(&ctx, &[0xdead_0000]), 0);
    }

    #[test]
    fn printf_formats_the_common_conversions() {
        let ctx = context();
        let name = ctx.malloc(16);
        ctx.memory().write_bytes(name, b"Orbis\0").unwrap();

        let formatted = format_guest(
            "%s v%d.%d build %x%%\n",
            &[name, 1, 9, 0xbeef],
            |addr| ctx.read_cstring(addr).ok(),
        );

        assert_eq!(formatted, "Orbis v1.9 build beef%\n");
    }

    #[test]
    fn printf_handles_64_bit_and_unknown_conversions() {
        let ctx = context();

        let formatted = format_guest(
            "%ld|%llu|%q",
            &[u64::MAX, 7, 0],
            |_| ctx.read_cstring(0).ok(),
        );

        assert_eq!(formatted, format!("{}|7|%q", u64::MAX as i64));
    }

    #[test]
    fn sprintf_writes_into_guest_memory() {
        let ctx = context();
        let fmt = ctx.malloc(32);
        let out = ctx.malloc(64);
        ctx.memory().write_bytes(fmt, b"score=%d\0").unwrap();

        let written = hle_sprintf(&ctx, &[out, fmt, 1234]);
        assert_eq!(written, 10);

        let text = ctx.read_cstring(out).unwrap();
        assert_eq!(text, b"score=1234");
    }
}
