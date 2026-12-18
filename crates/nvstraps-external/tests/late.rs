use nvstraps_core::pci;
use nvstraps_external::execute::*;
use nvstraps_external::*;
use std::collections::BTreeMap;

fn slot(bus: u8, device: u8) -> Slot {
    Slot {
        segment: 0,
        bus,
        device,
        function: 0,
    }
}
fn span(start: u64, end: u64) -> Span {
    Span { start, end }
}
fn snapshot() -> Snapshot {
    Snapshot {
        schema: SCHEMA,
        environment: Environment::QemuModel,
        machine: "test-board".into(),
        firmware: "test-bios".into(),
        enumeration_complete: true,
        secure_boot: Some(false),
        s3_save_state: false,
        roots: vec![Root {
            segment: 0,
            first_bus: 0,
            last_bus: 255,
            memory: vec![span(0x100000000, 0x1000000000)],
        }],
        devices: vec![
            Device {
                slot: slot(1, 0),
                vendor: 0x10de,
                product: 0x1e84,
                subsystem: 0x1234,
                class: 0x030000,
                command: 6,
                bars: vec![
                    Bar {
                        index: 0,
                        span: span(0xc0000000, 0xc1000000),
                        memory: true,
                        prefetchable: false,
                        width64: false,
                        raw_low: 0xc0000000,
                    },
                    Bar {
                        index: 1,
                        span: span(0x100000000, 0x110000000),
                        memory: true,
                        prefetchable: true,
                        width64: true,
                        raw_low: 12,
                    },
                ],
                bridge: None,
                driver_count: 0,
                console: false,
                straps: Some([0x80008000, 0x80000000]),
            },
            Device {
                slot: slot(0, 1),
                vendor: 0x8086,
                product: 1,
                subsystem: 0,
                class: 0x060400,
                command: 6,
                bars: vec![],
                bridge: Some(Bridge {
                    secondary: 1,
                    subordinate: 1,
                    prefetch: Some(span(0x100000000, 0x1000000000)),
                    prefetch_wide: Some(false),
                }),
                driver_count: 1,
                console: false,
                straps: None,
            },
        ],
        available_mmio: vec![span(0x200000000, 0x1000000000)],
        errors: vec![],
    }
}
fn handoff() -> Handoff {
    Handoff {
        path: "\\EFI\\Microsoft\\Boot\\bootmgfw.efi".into(),
        sha256: [1; 32],
    }
}

#[test]
fn plan_errors_serialize_as_frontend_codes() {
    assert_eq!(
        serde_json::to_string(&PlanError::ConsoleInUse).unwrap(),
        "\"consoleInUse\""
    );
}
fn plan(s: &Snapshot) -> Plan {
    make_plan(s, slot(1, 0), 8 << 30, handoff(), &[]).unwrap()
}

#[test]
fn plan_respects_alignment_other_functions_and_every_parent() {
    let mut s = snapshot();
    assert_eq!(plan(&s).destination, span(0x200000000, 0x400000000));
    let mut sibling = s.devices[0].clone();
    sibling.slot.function = 1;
    sibling.product = 42;
    sibling.bars = vec![Bar {
        index: 0,
        span: span(0x200000000, 0x201000000),
        memory: true,
        prefetchable: true,
        width64: true,
        raw_low: 12,
    }];
    s.devices.push(sibling);
    assert_eq!(plan(&s).destination.start, 0x400000000);
    s.devices[1].bridge.as_mut().unwrap().prefetch = Some(span(0x100000000, 0x400000000));
    assert_eq!(
        make_plan(&s, slot(1, 0), 8 << 30, handoff(), &[]),
        Err(PlanError::NoAddressSpace)
    );
    // The same bridge with 64-bit registers is extended upward over free root space.
    s.devices[1].bridge.as_mut().unwrap().prefetch_wide = Some(true);
    let p = plan(&s);
    assert_eq!(p.destination, span(0x400000000, 0x600000000));
    assert_eq!(
        p.bridges,
        [BridgeRange {
            slot: slot(0, 1),
            prefetch: span(0x100000000, 0x600000000),
            added: span(0x400000000, 0x600000000),
        }]
    );
    assert_eq!(p.reserved(), span(0x400000000, 0x600000000));
}

