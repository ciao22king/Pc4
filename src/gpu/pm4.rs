//! PM4 packet decoding.
//!
//! The PS4 command processor feeds the GPU a stream of PM4 packets. Type 3
//! packets are the interesting ones: a 32-bit header followed by `count + 1`
//! payload dwords, where the opcode sits in bits 8..15 and the payload length
//! minus one in bits 16..29.
//!
//! Only the packets the emulator can act on are decoded into typed values; the
//! rest come back as [`Packet::Type3`] so the register state can still be
//! shadowed.

use anyhow::{bail, Result};

/// NOP, 0x10: padding between packets.
pub const OP_NOP: u8 = 0x10;
/// DRAW_INDEX_2, 0x27: indexed draw with the indices carried in the packet.
pub const OP_DRAW_INDEX_2: u8 = 0x27;
/// DRAW_INDEX_AUTO, 0x2D: non-indexed draw.
pub const OP_DRAW_INDEX_AUTO: u8 = 0x2D;
/// INDEX_TYPE, 0x2A: width of the indices that follow.
pub const OP_INDEX_TYPE: u8 = 0x2A;
/// NUM_INSTANCES, 0x2F: instance count for the next draw.
pub const OP_NUM_INSTANCES: u8 = 0x2F;
/// EVENT_WRITE, 0x46: cache flush and end-of-frame marker.
pub const OP_EVENT_WRITE: u8 = 0x46;
/// SET_CONTEXT_REG, 0x69: writes the context register space.
pub const OP_SET_CONTEXT_REG: u8 = 0x69;
/// SET_SH_REG, 0x76: writes the shader register space, including user data.
pub const OP_SET_SH_REG: u8 = 0x76;
/// SET_UCONFIG_REG, 0x79: writes the user config register space.
pub const OP_SET_UCONFIG_REG: u8 = 0x79;

/// Index width written by [`OP_INDEX_TYPE`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndexType {
    U16,
    U32,
}

/// A draw carried by a type 3 packet.
#[derive(Debug, Clone, PartialEq)]
pub enum Draw {
    Auto {
        count: u32,
        instances: u32,
    },
    Indexed {
        /// Guest address the indices live at, when the packet does not inline
        /// them.
        address: u64,
        max_index: u32,
        indices: Vec<u32>,
        instances: u32,
    },
}

/// One decoded packet.
#[derive(Debug, Clone, PartialEq)]
pub enum Packet<'a> {
    Type3 {
        opcode: u8,
        payload: &'a [u32],
    },
    /// Filler between packets; the count is in dwords.
    Filler {
        dwords: usize,
    },
}

/// Decodes a command stream. The iterator-style API is a slice because the
/// packets borrow the caller's buffer.
pub fn decode(stream: &[u32]) -> Vec<Packet<'_>> {
    let mut packets = Vec::new();
    let mut cursor = 0usize;
    while cursor < stream.len() {
        let header = stream[cursor];
        if header == 0xFFFF_FFFF {
            break;
        }
        match (header >> 30) & 0x3 {
            3 => {
                let opcode = ((header >> 8) & 0xFF) as u8;
                let dwords = ((header >> 16) & 0x3FFF) as usize + 1;
                let start = cursor + 1;
                let end = (start + dwords).min(stream.len());
                packets.push(Packet::Type3 {
                    opcode,
                    payload: &stream[start..end],
                });
                cursor = end;
            }
            2 => {
                let dwords = ((header >> 16) & 0x3FFF) as usize;
                packets.push(Packet::Filler { dwords });
                cursor += dwords.max(1);
            }
            // Type 0 and type 1 carry no payload this emulator can use.
            _ => cursor += 1,
        }
    }
    packets
}

/// Interprets a packet as a draw, given the index width in force.
pub fn draw(packet: &Packet<'_>, index_type: IndexType, instances: u32) -> Result<Option<Draw>> {
    let Packet::Type3 { opcode, payload } = packet else {
        return Ok(None);
    };
    match *opcode {
        OP_DRAW_INDEX_AUTO => {
            let count = *payload
                .first()
                .ok_or_else(|| anyhow::anyhow!("DRAW_INDEX_AUTO without a vertex count"))?;
            Ok(Some(Draw::Auto {
                count,
                instances: instances.max(1),
            }))
        }
        OP_DRAW_INDEX_2 => {
            if payload.len() < 4 {
                bail!(
                    "DRAW_INDEX_2 carries {} dwords, at least 4 are needed",
                    payload.len()
                );
            }
            let address = payload[0] as u64 | ((payload[1] as u64) << 32);
            let max_index = payload[2];
            let index_count = payload[3];
            let inline = &payload[4..];
            let indices = if inline.is_empty() {
                // The indices live in guest memory; the backend fetches them.
                Vec::new()
            } else {
                let available = match index_type {
                    IndexType::U32 => inline.len(),
                    IndexType::U16 => inline.len() * 2,
                };
                let count = (index_count as usize).min(available);
                match index_type {
                    IndexType::U32 => inline[..count].to_vec(),
                    IndexType::U16 => inline
                        .iter()
                        .flat_map(|word| {
                            [(*word & 0xFFFF) as u16, (*word >> 16) as u16]
                        })
                        .take(count)
                        .map(u32::from)
                        .collect(),
                }
            };
            Ok(Some(Draw::Indexed {
                address,
                max_index,
                indices,
                instances: instances.max(1),
            }))
        }
        _ => Ok(None),
    }
}

