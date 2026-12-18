use nvstraps_external::Span;

const MEMORY: u8 = 3;
const DEVICE_SPECIFIC: u8 = 5;
const BUS_NUMBER: u8 = 6;
const MEMORY_LARGE: u8 = 7;
const LARGE_40: u16 = 0x0200;
const LARGE_48: u16 = 0x0400;
const LARGE_64: u16 = 0x0800;

/// What Windows assigned to one PCI root device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RootRanges {
    pub first_bus: u8,
    pub memory: Vec<Span>,
}

fn take<const N: usize>(bytes: &mut &[u8]) -> Result<[u8; N], String> {
    let (field, rest) = bytes
        .split_first_chunk()
        .ok_or("truncated CM_RESOURCE_LIST")?;
    *bytes = rest;
    Ok(*field)
}

/// Parses a CM_RESOURCE_LIST (the registry's REG_RESOURCE_LIST bytes).
pub fn parse_resource_list(mut bytes: &[u8]) -> Result<RootRanges, String> {
    let mut first_bus = None;
    let mut memory = Vec::new();
    let full_count = u32::from_le_bytes(take(&mut bytes)?);
    for _ in 0..full_count {
        take::<12>(&mut bytes)?; // InterfaceType, BusNumber, Version, Revision
        let count = u32::from_le_bytes(take(&mut bytes)?);
        for index in 0..count {
            let [kind, _, low, high] = take(&mut bytes)?;
            // The packed descriptor on 64-bit Windows has a 16-byte union for every type.
            let union = take::<16>(&mut bytes)?;
            let mut data = union.as_slice();
            match kind {
                BUS_NUMBER => {
                    let start = u32::from_le_bytes(take(&mut data)?);
                    let length = u32::from_le_bytes(take(&mut data)?);
                    if start > 255 || length == 0 || length > 256 - start {
                        return Err("invalid PCI bus range".into());
                    }
                    if first_bus.replace(start as u8).is_some() {
                        return Err("multiple PCI bus ranges".into());
                    }
                }
                MEMORY | MEMORY_LARGE => {
                    let start = u64::from_le_bytes(take(&mut data)?);
                    let mut length = u64::from(u32::from_le_bytes(take(&mut data)?));
                    if kind == MEMORY_LARGE {
                        let flags = u16::from_le_bytes([low, high]);
                        length <<= match flags & (LARGE_40 | LARGE_48 | LARGE_64) {
                            LARGE_40 => 8,
                            LARGE_48 => 16,
                            LARGE_64 => 32,
                            _ => return Err("invalid large memory flags".into()),
                        };
                    }
                    if length != 0 {
                        memory.push(Span::from_size(start, length).ok_or("memory range overflow")?);
                    }
                }
                DEVICE_SPECIFIC => {
                    // Only the last descriptor can have a payload after the union.
                    if index + 1 != count {
                        return Err("misplaced device-specific data".into());
                    }
                    let size = u32::from_le_bytes(take(&mut data)?) as usize;
                    bytes = bytes.get(size..).ok_or("truncated device-specific data")?;
                }
                _ => {}
            }
        }
    }
    if !bytes.is_empty() {
        return Err("trailing data in CM_RESOURCE_LIST".into());
    }
    memory.sort_by_key(|span| span.start);
    Ok(RootRanges {
        first_bus: first_bus.ok_or("missing PCI bus range")?,
        memory,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn descriptor(kind: u8, flags: u16, start: u64, length: u32) -> [u8; 20] {
        let mut bytes = [0; 20];
        bytes[0] = kind;
        bytes[1] = 3;
        bytes[2..4].copy_from_slice(&flags.to_le_bytes());
        bytes[4..12].copy_from_slice(&start.to_le_bytes());
        bytes[12..16].copy_from_slice(&length.to_le_bytes());
        bytes
    }

    fn bus(start: u32, length: u32) -> [u8; 20] {
        let mut bytes = descriptor(6, 0, start.into(), 0);
        bytes[8..12].copy_from_slice(&length.to_le_bytes());
        bytes
    }

    fn list(descriptors: &[[u8; 20]]) -> Vec<u8> {
        let mut bytes = vec![1, 0, 0, 0, 15, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 0];
        bytes.extend_from_slice(&(descriptors.len() as u32).to_le_bytes());
        bytes.extend_from_slice(descriptors.as_flattened());
        bytes
    }

    fn root_config() -> Vec<u8> {
        let mut private = descriptor(0x81, 0, 0, 0);
        private[1] = 1;
        list(&[
            bus(0, 0xff),
            private,
            descriptor(1, 0x20, 0, 0xcf8),
            descriptor(3, 0x100, 0x8000_0000, 0x4000_0000),
            descriptor(7, 0x200, 0x40_0000_0000, 0x4000_0000),
        ])
    }

    #[test]
    fn reads_pci_express_root_alloc_config() {
        assert_eq!(
            parse_resource_list(&root_config()).unwrap(),
            RootRanges {
                first_bus: 0,
                memory: vec![
                    Span {
                        start: 0x8000_0000,
                        end: 0xc000_0000
                    },
                    Span {
                        start: 0x40_0000_0000,
                        end: 0x80_0000_0000
                    },
                ],
            }
        );
    }

    #[test]
    fn scales_large_lengths_and_rejects_missing_or_conflicting_flags() {
        for (flags, shift) in [(0x0200, 8), (0x0400, 16), (0x0800, 32)] {
            let bytes = list(&[bus(1, 1), descriptor(7, flags | 4, 8, 3)]);
            assert_eq!(
                parse_resource_list(&bytes).unwrap().memory,
                [Span {
                    start: 8,
                    end: 8 + (3_u64 << shift),
                }]
            );
        }
        for flags in [0, 0x600, 0xa00, 0xc00, 0xe00] {
            assert!(parse_resource_list(&list(&[bus(0, 1), descriptor(7, flags, 8, 3)])).is_err());
        }
    }

    #[test]
    fn rejects_every_truncation_and_extra_bytes() {
        let mut bytes = root_config();
        for end in 0..bytes.len() {
            assert!(parse_resource_list(&bytes[..end]).is_err(), "length {end}");
        }
        bytes.push(0);
        assert!(parse_resource_list(&bytes).is_err());
    }

    #[test]
    fn requires_exactly_one_valid_bus_range() {
        assert!(parse_resource_list(&list(&[descriptor(3, 0, 0, 1)])).is_err());
        assert!(parse_resource_list(&list(&[bus(0, 1), bus(1, 1)])).is_err());
        for invalid in [bus(256, 1), bus(1, 0), bus(255, 2), bus(1, u32::MAX)] {
            assert!(parse_resource_list(&list(&[invalid])).is_err());
        }
    }

    #[test]
    fn rejects_overflow_even_after_valid_ranges() {
        for invalid in [
            descriptor(3, 0, u64::MAX, 1),
            descriptor(7, 0x800, 1 << 32, u32::MAX),
        ] {
            let bytes = list(&[bus(0, 1), descriptor(3, 0, 0, 1), invalid]);
            assert!(parse_resource_list(&bytes).is_err());
        }
    }

    #[test]
    fn sorts_across_full_descriptors_and_skips_empty_ranges_and_private_data() {
        let mut bytes = list(&[
            bus(128, 128),
            descriptor(3, 0, 8, 4),
            descriptor(5, 0, 4, 0),
        ]);
        bytes[0] = 2;
        bytes.extend_from_slice(&[1, 2, 3, 4]);
        bytes.extend_from_slice(&list(&[descriptor(3, 0, 1, 0), descriptor(3, 0, 2, 2)])[4..]);
        let root = parse_resource_list(&bytes).unwrap();
        assert_eq!(root.first_bus, 128);
        assert_eq!(
            root.memory,
            [Span { start: 2, end: 4 }, Span { start: 8, end: 12 }]
        );
        assert!(parse_resource_list(&list(&[bus(0, 1), descriptor(5, 0, 1, 0)])).is_err());
    }
}