/// The layout in issue #88: the firmware's root report lists only what it handed out, the
/// bridge above the card forwards 289 MiB, and all free space lies below it.
fn tight() -> Snapshot {
    let mut s = snapshot();
    s.roots[0].memory = vec![span(0x7fc0000000, 0x7ff0500000)];
    s.devices[0].bars[1].span = span(0x7fc0000000, 0x7fd0000000);
    s.devices[0].bars[1].raw_low = 0xc000000c;
    let bridge = s.devices[1].bridge.as_mut().unwrap();
    bridge.prefetch = Some(span(0x7fc0000000, 0x7fd2100000));
    bridge.prefetch_wide = Some(true);
    s.available_mmio = vec![
        span(0x450200000, 0x7fc0000000),
        span(0x7ff0500000, 0x8000000000),
    ];
    s
}
const DECODED: [Span; 1] = [Span {
    start: 0x450200000,
    end: 0x8000000000,
}];

#[test]
fn a_destination_outside_the_firmware_root_report_needs_the_operating_system_to_vouch() {
    let s = tight();
    assert_eq!(
        make_plan(&s, slot(1, 0), 8 << 30, handoff(), &[]),
        Err(PlanError::NoAddressSpace)
    );
    let p = make_plan(&s, slot(1, 0), 8 << 30, handoff(), &DECODED).unwrap();
    // The nearest aligned block below the bridge's range, not the lowest free one.
    assert_eq!(p.destination, span(0x7c00000000, 0x7e00000000));
    assert_eq!(
        p.bridges,
        [BridgeRange {
            slot: slot(0, 1),
            prefetch: span(0x7c00000000, 0x7fd2100000),
            added: span(0x7c00000000, 0x7fc0000000),
        }]
    );
    assert_eq!(p.reserved(), span(0x7c00000000, 0x7fc0000000));
    assert_eq!(validate_plan(&p, &s), Ok(()));
    let mut forged = p.clone();
    forged.bridges[0].prefetch.start -= 1 << 20;
    assert_eq!(validate_plan(&forged, &s), Err(PlanError::InvalidPlan));
    let mut forged = p;
    forged.decoded.clear();
    assert_eq!(validate_plan(&forged, &s), Err(PlanError::NoAddressSpace));
}

#[test]
fn a_bridge_is_never_extended_over_anything_that_is_not_free() {
    // Space the firmware has allocated lies between the range and the destination.
    let mut s = tight();
    s.available_mmio[0].end = 0x7fb0000000;
    assert_eq!(
        make_plan(&s, slot(1, 0), 8 << 30, handoff(), &DECODED),
        Err(PlanError::NoAddressSpace)
    );
    // The operating system does not give the space in between to this root.
    let s = tight();
    let split = [
        span(0x450200000, 0x7f00000000),
        span(0x7f80000000, 0x8000000000),
    ];
    assert_eq!(
        make_plan(&s, slot(1, 0), 8 << 30, handoff(), &split),
        Err(PlanError::NoAddressSpace)
    );
    // Another bridge's range, or another device's BAR, lies in between.
    for bar in [false, true] {
        let mut s = tight();
        let mut other = s.devices[1].clone();
        other.slot = slot(0, 2);
        if bar {
            other.bridge = None;
            other.bars = vec![Bar {
                index: 0,
                span: span(0x7fb0000000, 0x7fb0100000),
                memory: true,
                prefetchable: true,
                width64: true,
                raw_low: 12,
            }];
        } else {
            let bridge = other.bridge.as_mut().unwrap();
            (bridge.secondary, bridge.subordinate) = (2, 2);
            bridge.prefetch = Some(span(0x7fb0000000, 0x7fb0100000));
        }
        s.devices.push(other);
        assert_eq!(
            make_plan(&s, slot(1, 0), 8 << 30, handoff(), &DECODED),
            Err(PlanError::NoAddressSpace),
            "bar={bar}"
        );
    }
    // The bridge's registers are 32-bit.
    let mut s = tight();
    s.devices[1].bridge.as_mut().unwrap().prefetch_wide = Some(false);
    assert_eq!(
        make_plan(&s, slot(1, 0), 8 << 30, handoff(), &DECODED),
        Err(PlanError::NoAddressSpace)
    );
}

