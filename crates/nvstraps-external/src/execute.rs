use crate::{BridgeRange, Plan, Slot, Snapshot, Span, validate_plan};
use alloc::vec::Vec;
use nvstraps_core::{pci, straps};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Register {
    Command,
    Bar1Low,
    Bar1High,
    Strap0,
    Strap1,
    /// BAR1's read-only Resizable BAR capability register.
    RebarSizes,
    RebarControl,
}

/// The registers of a PCI-to-PCI bridge that hold its prefetchable range.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BridgeRegister {
    /// Offset 0x24: the low halves of base and limit, 16 bits each.
    Window,
    /// Offset 0x28: the upper 32 bits of the base.
    BaseUpper,
    /// Offset 0x2c: the upper 32 bits of the limit.
    LimitUpper,
}

/// The values of `Window`, `BaseUpper` and `LimitUpper` of one bridge.
pub type BridgeWindow = [u32; 3];

/// The register values that make a bridge with 64-bit registers forward `range`.
pub fn bridge_window(range: Span) -> BridgeWindow {
    let limit = range.end - 1;
    [
        (limit as u32 & 0xfff0_0000) | 0x1_0000 | ((range.start >> 16) as u32 & 0xfff0) | 1,
        (range.start >> 32) as u32,
        (limit >> 32) as u32,
    ]
}

/// The range a bridge with 64-bit registers forwards, or `None` when the registers are
/// 32-bit or describe no range.
pub fn bridge_range(window: BridgeWindow) -> Option<Span> {
    if window[0] & 0xf_000f != 0x1_0001 {
        return None;
    }
    let start = u64::from(window[1]) << 32 | u64::from(window[0] & 0xfff0) << 16;
    let limit = u64::from(window[2]) << 32 | u64::from(window[0] & 0xfff0_0000) | 0xf_ffff;
    Some(Span {
        start,
        end: limit.checked_add(1)?,
    })
    .filter(|span| span.valid())
}

