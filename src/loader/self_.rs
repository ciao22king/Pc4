//! Self container inspection.
//!
//! A Self is a signed wrapper around an ELF. The loader only needs one thing
//! from it: the ELF image. Two ways to find it, in order of trust:
//!
//! 1. the segment table, when the header carries one that points inside the file;
//! 2. a scan for the ELF magic, validated as a 64-bit little-endian ELF header.
//!
//! Neither touches the signature. A Self encrypted with keys we do not have has
//! no readable ELF in it, so both steps fail and the caller says so.

/// Magic of a Self, big-endian at offset 0.
pub const SELF_MAGIC: u32 = 0x4F15_3D1D;
/// Offset of the segment count field.
const SEGMENT_COUNT_OFFSET: usize = 0x18;
/// Offset of the first segment table entry.
const SEGMENT_TABLE_OFFSET: usize = 0x20;
/// Size of one segment table entry.
const SEGMENT_ENTRY_SIZE: usize = 0x20;
/// Segments beyond this count are treated as a malformed header.
const MAX_SEGMENTS: u16 = 64;

/// Returns the embedded ELF image, if the container carries a readable one.
pub fn find_inner_elf(data: &[u8]) -> Option<&[u8]> {
    if data.len() < 4 {
        return None;
    }
    if is_elf(data) {
        return Some(data);
    }

    if let Some(elf) = from_segment_table(data) {
        return Some(elf);
    }

    scan_for_elf(data)
}

fn is_elf(data: &[u8]) -> bool {
    data.len() >= 64
        && data[0..4] == [0x7f, b'E', b'L', b'F']
        // 64-bit, little-endian, current version: what a PS4 payload is.
        && data[4] == 2
        && data[5] == 1
        && data[6] == 1
}

fn read_u16(data: &[u8], offset: usize) -> Option<u16> {
    Some(u16::from_be_bytes(data.get(offset..offset + 2)?.try_into().ok()?))
}

fn read_u64(data: &[u8], offset: usize) -> Option<u64> {
    Some(u64::from_be_bytes(data.get(offset..offset + 8)?.try_into().ok()?))
}

fn from_segment_table(data: &[u8]) -> Option<&[u8]> {
    let count = read_u16(data, SEGMENT_COUNT_OFFSET)?;
    if count == 0 || count > MAX_SEGMENTS {
        return None;
    }

    for index in 0..count as usize {
        let base = SEGMENT_TABLE_OFFSET + index * SEGMENT_ENTRY_SIZE;
        let (offset, size) = (read_u64(data, base)?, read_u64(data, base + 8)?);
        if size == 0 {
            continue;
        }
        let (start, end) = (offset as usize, offset.checked_add(size)? as usize);
        if let Some(segment) = data.get(start..end) {
            if is_elf(segment) {
                return Some(segment);
            }
        }
    }

    None
}

fn scan_for_elf(data: &[u8]) -> Option<&[u8]> {
    let magic = [0x7f, b'E', b'L', b'F'];
    let mut cursor = 0;

    while let Some(found) = data[cursor..].windows(4).position(|window| window == magic) {
        let start = cursor + found;
        let candidate = &data[start..];
        if is_elf(candidate) {
            return Some(candidate);
        }
        cursor = start + 4;
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Smallest thing `is_elf` accepts: 64 bytes with a valid ELF64 header.
    fn fake_elf(marker: &[u8]) -> Vec<u8> {
        let mut elf = vec![0u8; 64];
        elf[0..4].copy_from_slice(&[0x7f, b'E', b'L', b'F']);
        elf[4] = 2;
        elf[5] = 1;
        elf[6] = 1;
        elf[16..16 + marker.len().min(48)].copy_from_slice(&marker[..marker.len().min(48)]);
        elf
    }

    fn with_segment_table(segments: &[(u64, u64)], body_offset: usize, elf: &[u8]) -> Vec<u8> {
        let mut image = vec![0u8; body_offset + elf.len()];
        image[0..4].copy_from_slice(&SELF_MAGIC.to_be_bytes());
        image[SEGMENT_COUNT_OFFSET..SEGMENT_COUNT_OFFSET + 2]
            .copy_from_slice(&(segments.len() as u16).to_be_bytes());
        for (index, (offset, size)) in segments.iter().enumerate() {
            let base = SEGMENT_TABLE_OFFSET + index * SEGMENT_ENTRY_SIZE;
            image[base..base + 8].copy_from_slice(&offset.to_be_bytes());
            image[base + 8..base + 16].copy_from_slice(&size.to_be_bytes());
        }
        image[body_offset..].copy_from_slice(elf);
        image
    }

    #[test]
    fn a_plain_elf_is_returned_as_is() {
        let elf = fake_elf(b"direct");
        assert_eq!(find_inner_elf(&elf).unwrap(), &elf[..]);
    }

    #[test]
    fn the_segment_table_is_used_when_it_points_at_the_elf() {
        let elf = fake_elf(b"segment");
        let body = 0x100;
        let image = with_segment_table(&[(0x40, 0x40), (body as u64, elf.len() as u64)], body, &elf);

        let found = find_inner_elf(&image).unwrap();
        assert_eq!(found, &elf[..]);
        assert_eq!(&found[16..16 + 7], b"segment");
    }

    #[test]
    fn a_broken_segment_table_falls_back_to_a_scan() {
        let elf = fake_elf(b"scanned");
        let body = 0x200;
        // The table claims a segment past the end of the file.
        let image = with_segment_table(&[(0x9999_0000, 0x1000)], body, &elf);

        let found = find_inner_elf(&image).unwrap();
        assert_eq!(found, &elf[..]);
        assert_eq!(&found[16..16 + 7], b"scanned");
    }

    #[test]
    fn segments_that_do_not_start_with_an_elf_are_skipped() {
        let elf = fake_elf(b"second");
        let body = 0x180;
        let mut image = with_segment_table(
            &[(0x40, 0x40), (body as u64, elf.len() as u64)],
            body,
            &elf,
        );
        // Put a decoy ELF magic in the first segment that fails validation.
        image[0x40..0x44].copy_from_slice(&[0x7f, b'E', b'L', b'F']);

        let found = find_inner_elf(&image).unwrap();
        assert_eq!(&found[16..16 + 6], b"second");
    }

    #[test]
    fn an_encrypted_container_yields_nothing() {
        let mut image = vec![0xAAu8; 0x400];
        image[0..4].copy_from_slice(&SELF_MAGIC.to_be_bytes());
        assert!(find_inner_elf(&image).is_none());
    }

    #[test]
    fn short_and_empty_inputs_are_handled() {
        assert!(find_inner_elf(&[]).is_none());
        assert!(find_inner_elf(&[0x7f]).is_none());
        assert!(find_inner_elf(&SELF_MAGIC.to_be_bytes()).is_none());
        // A truncated ELF header must not be accepted.
        let mut truncated = fake_elf(b"short");
        truncated.truncate(40);
        assert!(find_inner_elf(&truncated).is_none());
    }
}