#[test]
fn every_bridge_above_the_card_is_extended_root_first() {
    let mut s = tight();
    s.devices[0].slot = slot(2, 0);
    let mut inner = s.devices[1].clone();
    inner.slot = slot(1, 0);
    let bridge = inner.bridge.as_mut().unwrap();
    (bridge.secondary, bridge.subordinate) = (2, 2);
    bridge.prefetch = Some(span(0x7fc0000000, 0x7fd2000000));
    s.devices[1].bridge.as_mut().unwrap().subordinate = 2;
    s.devices.push(inner);
    let p = make_plan(&s, slot(2, 0), 8 << 30, handoff(), &DECODED).unwrap();
    assert_eq!(
        p.bridges
            .iter()
            .map(|b| (b.slot, b.prefetch))
            .collect::<Vec<_>>(),
        [
            (slot(0, 1), span(0x7c00000000, 0x7fd2100000)),
            (slot(1, 0), span(0x7c00000000, 0x7fd2000000)),
        ]
    );
    let mut m = Fake::with(s);
    let before = m.bridges.clone();
    let applied = apply(&mut m, &p).unwrap();
    assert_eq!(
        m.bridge_writes[..2],
        [slot(0, 1), slot(0, 1)],
        "the bridge nearest the root grows first"
    );
    assert_eq!(
        bridge_range(m.bridges[&slot(1, 0)]),
        Some(p.bridges[1].prefetch)
    );
    m.bridge_writes.clear();
    restore(
        &mut m,
        &applied.saved,
        applied.destination,
        applied.reserved,
    )
    .unwrap();
    assert_eq!(m.bridge_writes[0], slot(1, 0), "and shrinks last");
    assert_eq!(m.bridges, before);
}

#[test]
fn bridge_registers_round_trip_and_never_forward_less_while_changing() {
    let old = span(0x7fc0000000, 0x7fd2100000);
    let new = span(0x7c00000000, 0x7fd2100000);
    assert_eq!(bridge_window(old), [0xd201_c001, 0x7f, 0x7f]);
    assert_eq!(bridge_range(bridge_window(old)), Some(old));
    assert_eq!(bridge_range(bridge_window(new)), Some(new));
    assert_eq!(
        bridge_range([0xd200_c000, 0x7f, 0x7f]),
        None,
        "32-bit registers"
    );
    assert_eq!(bridge_range([0x0001_fff1, 0, 0]), None, "base above limit");
    for (from, to) in [
        (old, new),
        (
            span(0x7fc0000000, 0x8010000000),
            span(0x7fc0000000, 0x8300000000),
        ),
    ] {
        let mut m = Fake::with(tight());
        m.bridges.insert(slot(0, 1), bridge_window(from));
        m.watch = Some((slot(0, 1), from));
        let range = BridgeRange {
            slot: slot(0, 1),
            prefetch: to,
            added: to,
        };
        widen(&mut m, &range).unwrap();
        assert_eq!(bridge_range(m.bridges[&slot(0, 1)]), Some(to));
        narrow(&mut m, slot(0, 1), bridge_window(from)).unwrap();
        assert_eq!(bridge_range(m.bridges[&slot(0, 1)]), Some(from));
    }
}
#[test]
fn a_console_gpu_is_refused_with_or_without_a_firmware_driver() {
    for count in [0, 1] {
        let mut s = snapshot();
        s.devices[0].console = true;
        s.devices[0].driver_count = count;
        assert_eq!(
            make_plan(&s, slot(1, 0), 8 << 30, handoff(), &[]),
            Err(PlanError::ConsoleInUse)
        );
    }
}