pub trait Machine {
    fn snapshot(&mut self) -> Result<Snapshot, &'static str>;
    /// Detach all firmware drivers from the target. Succeeds only if none remains.
    fn detach(&mut self) -> Result<(), &'static str>;
    /// Ask firmware to reconnect the target's drivers after restoration, best effort.
    fn attach(&mut self);
    fn reserve(&mut self, span: Span) -> Result<(), &'static str>;
    fn release(&mut self, span: Span) -> Result<(), &'static str>;
    fn read(&mut self, register: Register) -> Result<u32, &'static str>;
    fn write(&mut self, register: Register, value: u32) -> Result<(), &'static str>;
    /// Must quiesce memory decoding and measure the actual hardware mask, not a cached PCI_IO length.
    fn aperture(&mut self) -> Result<u64, &'static str>;
    fn bridge_read(&mut self, bridge: Slot, register: BridgeRegister) -> Result<u32, &'static str>;
    fn bridge_write(
        &mut self,
        bridge: Slot,
        register: BridgeRegister,
        value: u32,
    ) -> Result<(), &'static str>;
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Saved {
    pub command: u32,
    pub low: u32,
    pub high: u32,
    /// The straps as they were, once the transaction has read them.
    pub straps: Option<[u32; 2]>,
    /// BAR1's original Resizable BAR control register, once read.
    pub rebar: Option<u32>,
    /// The original range registers of every bridge the plan enlarges, in the plan's order.
    pub bridges: Vec<(Slot, BridgeWindow)>,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Applied {
    pub saved: Saved,
    pub destination: Span,
    /// What `Machine::reserve` was given, and what `restore` releases.
    pub reserved: Span,
    pub measured_bytes: u64,
    pub offered: u32,
    /// The original control and the value written to select the planned size.
    pub control: [u32; 2],
    /// Reconnect the target's firmware drivers only after a successful restore.
    pub detached: bool,
}
/// A register that did not read back as the value written to it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Mismatch {
    pub register: Register,
    pub wrote: u32,
    pub read: u32,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Failure {
    pub reason: &'static str,
    pub rollback_failed: bool,
    /// A write the register did not hold: the one `reason` is about, or a strap write that
    /// preceded a failure to select the planned size.
    pub mismatch: Option<Mismatch>,
    /// The BAR1 size measured, when it was not the planned one.
    pub measured: Option<u64>,
    /// The possible-sizes mask after programming the straps.
    pub offered: Option<u32>,
    /// The control written and its readback after a wrong measurement.
    pub control: Option<[u32; 2]>,
}

fn fail(reason: &'static str) -> Failure {
    Failure {
        reason,
        rollback_failed: false,
        mismatch: None,
        measured: None,
        offered: None,
        control: None,
    }
}

/// Why `transact` stopped.
struct Stop {
    reason: &'static str,
    mismatch: Option<Mismatch>,
    measured: Option<u64>,
    offered: Option<u32>,
    control: Option<[u32; 2]>,
}
impl From<&'static str> for Stop {
    fn from(reason: &'static str) -> Self {
        Self {
            reason,
            mismatch: None,
            measured: None,
            offered: None,
            control: None,
        }
    }
}

pub fn apply(machine: &mut impl Machine, plan: &Plan) -> Result<Applied, Failure> {
    let current = machine.snapshot().map_err(fail)?;
    validate_plan(plan, &current).map_err(|_| fail("stale or invalid deployment plan"))?;
    let target = current
        .devices
        .iter()
        .position(|d| d.slot == plan.target)
        .ok_or_else(|| fail("target disappeared"))?;
    let detached = current.devices[target].driver_count != 0;
    if detached {
        machine.detach().map_err(fail)?;
    }
    let result = apply_unbound(machine, plan, current, target, detached);
    if detached && result.as_ref().is_err_and(|error| !error.rollback_failed) {
        machine.attach();
    }
    result
}

fn apply_unbound(
    machine: &mut impl Machine,
    plan: &Plan,
    mut current: Snapshot,
    target: usize,
    detached: bool,
) -> Result<Applied, Failure> {
    if detached {
        let after = machine.snapshot().map_err(fail)?;
        let gpu = after.devices.get(target).ok_or_else(|| {
            fail("the machine differs from the diagnostic: the list of PCI devices")
        })?;
        // Stop may switch decoding off, which also makes the straps unreadable. Nothing
        // else may change, including the target's slot and its non-console status.
        let expected = &mut current.devices[target];
        expected.driver_count = 0;
        expected.command = gpu.command;
        expected.straps = gpu.straps;
        if let Some(difference) = current.difference(&after, plan.target) {
            return Err(fail(difference));
        }
        current = after;
    }
    let mut bridges = Vec::new();
    for bridge in &plan.bridges {
        let window = read_window(machine, bridge.slot).map_err(fail)?;
        // The diagnostic vouches for the range a bridge forwards now. Registers that say
        // otherwise, or that are not 64-bit, are not a bridge this plan was made for.
        let described = current
            .devices
            .iter()
            .find(|d| d.slot == bridge.slot)
            .and_then(|d| d.bridge.as_ref())
            .and_then(|b| b.prefetch);
        if described.is_none() || bridge_range(window) != described {
            return Err(fail("live bridge registers differ from diagnostic"));
        }
        bridges.push((bridge.slot, window));
    }
    let mut saved = Saved {
        command: machine.read(Register::Command).map_err(fail)?,
        low: machine.read(Register::Bar1Low).map_err(fail)?,
        high: machine.read(Register::Bar1High).map_err(fail)?,
        straps: None,
        rebar: None,
        bridges,
    };
    let gpu = &current.devices[target];
    let bar = gpu
        .bars
        .iter()
        .find(|b| b.index == 1)
        .ok_or_else(|| fail("BAR1 disappeared"))?;
    if saved.command != u32::from(gpu.command)
        || (u64::from(saved.high) << 32 | u64::from(saved.low & !15)) != bar.span.start
    {
        return Err(fail("live registers differ from diagnostic"));
    }
    // The diagnostic has the straps only when it found decoding on, and then they can be
    // read now as well.
    if let Some(straps) = gpu.straps
        && [
            machine.read(Register::Strap0).map_err(fail)?,
            machine.read(Register::Strap1).map_err(fail)?,
        ] != straps
    {
        return Err(fail("live registers differ from diagnostic"));
    }
    let reserved = plan.reserved();
    machine.reserve(reserved).map_err(fail)?;
    match transact(machine, plan, &mut saved) {
        Ok((measured_bytes, offered, control)) => Ok(Applied {
            saved,
            destination: plan.destination,
            reserved,
            measured_bytes,
            offered,
            control,
            detached,
        }),
        Err(stop) => Err(Failure {
            reason: stop.reason,
            rollback_failed: restore(machine, &saved, plan.destination, reserved).is_err(),
            mismatch: stop.mismatch,
            measured: stop.measured,
            offered: stop.offered,
            control: stop.control,
        }),
    }
}

/// Every write of `apply`. Save the straps and BAR1 control as soon as each is read so
/// `restore` knows which registers to put back even if the next write fails.
fn transact(
    machine: &mut impl Machine,
    plan: &Plan,
    saved: &mut Saved,
) -> Result<(u64, u32, [u32; 2]), Stop> {
    write_checked(machine, Register::Command, saved.command & !6)?;
    // Nearest the root first, so that no bridge forwards an address its parent does not.
    for bridge in &plan.bridges {
        widen(machine, bridge)?;
    }
    write_checked(
        machine,
        Register::Bar1High,
        (plan.destination.start >> 32) as u32,
    )?;
    write_checked(
        machine,
        Register::Bar1Low,
        plan.destination.start as u32 | (saved.low & 15),
    )?;
    // BAR0 must decode while reading and programming straps. BAR1 already points into an
    // exclusively reserved, non-overlapping destination; DMA remains disabled.
    write_checked(machine, Register::Command, (saved.command & !4) | 2)?;
    let straps = [
        machine.read(Register::Strap0)?,
        machine.read(Register::Strap1)?,
    ];
    // All ones is what a read returns when nothing answers at BAR0.
    if straps.contains(&u32::MAX) {
        return Err("BAR0 does not answer with decoding on".into());
    }
    saved.straps = Some(straps);
    let selector = plan.size.trailing_zeros() as u8 - 26;
    let change = straps::plan_bar1_straps(straps[0], straps[1], selector)
        .map_err(|_| "invalid strap size")?;
    // What a strap register reads back as is the hardware's business, the override bit
    // above all. The measurement below decides whether the size took effect; a register
    // that read back another size field is kept for the error if it did not.
    let mut unheld = None;
    if let Some(s) = change.set0 {
        unheld = unheld.or(write_strap(machine, Register::Strap0, s)?);
    }
    if let Some(s) = change.set1 {
        unheld = unheld.or(write_strap(machine, Register::Strap1, s)?);
    }
    write_checked(machine, Register::Command, saved.command & !6)?;
    let control = machine
        .read(Register::RebarControl)
        .map_err(|reason| Stop {
            mismatch: unheld,
            ..Stop::from(reason)
        })?;
    saved.rebar = Some(control);
    let offered = pci::rebar_possible_sizes(machine.read(Register::RebarSizes)?);
    // The straps change the sizes on offer. Select the size even on cards that do not
    // advertise it, and trust the BAR mask rather than the control's readback.
    let size_bit = straps::bar1_rebar_size_bit(selector).ok_or("invalid strap size")?;
    let selected = pci::with_rebar_size(control, size_bit);
    machine.write(Register::RebarControl, selected)?;
    let size = machine.aperture()?;
    if size != plan.size {
        return Err(Stop {
            reason: "hardware aperture readback mismatch",
            mismatch: unheld,
            measured: Some(size),
            offered: Some(offered),
            control: machine
                .read(Register::RebarControl)
                .ok()
                .map(|read| [selected, read]),
        });
    }
    write_checked(
        machine,
        Register::Bar1High,
        (plan.destination.start >> 32) as u32,
    )?;
    write_checked(
        machine,
        Register::Bar1Low,
        plan.destination.start as u32 | (saved.low & 15),
    )?;
    write_checked(machine, Register::Command, saved.command & !4)?;
    Ok((size, offered, [control, selected]))
}

/// Undoes `apply`, whether it finished or stopped at any write. `destination` is where
/// BAR1 was placed and `reserved` what was taken from the firmware for it.
pub fn restore(
    machine: &mut impl Machine,
    saved: &Saved,
    destination: Span,
    reserved: Span,
) -> Result<(), &'static str> {
    // Never restore the old address while the enlarged aperture still decodes there.
    // If quiescing or restoring straps fails, retain the reservation and stop.
    write_checked(machine, Register::Command, saved.command & !6).map_err(|stop| stop.reason)?;
    write_checked(
        machine,
        Register::Bar1High,
        (destination.start >> 32) as u32,
    )
    .map_err(|stop| stop.reason)?;
    write_checked(
        machine,
        Register::Bar1Low,
        destination.start as u32 | (saved.low & 15),
    )
    .map_err(|stop| stop.reason)?;
    if let Some(control) = saved.rebar {
        write_checked(machine, Register::RebarControl, control).map_err(|stop| stop.reason)?;
    }
    if let Some(straps) = saved.straps {
        write_checked(machine, Register::Command, (saved.command & !4) | 2)
            .map_err(|stop| stop.reason)?;
        write_checked(machine, Register::Strap0, straps[0]).map_err(|stop| stop.reason)?;
        write_checked(machine, Register::Strap1, straps[1]).map_err(|stop| stop.reason)?;
        write_checked(machine, Register::Command, saved.command & !6)
            .map_err(|stop| stop.reason)?;
    }
    write_checked(machine, Register::Bar1High, saved.high).map_err(|stop| stop.reason)?;
    write_checked(machine, Register::Bar1Low, saved.low).map_err(|stop| stop.reason)?;
    write_checked(machine, Register::Command, saved.command).map_err(|stop| stop.reason)?;
    // BAR1 is back inside the original ranges. Farthest from the root first, so that again
    // no bridge forwards an address its parent does not.
    for (bridge, window) in saved.bridges.iter().rev() {
        narrow(machine, *bridge, *window)?;
    }
    machine.release(reserved)
}