/// Reads a `SET_*_REG` packet into `(base register, values)` order.
pub fn register_writes(payload: &[u32]) -> Option<(u32, &[u32])> {
    let (base, values) = payload.split_first()?;
    Some((*base, values))
}

/// Reads the `INDEX_TYPE` value. 1 selects 16-bit indices, 2 selects 32-bit.
pub fn index_type(value: u32) -> IndexType {
    if value == 1 {
        IndexType::U16
    } else {
        IndexType::U32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn type3(opcode: u8, payload: &[u32]) -> Vec<u32> {
        let mut words = vec![(3u32 << 30) | ((payload.len() as u32 - 1) << 16) | ((opcode as u32) << 8)];
        words.extend_from_slice(payload);
        words
    }

    #[test]
    fn a_stream_decodes_packet_by_packet() {
        let mut stream = type3(OP_NOP, &[0xDEAD_BEEF]);
        stream.extend(type3(OP_NUM_INSTANCES, &[3]));
        stream.extend(type3(OP_DRAW_INDEX_AUTO, &[6]));

        let packets = decode(&stream);
        assert_eq!(packets.len(), 3);
        assert_eq!(
            packets[0],
            Packet::Type3 {
                opcode: OP_NOP,
                payload: &[0xDEAD_BEEF]
            }
        );
        assert_eq!(
            packets[2],
            Packet::Type3 {
                opcode: OP_DRAW_INDEX_AUTO,
                payload: &[6]
            }
        );
    }

    #[test]
    fn an_indexed_draw_keeps_the_inline_indices() {
        let mut payload = vec![0x1000_0000, 0x0000_0000, 2, 3];
        payload.extend([0, 1, 2]);
        let stream = type3(OP_DRAW_INDEX_2, &payload);
        let packets = decode(&stream);
        let draw = draw(&packets[0], IndexType::U32, 1).unwrap().unwrap();
        assert_eq!(
            draw,
            Draw::Indexed {
                address: 0x1000_0000,
                max_index: 2,
                indices: vec![0, 1, 2],
                instances: 1
            }
        );
    }

    #[test]
    fn sixteen_bit_indices_are_unpacked_two_per_dword() {
        let mut payload = vec![0, 0, 3, 4];
        payload.extend([0x0001_0000, 0x0003_0002]);
        let stream = type3(OP_DRAW_INDEX_2, &payload);
        let packets = decode(&stream);
        let draw = draw(&packets[0], IndexType::U16, 1).unwrap().unwrap();
        let Draw::Indexed { indices, .. } = draw else {
            panic!("expected an indexed draw");
        };
        assert_eq!(indices, vec![0, 1, 2, 3]);
    }

    #[test]
    fn an_auto_draw_carries_the_vertex_count() {
        let stream = type3(OP_DRAW_INDEX_AUTO, &[36]);
        let packets = decode(&stream);
        assert_eq!(
            draw(&packets[0], IndexType::U16, 2).unwrap(),
            Some(Draw::Auto {
                count: 36,
                instances: 2
            })
        );
    }

    #[test]
    fn filler_is_skipped_and_all_ones_ends_the_stream() {
        let mut stream = vec![(2u32 << 30) | (3 << 16)];
        stream.extend([0, 0, 0]);
        stream.extend(type3(OP_NOP, &[1]));
        let packets = decode(&stream);
        assert_eq!(packets.len(), 2);
        assert_eq!(packets[0], Packet::Filler { dwords: 3 });

        let ended = decode(&[0xFFFF_FFFF, 0, 0]);
        assert!(ended.is_empty());
    }

    #[test]
    fn a_truncated_packet_stops_at_the_end_of_the_buffer() {
        let stream = [(3u32 << 30) | (7 << 16) | (0x2D << 8), 6];
        let packets = decode(&stream);
        assert_eq!(packets.len(), 1);
        assert_eq!(
            packets[0],
            Packet::Type3 {
                opcode: OP_DRAW_INDEX_AUTO,
                payload: &[6]
            }
        );
    }

    #[test]
    fn register_writes_split_the_base_from_the_values() {
        let payload = [0x2C8, 0xA, 0xB];
        assert_eq!(register_writes(&payload), Some((0x2C8, &[0xA, 0xB][..])));
    }

    #[test]
    fn index_type_reads_the_ps4_encoding() {
        assert_eq!(index_type(1), IndexType::U16);
        assert_eq!(index_type(2), IndexType::U32);
        assert_eq!(index_type(0), IndexType::U32);
    }

    #[test]
    fn a_draw_without_payload_is_an_error() {
        let packet = Packet::Type3 {
            opcode: OP_DRAW_INDEX_2,
            payload: &[0, 1],
        };
        assert!(draw(&packet, IndexType::U32, 1).is_err());
    }
}