#[test]
fn incomplete_and_unknown_reports_never_authorize_writes() {
    let mut s = snapshot();
    s.errors.push("read failed".into());
    assert_eq!(
        make_plan(&s, slot(1, 0), 8 << 30, handoff(), &[]),
        Err(PlanError::IncompleteReport)
    );
    let mut s = snapshot();
    s.devices[0].vendor = 0x1002;
    assert_eq!(
        make_plan(&s, slot(1, 0), 8 << 30, handoff(), &[]),
        Err(PlanError::UnsupportedGpu)
    );
}

#[test]
fn missing_bridge_in_the_path_is_not_treated_as_an_unrestricted_root_window() {
    let mut s = snapshot();
    s.devices.pop();
    assert_eq!(
        make_plan(&s, slot(1, 0), 8 << 30, handoff(), &[]),
        Err(PlanError::AmbiguousTopology)
    );
    s.roots[0].first_bus = 1;
    assert!(make_plan(&s, slot(1, 0), 8 << 30, handoff(), &[]).is_ok());
}
#[test]
fn stale_identity_and_forged_destination_are_rejected() {
    let s = snapshot();
    let mut p = plan(&s);
    p.destination.start += 0x1000;
    assert_eq!(validate_plan(&p, &s), Err(PlanError::InvalidPlan));
    let p = plan(&s);
    let mut changed = s.clone();
    changed.firmware.push('x');
    assert_eq!(validate_plan(&p, &changed), Err(PlanError::StaleSnapshot));
}

type OnDetach = fn(&mut Fake) -> Result<(), &'static str>;