fn read_window(machine: &mut impl Machine, bridge: Slot) -> Result<BridgeWindow, &'static str> {
    Ok([
        machine.bridge_read(bridge, BridgeRegister::Window)?,
        machine.bridge_read(bridge, BridgeRegister::BaseUpper)?,
        machine.bridge_read(bridge, BridgeRegister::LimitUpper)?,
    ])
}

fn bridge_write_checked(
    machine: &mut impl Machine,
    bridge: Slot,
    register: BridgeRegister,
    value: u32,
) -> Result<(), &'static str> {
    machine.bridge_write(bridge, register, value)?;
    if machine.bridge_read(bridge, register)? != value {
        return Err("bridge register write readback mismatch");
    }
    Ok(())
}

/// Enlarges a bridge's range. The upper halves go first: with the old low halves they give
/// a base no higher and a limit no lower than before, so the bridge forwards everything it
/// forwarded at every step, and the devices behind it stay reachable.
pub fn widen(machine: &mut impl Machine, bridge: &BridgeRange) -> Result<(), &'static str> {
    let [window, base, limit] = bridge_window(bridge.prefetch);
    bridge_write_checked(machine, bridge.slot, BridgeRegister::BaseUpper, base)?;
    bridge_write_checked(machine, bridge.slot, BridgeRegister::LimitUpper, limit)?;
    bridge_write_checked(machine, bridge.slot, BridgeRegister::Window, window)
}

