//! Resource descriptors as `EFI_PCI_IO_PROTOCOL.GetBarAttributes()` returns them.
//!
//! The UEFI specification promises ACPI resource descriptors closed by an End Tag and nothing
//! more exact. EDK II answers with one QWORD Address Space descriptor; firmware of other vendors
//! does not always (issue #88), so the reader walks the list and does not expect one fixed layout.

/// The address range one BAR decodes, as the firmware describes it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BarRange {
    pub memory: bool,
    pub base: u64,
    pub len: u64,
}

/// Whether `tag` opens an End Tag, the small descriptor that closes every list.
pub fn is_end_tag(tag: u8) -> bool {
    tag & 0xf8 == 0x78
}

/// Bytes the descriptor opened by `tag` occupies. `large_len` is the 16-bit length field that
/// follows the tag of a large descriptor; a small descriptor has none and ignores it.
pub fn descriptor_len(tag: u8, large_len: u16) -> usize {
    if tag & 0x80 == 0 {
        1 + usize::from(tag & 7)
    } else {
        3 + usize::from(large_len)
    }
}

/// Reads the range of one BAR from its descriptor list. `Ok(None)` means the firmware described
/// no range: the list holds only its End Tag, or its address-space descriptor has length zero.
pub fn bar_range(resources: &[u8]) -> Result<Option<BarRange>, &'static str> {
    let mut found = None;
    let mut at = 0;
    loop {
        let tag = *resources.get(at).ok_or("BAR descriptors lack an End Tag")?;
        if is_end_tag(tag) {
            return Ok(found);
        }
        // QWORD, DWORD and WORD Address Space descriptors share one layout at three field widths.
        let width = match tag {
            0x8a => 8,
            0x87 => 4,
            0x88 => 2,
            _ => return Err("unsupported BAR descriptor"),
        };
        let len = resources
            .get(at + 1..at + 3)
            .map(|bytes| usize::from(u16::from_le_bytes([bytes[0], bytes[1]])))
            .ok_or("truncated BAR descriptor")?;
        let body = resources
            .get(at + 3..at + 3 + len)
            .filter(|body| body.len() >= 3 + 5 * width)
            .ok_or("truncated BAR descriptor")?;
        // After resource type, general flags and specific flags come granularity, minimum,
        // maximum, translation offset and length.
        let field = |index: usize| {
            let mut value = [0; 8];
            value[..width].copy_from_slice(&body[3 + index * width..3 + (index + 1) * width]);
            u64::from_le_bytes(value)
        };
        if field(4) != 0 {
            if field(3) != 0 {
                return Err("translated BAR unsupported");
            }
            let memory = match body[0] {
                0 => true,
                1 => false,
                _ => return Err("BAR descriptor is neither memory nor I/O"),
            };
            let range = BarRange {
                memory,
                base: field(1),
                len: field(4),
            };
            if found.replace(range).is_some() {
                return Err("BAR descriptors hold several ranges");
            }
        }
        at += 3 + len;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec::Vec;

    const END: [u8; 2] = [0x79, 0];

    fn address_space(tag: u8, width: usize, kind: u8, fields: [u64; 5]) -> Vec<u8> {
        let mut bytes = Vec::from([tag]);
        bytes.extend_from_slice(&u16::try_from(3 + 5 * width).unwrap().to_le_bytes());
        bytes.extend_from_slice(&[kind, 0, 0]);
        for field in fields {
            bytes.extend_from_slice(&field.to_le_bytes()[..width]);
        }
        bytes
    }

    fn list(descriptors: &[Vec<u8>]) -> Vec<u8> {
        let mut bytes = descriptors.concat();
        bytes.extend_from_slice(&END);
        bytes
    }

    #[test]
    fn reads_the_qword_descriptor_edk2_returns() {
        let qword = address_space(0x8a, 8, 0, [64, 0x60_0000_0000, 0xfff_ffff, 0, 0x1000_0000]);
        assert_eq!(qword.len(), 46);
        assert_eq!(qword[..3], [0x8a, 0x2b, 0]);
        assert_eq!(
            bar_range(&list(&[qword])),
            Ok(Some(BarRange {
                memory: true,
                base: 0x60_0000_0000,
                len: 0x1000_0000,
            }))
        );
    }

    #[test]
    fn a_list_without_a_range_is_an_unused_bar() {
        assert_eq!(bar_range(&END), Ok(None));
        let empty = address_space(0x8a, 8, 0, [0; 5]);
        assert_eq!(bar_range(&list(&[empty])), Ok(None));
    }

    #[test]
    fn reads_narrower_address_space_descriptors() {
        let dword = address_space(0x87, 4, 0, [32, 0xf600_0000, 0xff_ffff, 0, 0x100_0000]);
        assert_eq!(
            bar_range(&list(&[dword])),
            Ok(Some(BarRange {
                memory: true,
                base: 0xf600_0000,
                len: 0x100_0000,
            }))
        );
        let word = address_space(0x88, 2, 1, [16, 0xe000, 0x7f, 0, 0x80]);
        assert_eq!(
            bar_range(&list(&[word])),
            Ok(Some(BarRange {
                memory: false,
                base: 0xe000,
                len: 0x80,
            }))
        );
    }

    #[test]
    fn refuses_what_it_cannot_place() {
        let qword = address_space(0x8a, 8, 0, [64, 0x8000_0000, 0xfff, 0, 0x1000]);
        assert_eq!(bar_range(&qword), Err("BAR descriptors lack an End Tag"));
        assert_eq!(bar_range(&[]), Err("BAR descriptors lack an End Tag"));
        assert_eq!(bar_range(&qword[..40]), Err("truncated BAR descriptor"));
        // Memory32Fixed: a real ACPI descriptor, and not one this reader takes a range from.
        assert_eq!(
            bar_range(&[0x86, 9, 0, 1, 0, 0, 0, 0x80, 0, 0x10, 0, 0, 0x79, 0]),
            Err("unsupported BAR descriptor")
        );
        let translated = address_space(0x8a, 8, 0, [64, 0x8000_0000, 0xfff, 0x1000, 0x1000]);
        assert_eq!(
            bar_range(&list(&[translated])),
            Err("translated BAR unsupported")
        );
        let bus = address_space(0x8a, 8, 2, [0, 0, 255, 0, 256]);
        assert_eq!(
            bar_range(&list(&[bus])),
            Err("BAR descriptor is neither memory nor I/O")
        );
        assert_eq!(
            bar_range(&list(&[qword.clone(), qword])),
            Err("BAR descriptors hold several ranges")
        );
    }

    #[test]
    fn descriptor_lengths_follow_the_tag() {
        assert_eq!(descriptor_len(0x79, 0xffff), 2);
        assert_eq!(descriptor_len(0x47, 0xffff), 8);
        assert_eq!(descriptor_len(0x8a, 0x2b), 46);
        assert!(is_end_tag(0x79) && is_end_tag(0x78) && !is_end_tag(0x8a) && !is_end_tag(0x47));
    }
}