struct Fake {
    source: Snapshot,
    on_detach: OnDetach,
    detaches: usize,
    attaches: usize,
    regs: [u32; 6],
    no_rebar: bool,
    ignore_control: bool,
    bridges: BTreeMap<Slot, BridgeWindow>,
    bridge_writes: Vec<Slot>,
    /// A bridge and a range it must forward after every single write.
    watch: Option<(Slot, Span)>,
    dead_bar0: bool,
    /// Bits of a strap register that no write changes.
    strap_keeps: u32,
    reserved: bool,
    writes: usize,
    fail: Option<usize>,
    fail_restore: bool,
}
impl Fake {
    fn new() -> Self {
        Self::with(snapshot())
    }
    fn with(source: Snapshot) -> Self {
        let bar1 = &source.devices[0].bars[1];
        Self {
            regs: [
                u32::from(source.devices[0].command),
                bar1.raw_low,
                (bar1.span.start >> 32) as u32,
                0x80008000,
                0x80000000,
                pci::with_rebar_size(
                    0x21,
                    ((bar1.span.end - bar1.span.start) >> 20).ilog2() as u8,
                ),
            ],
            no_rebar: false,
            ignore_control: false,
            bridges: source
                .devices
                .iter()
                .filter_map(|d| Some((d.slot, bridge_window(d.bridge.as_ref()?.prefetch?))))
                .collect(),
            bridge_writes: Vec::new(),
            watch: None,
            dead_bar0: false,
            strap_keeps: 0,
            on_detach: |_| Ok(()),
            detaches: 0,
            attaches: 0,
            source,
            reserved: false,
            writes: 0,
            fail: None,
            fail_restore: false,
        }
    }
}
fn index(r: Register) -> Result<usize, &'static str> {
    match r {
        Register::Command => Ok(0),
        Register::Bar1Low => Ok(1),
        Register::Bar1High => Ok(2),
        Register::Strap0 => Ok(3),
        Register::Strap1 => Ok(4),
        Register::RebarControl => Ok(5),
        Register::RebarSizes => Err("Resizable BAR sizes are read-only"),
    }
}
impl Machine for Fake {
    fn snapshot(&mut self) -> Result<Snapshot, &'static str> {
        Ok(self.source.clone())
    }
    fn detach(&mut self) -> Result<(), &'static str> {
        assert_eq!(self.writes, 0);
        assert!(!self.reserved);
        self.detaches += 1;
        self.source.devices[0].driver_count = 0;
        (self.on_detach)(self)
    }
    fn attach(&mut self) {
        assert!(!self.reserved, "restore and release must precede attach");
        self.attaches += 1;
        self.source.devices[0].driver_count = 1;
    }
    fn reserve(&mut self, _: Span) -> Result<(), &'static str> {
        assert!(!self.reserved);
        assert_eq!(self.source.devices[0].driver_count, 0);
        self.reserved = true;
        Ok(())
    }
    fn release(&mut self, _: Span) -> Result<(), &'static str> {
        self.reserved = false;
        Ok(())
    }
    fn read(&mut self, r: Register) -> Result<u32, &'static str> {
        // The straps are behind BAR0, which answers only while memory decoding is on.
        if matches!(r, Register::Strap0 | Register::Strap1)
            && (self.regs[0] & 2 == 0 || self.dead_bar0)
        {
            return Ok(u32::MAX);
        }
        if self.no_rebar && matches!(r, Register::RebarSizes | Register::RebarControl) {
            return Err("the GPU has no Resizable BAR capability for BAR1");
        }
        if r == Register::RebarSizes {
            let part1 = (self.regs[3] >> 14) & 3;
            let part2 = (self.regs[4] >> 20) & 7;
            let max = if (self.regs[3] | self.regs[4]) & 0x8000_0000 != 0 {
                part1 + part2
            } else {
                2 // Without an override the GPU offers up to 256 MiB.
            };
            // Bit 6 is 64 MiB; the mask starts at bit 4 of the capability register.
            return Ok(((1 << (max + 1)) - 1) << (6 + 4));
        }
        Ok(self.regs[index(r)?])
    }
    fn write(&mut self, r: Register, v: u32) -> Result<(), &'static str> {
        self.writes += 1;
        if self.fail == Some(self.writes) || (self.fail_restore && self.writes >= 5) {
            return Err("injected write failure");
        }
        let keeps = match r {
            Register::Strap0 | Register::Strap1 => self.strap_keeps,
            Register::RebarControl => {
                assert_eq!(self.regs[0] & 6, 0);
                assert!(!self.no_rebar);
                if self.ignore_control {
                    return Ok(());
                }
                0
            }
            _ => 0,
        };
        let reg = &mut self.regs[index(r)?];
        *reg = (*reg & keeps) | (v & !keeps);
        Ok(())
    }
    fn aperture(&mut self) -> Result<u64, &'static str> {
        assert_eq!(self.regs[0] & 6, 0);
        let size =
            (self.regs[5] & pci::REBAR_CONTROL_BAR_SIZE) >> pci::REBAR_CONTROL_BAR_SIZE_SHIFT;
        Ok((1_u64 << 20) << size)
    }
    fn bridge_read(&mut self, bridge: Slot, r: BridgeRegister) -> Result<u32, &'static str> {
        Ok(self.bridges[&bridge][r as usize])
    }
    fn bridge_write(
        &mut self,
        bridge: Slot,
        r: BridgeRegister,
        v: u32,
    ) -> Result<(), &'static str> {
        self.writes += 1;
        if self.fail == Some(self.writes) || (self.fail_restore && self.writes >= 5) {
            return Err("injected write failure");
        }
        self.bridges.get_mut(&bridge).unwrap()[r as usize] = v;
        self.bridge_writes.push(bridge);
        if let Some((watched, range)) = self.watch
            && watched == bridge
        {
            let now = bridge_range(self.bridges[&bridge]);
            assert!(
                now.is_some_and(|now| now.contains(range)),
                "after writing {r:?} the bridge forwards {now:x?}, less than {range:x?}"
            );
        }
        Ok(())
    }
}
#[test]
fn a_firmware_driver_can_stop_with_or_without_switching_decoding_off() {
    for decoding_off in [false, true] {
        let mut m = Fake::new();
        m.source.devices[0].driver_count = 1;
        if decoding_off {
            m.on_detach = |m| {
                m.regs[0] = 0;
                m.source.devices[0].command = 0;
                m.source.devices[0].straps = None;
                Ok(())
            };
        }
        let p = plan(&m.source);
        let applied = apply(&mut m, &p).unwrap();
        assert!(applied.detached);
        assert_eq!((m.detaches, m.attaches), (1, 0));
        assert_eq!(applied.saved.command, if decoding_off { 0 } else { 6 });
        assert_eq!(applied.saved.straps, Some([0x80008000, 0x80000000]));
        assert_eq!(applied.measured_bytes, 8 << 30);
    }
}