/// Returns a bridge's range to `original`. The low halves go first, for the same reason
/// `widen` writes them last: every step forwards at least the original range.
pub fn narrow(
    machine: &mut impl Machine,
    bridge: Slot,
    original: BridgeWindow,
) -> Result<(), &'static str> {
    let [window, base, limit] = original;
    bridge_write_checked(machine, bridge, BridgeRegister::Window, window)?;
    bridge_write_checked(machine, bridge, BridgeRegister::BaseUpper, base)?;
    bridge_write_checked(machine, bridge, BridgeRegister::LimitUpper, limit)
}

fn write_checked(m: &mut impl Machine, r: Register, value: u32) -> Result<(), Stop> {
    m.write(r, value)?;
    let read = m.read(r)?;
    if read != value {
        return Err(Stop {
            mismatch: Some(Mismatch {
                register: r,
                wrote: value,
                read,
            }),
            ..Stop::from("register write readback mismatch")
        });
    }
    Ok(())
}

/// Writes a strap register. Returns the write when the BAR1 size field did not read back
/// as written, which by itself stops nothing.
fn write_strap(
    m: &mut impl Machine,
    r: Register,
    strap: nvstraps_core::straps::StrapWrite,
) -> Result<Option<Mismatch>, Stop> {
    m.write(r, strap.register_value)?;
    let read = m.read(r)?;
    let field = !strap.resume_mask;
    Ok(
        (read & field != strap.register_value & field).then_some(Mismatch {
            register: r,
            wrote: strap.register_value,
            read,
        }),
    )
}