#[test]
fn a_driver_that_refuses_to_stop_is_not_reconnected() {
    let mut m = Fake::new();
    m.source.devices[0].driver_count = 1;
    m.on_detach = |m| {
        m.source.devices[0].driver_count = 1;
        Err("firmware driver refused to detach")
    };
    let p = plan(&m.source);
    let error = apply(&mut m, &p).unwrap_err();
    assert_eq!(error.reason, "firmware driver refused to detach");
    assert!(!error.rollback_failed);
    assert_eq!((m.detaches, m.attaches, m.writes), (1, 0, 0));
    assert!(!m.reserved);
}

#[test]
fn a_machine_that_changes_during_detach_gets_its_driver_back_without_a_write() {
    let changes: [OnDetach; 5] = [
        |m| {
            m.source.devices[0].bars[1].span = span(0x200000000, 0x210000000);
            Ok(())
        },
        |m| {
            m.source.devices[0].driver_count = 1;
            Ok(())
        },
        |m| {
            m.source.devices[0].console = true;
            Ok(())
        },
        |m| {
            m.source.devices[1].command = 0;
            Ok(())
        },
        |m| {
            m.source.available_mmio.clear();
            Ok(())
        },
    ];
    for change in changes {
        let mut m = Fake::new();
        m.source.devices[0].driver_count = 1;
        m.on_detach = change;
        let p = plan(&m.source);
        let error = apply(&mut m, &p).unwrap_err();
        assert!(
            error
                .reason
                .starts_with("the machine differs from the diagnostic: "),
            "{}",
            error.reason
        );
        assert!(!error.rollback_failed);
        assert_eq!((m.detaches, m.attaches, m.writes), (1, 1, 0));
        assert!(!m.reserved);
    }
}

#[test]
fn a_strap_register_that_does_not_show_the_override_bit_is_still_programmed() {
    let mut m = Fake::new();
    // As on the RTX 2060 Super of #88, whose straps read 0x00400080 and 0x02013000.
    m.strap_keeps = 0x8000_0000;
    m.regs[3] &= !m.strap_keeps;
    m.regs[4] &= !m.strap_keeps;
    if let Some(straps) = &mut m.source.devices[0].straps {
        *straps = [m.regs[3], m.regs[4]];
    }
    let p = plan(&m.source);
    let applied = apply(&mut m, &p).unwrap();
    assert_eq!(applied.offered, 0x1c0, "the size need not be advertised");
    assert_eq!(applied.measured_bytes, 8 << 30);
}

#[test]
fn an_ignored_control_write_reports_the_old_aperture_and_both_control_values() {
    let mut m = Fake::new();
    let old = m.regs;
    m.strap_keeps = 0x0000_c000 | 0x0070_0000;
    m.ignore_control = true;
    let p = plan(&m.source);
    let error = apply(&mut m, &p).unwrap_err();
    assert_eq!(error.reason, "hardware aperture readback mismatch");
    assert_eq!(error.measured, Some(256 << 20));
    assert_eq!(error.offered, Some(0x1c0));
    assert_eq!(error.control, Some([0x0d21, 0x0821]));
    assert!(!error.rollback_failed);
    let mismatch = error.mismatch.unwrap();
    assert!(matches!(
        mismatch.register,
        Register::Strap0 | Register::Strap1
    ));
    assert_ne!(mismatch.read, mismatch.wrote);
    assert_eq!(m.regs, old);
    assert!(!m.reserved);
}

#[test]
fn a_missing_bar1_capability_restores_straps_and_reports_any_strap_mismatch() {
    for refused in [false, true] {
        let mut m = Fake::new();
        m.no_rebar = true;
        if refused {
            m.regs[3] = 0x0040_0080;
            m.source.devices[0].straps = Some([m.regs[3], m.regs[4]]);
            m.strap_keeps = 0xc000;
        }
        let old = m.regs;
        let p = plan(&m.source);
        let error = apply(&mut m, &p).unwrap_err();
        assert_eq!(
            error.reason,
            "the GPU has no Resizable BAR capability for BAR1"
        );
        assert_eq!(
            error.mismatch.map(|m| m.register),
            refused.then_some(Register::Strap0)
        );
        assert_eq!(
            (error.measured, error.offered, error.control),
            (None, None, None)
        );
        assert!(!error.rollback_failed);
        assert_eq!(m.regs, old);
        assert!(!m.reserved);
    }
}

#[test]
fn straps_alone_offer_eight_gib_but_do_not_select_it() {
    let mut m = Fake::new();
    m.write(Register::Strap1, 0x8050_0000).unwrap();
    m.write(Register::Command, 0).unwrap();
    let offered = pci::rebar_possible_sizes(m.read(Register::RebarSizes).unwrap());
    assert_eq!(offered, 0x3fc0);
    assert_eq!(m.aperture(), Ok(256 << 20));
}

#[test]
fn actual_transaction_relocates_and_measures_eight_gib_then_restores() {
    let mut m = Fake::new();
    let old = m.regs;
    let p = plan(&m.source);
    let applied = apply(&mut m, &p).unwrap();
    assert!(!applied.detached);
    assert_eq!((m.detaches, m.attaches), (0, 0));
    assert_eq!(applied.saved.rebar, Some(0x0821));
    assert_eq!(applied.offered, 0x3fc0);
    assert_eq!(applied.control, [0x0821, 0x0d21]);
    assert_eq!(m.read(Register::RebarControl), Ok(0x0d21));
    assert_eq!(applied.measured_bytes, 8 << 30);
    assert_eq!(m.regs[2], 2);
    assert_eq!(m.regs[4] & 0x700000, 0x500000);
    assert_eq!(m.regs[0] & 4, 0);
    assert!(m.reserved);
    restore(
        &mut m,
        &applied.saved,
        applied.destination,
        applied.reserved,
    )
    .unwrap();
    assert_eq!(m.regs, old);
    assert!(!m.reserved);
}
#[test]
fn a_transaction_that_extends_a_bridge_puts_every_register_back_before_reconnecting() {
    let mut s = tight();
    s.devices[0].driver_count = 1;
    let p = make_plan(&s, slot(1, 0), 8 << 30, handoff(), &DECODED).unwrap();
    let mut m = Fake::with(s.clone());
    // The devices behind the bridge sit in its original range the whole time.
    m.watch = Some((slot(0, 1), span(0x7fc0000000, 0x7fd2100000)));
    let (regs, bridges) = (m.regs, m.bridges.clone());
    let applied = apply(&mut m, &p).unwrap();
    let writes = m.writes;
    assert_eq!(applied.reserved, span(0x7c00000000, 0x7fc0000000));
    assert_eq!(
        bridge_range(m.bridges[&slot(0, 1)]),
        Some(p.bridges[0].prefetch)
    );
    assert_eq!((m.regs[2], m.regs[1] & !15), (0x7c, 0));
    restore(
        &mut m,
        &applied.saved,
        applied.destination,
        applied.reserved,
    )
    .unwrap();
    assert_eq!((m.regs, &m.bridges), (regs, &bridges));
    assert!(!m.reserved);

    for fail in 1..=writes {
        let mut m = Fake::with(s.clone());
        m.watch = Some((slot(0, 1), span(0x7fc0000000, 0x7fd2100000)));
        m.fail = Some(fail);
        let error = apply(&mut m, &p).unwrap_err();
        assert!(!error.rollback_failed, "write {fail}");
        assert_eq!((m.regs, &m.bridges), (regs, &bridges), "write {fail}");
        assert_eq!((m.detaches, m.attaches), (1, 1), "write {fail}");
        assert!(!m.reserved);
    }

    // Registers that no longer hold what the diagnostic read are never written.
    let mut m = Fake::with(s);
    m.bridges.get_mut(&slot(0, 1)).unwrap()[2] += 1;
    assert_eq!(
        apply(&mut m, &p).unwrap_err().reason,
        "live bridge registers differ from diagnostic"
    );
    assert_eq!(m.writes, 0);
    assert_eq!((m.detaches, m.attaches), (1, 1));
    assert!(!m.reserved);
}
#[test]
fn a_gpu_the_firmware_left_with_decoding_off_has_its_straps_read_by_the_loader() {
    // Issue #88: every device no firmware driver uses has command 0 in the report, so the
    // diagnostic, which changes nothing, could not read this GPU's straps.
    let mut s = tight();
    s.devices[0].command = 0;
    s.devices[0].straps = None;
    let p = make_plan(&s, slot(1, 0), 8 << 30, handoff(), &DECODED).unwrap();
    let mut m = Fake::with(s.clone());
    let old = m.regs;
    let applied = apply(&mut m, &p).unwrap();
    assert_eq!(applied.measured_bytes, 8 << 30);
    assert_eq!(applied.saved.straps, Some([0x80008000, 0x80000000]));
    assert_eq!(m.regs[0], 0, "decoding is left as the firmware had it");
    restore(
        &mut m,
        &applied.saved,
        applied.destination,
        applied.reserved,
    )
    .unwrap();
    assert_eq!(m.regs, old);

    let writes = {
        let mut m = Fake::with(s.clone());
        apply(&mut m, &p).unwrap();
        m.writes
    };
    for fail in 1..=writes {
        let mut m = Fake::with(s.clone());
        m.fail = Some(fail);
        let error = apply(&mut m, &p).unwrap_err();
        assert!(!error.rollback_failed, "write {fail}");
        assert_eq!(m.regs, old, "write {fail}");
    }

    // Nothing answers at BAR0: the straps read as all ones and are never written.
    let mut m = Fake::with(s);
    m.dead_bar0 = true;
    let error = apply(&mut m, &p).unwrap_err();
    assert_eq!(error.reason, "BAR0 does not answer with decoding on");
    assert!(!error.rollback_failed);
    assert_eq!(m.regs, old);
}
#[test]
fn every_single_write_failure_restores_and_releases() {
    let mut baseline = Fake::new();
    let p = plan(&baseline.source);
    apply(&mut baseline, &p).unwrap();
    for fail in 1..=baseline.writes {
        let mut m = Fake::new();
        let old = m.regs;
        m.fail = Some(fail);
        let error = apply(&mut m, &p).unwrap_err();
        assert!(!error.rollback_failed, "write {fail}");
        assert_eq!(m.regs, old, "write {fail}");
        assert!(!m.reserved);
    }
}
#[test]
fn a_refused_control_restore_keeps_bar1_parked_with_decoding_off() {
    let mut m = Fake::new();
    let p = plan(&m.source);
    let applied = apply(&mut m, &p).unwrap();
    m.ignore_control = true;
    assert_eq!(
        restore(
            &mut m,
            &applied.saved,
            applied.destination,
            applied.reserved
        ),
        Err("register write readback mismatch")
    );
    assert!(m.reserved);
    assert_eq!(m.regs[0] & 6, 0);
    assert_eq!(m.regs[2], 2);
    assert_eq!(m.aperture(), Ok(8 << 30));
    assert_eq!(m.regs[4] & 0x700000, 0x500000);
}

#[test]
fn failed_rollback_retains_destination_reservation_and_leaves_the_driver_detached() {
    let mut m = Fake::new();
    m.source.devices[0].driver_count = 1;
    m.fail_restore = true;
    let p = plan(&m.source);
    assert!(apply(&mut m, &p).unwrap_err().rollback_failed);
    assert!(m.reserved);
    assert_eq!((m.detaches, m.attaches), (1, 0));
}
#[test]
fn stale_snapshot_performs_no_write_or_reservation() {
    let mut m = Fake::new();
    let p = plan(&m.source);
    m.source.devices[0].subsystem += 1;
    assert!(apply(&mut m, &p).is_err());
    assert_eq!(m.writes, 0);
    assert!(!m.reserved);
}
