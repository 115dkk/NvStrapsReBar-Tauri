use crate::*;
use alloc::vec::Vec;

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PlanError {
    InvalidReport,
    IncompleteReport,
    NoTarget,
    UnsupportedGpu,
    ActiveDriver,
    ConsoleInUse,
    InvalidBar,
    InvalidSize,
    NoRoot,
    AmbiguousTopology,
    NoAddressSpace,
    InvalidHandoff,
    StaleSnapshot,
    InvalidPlan,
}

/// Plans BAR1 of `target` at `size`.
///
/// `decoded` holds the address ranges the operating system reports for the target's PCI root,
/// or nothing when the host could not tell. The destination is taken from free firmware MMIO
/// that lies in the root's own ranges or in `decoded`. A bridge above the target that does
/// not forward the destination yet has its prefetchable range extended to it.
pub fn make_plan(
    source: &Snapshot,
    target: Slot,
    size: u64,
    handoff: Handoff,
    decoded: &[Span],
) -> Result<Plan, PlanError> {
    validate_snapshot(source)?;
    if !valid_handoff(&handoff) {
        return Err(PlanError::InvalidHandoff);
    }
    if !size.is_power_of_two() || !(512 * 1024 * 1024..=32 * 1024 * 1024 * 1024).contains(&size) {
        return Err(PlanError::InvalidSize);
    }
    let gpu = source
        .devices
        .iter()
        .find(|d| d.slot == target)
        .ok_or(PlanError::NoTarget)?;
    if gpu.vendor != 0x10de
        || !nvstraps_core::registry::is_turing(gpu.product)
        || gpu.class >> 16 != 3
        || nvstraps_core::registry::registry_bar_size(gpu.product)
            == Some(nvstraps_core::registry::BAR_SIZE_EXCLUDED)
    {
        return Err(PlanError::UnsupportedGpu);
    }
    if gpu.console {
        return Err(PlanError::ConsoleInUse);
    }
    if gpu.driver_count != 0 {
        return Err(PlanError::ActiveDriver);
    }
    let bar0 = gpu
        .bars
        .iter()
        .find(|b| b.index == 0)
        .ok_or(PlanError::InvalidBar)?;
    let bar1 = gpu
        .bars
        .iter()
        .find(|b| b.index == 1)
        .ok_or(PlanError::InvalidBar)?;
    if !bar0.memory
        || !bar1.memory
        || !bar1.width64
        || !bar1.prefetchable
        || gpu.straps.is_none()
        || bar0.span.end - bar0.span.start < 0x101010
        || size <= bar1.span.end - bar1.span.start
    {
        return Err(PlanError::InvalidBar);
    }
    let roots: Vec<_> = source
        .roots
        .iter()
        .filter(|r| {
            r.segment == target.segment && r.first_bus <= target.bus && target.bus <= r.last_bus
        })
        .collect();
    if roots.len() != 1 {
        return Err(PlanError::NoRoot);
    }
    let mut parents: Vec<_> = source
        .devices
        .iter()
        .filter(|d| d.slot.segment == target.segment)
        .filter_map(|d| {
            d.bridge
                .as_ref()
                .filter(|b| {
                    b.secondary > d.slot.bus
                        && b.secondary <= target.bus
                        && target.bus <= b.subordinate
                })
                .map(|b| (d, b))
        })
        .collect();
    parents.sort_by_key(|(_, b)| b.secondary);
    if parents
        .first()
        .map_or(target.bus != roots[0].first_bus, |(d, _)| {
            d.slot.bus != roots[0].first_bus
        })
        || parents
            .last()
            .is_some_and(|(_, b)| b.secondary != target.bus)
    {
        return Err(PlanError::AmbiguousTopology);
    }
    for pair in parents.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if a.0.slot == b.0.slot
            || a.1.secondary != b.0.slot.bus
            || b.0.slot.bus > a.1.subordinate
            || a.1.secondary == b.1.secondary
        {
            return Err(PlanError::AmbiguousTopology);
        }
    }
    let mut ranges = Vec::new();
    for (device, bridge) in &parents {
        ranges.push((
            device.slot,
            bridge.prefetch.ok_or(PlanError::NoAddressSpace)?,
            bridge.prefetch_wide,
        ));
    }
    // What a destination, or the addresses a bridge newly forwards, must not touch: every
    // memory BAR, and the prefetchable range of every bridge that is not above the target.
    let taken: Vec<Span> = source
        .devices
        .iter()
        .flat_map(|d| d.bars.iter().filter(|b| b.memory).map(|b| b.span))
        .chain(
            source
                .devices
                .iter()
                .filter(|d| !ranges.iter().any(|(slot, ..)| *slot == d.slot))
                .filter_map(|d| d.bridge.as_ref().and_then(|b| b.prefetch)),
        )
        .collect();
    let free = |span: Span| {
        source.available_mmio.iter().any(|f| f.contains(span))
            && roots[0]
                .memory
                .iter()
                .chain(decoded)
                .any(|a| a.contains(span))
            && !taken.iter().any(|t| t.overlaps(span))
    };
    // The address space is never guessed. A destination lies in MMIO the firmware lists as
    // unallocated, and in a range that either the firmware's root report or the operating
    // system's gives to this root.
    let mut candidates = Vec::new();
    for allowed in roots[0].memory.iter().chain(decoded) {
        for available in &source.available_mmio {
            let Some(span) = allowed.intersection(*available).and_then(|s| {
                s.intersection(Span {
                    start: 1 << 32,
                    end: u64::MAX,
                })
            }) else {
                continue;
            };
            candidates.extend(lowest(span, size, &taken));
            candidates.extend(highest(span, size, &taken));
        }
    }
    let mut best: Option<(u64, Span, Vec<BridgeRange>)> = None;
    for candidate in candidates {
        let Some(bridges) = extend(&ranges, candidate, &free) else {
            continue;
        };
        let cost = bridges
            .last()
            .map_or(0, |bridge| bridge.added.end - bridge.added.start);
        if best
            .as_ref()
            .is_none_or(|(least, span, _)| (cost, candidate.start) < (*least, span.start))
        {
            best = Some((cost, candidate, bridges));
        }
    }
    let (_, destination, bridges) = best.ok_or(PlanError::NoAddressSpace)?;
    Ok(Plan {
        schema: SCHEMA,
        source: source.clone(),
        source_sha256: snapshot_digest(source).map_err(|_| PlanError::InvalidReport)?,
        target,
        size,
        destination,
        handoff,
        decoded: decoded.to_vec(),
        bridges,
    })
}

/// The lowest span of `size`, aligned to `size`, in `within` that overlaps nothing in `taken`.
fn lowest(within: Span, size: u64, taken: &[Span]) -> Option<Span> {
    let mut base = within.start.checked_add(size - 1)? & !(size - 1);
    loop {
        let candidate = Span::from_size(base, size).filter(|s| within.contains(*s))?;
        let Some(end) = taken
            .iter()
            .filter(|t| t.overlaps(candidate))
            .map(|t| t.end)
            .max()
        else {
            return Some(candidate);
        };
        base = end.checked_add(size - 1)? & !(size - 1);
    }
}

/// The highest such span.
fn highest(within: Span, size: u64, taken: &[Span]) -> Option<Span> {
    let mut base = within.end.checked_sub(size)? & !(size - 1);
    loop {
        let candidate = Span::from_size(base, size).filter(|s| within.contains(*s))?;
        let Some(start) = taken
            .iter()
            .filter(|t| t.overlaps(candidate))
            .map(|t| t.start)
            .min()
        else {
            return Some(candidate);
        };
        base = start.checked_sub(size)? & !(size - 1);
    }
}

/// The bridges that must grow for `destination` to be forwarded, the one nearest the root
/// first, or `None` when one of them cannot.
///
/// A bridge forwards one range, so a destination outside it is reached by extending the
/// range across everything in between. That is allowed only when all of it is `free`.
fn extend(
    ranges: &[(Slot, Span, bool)],
    destination: Span,
    free: &impl Fn(Span) -> bool,
) -> Option<Vec<BridgeRange>> {
    const MEBIBYTE: u64 = 1 << 20;
    let mut bridges = Vec::new();
    for (slot, range, wide) in ranges {
        if range.contains(destination) {
            // A bridge nearer the root has grown past this one, which cannot be.
            if !bridges.is_empty() {
                return None;
            }
            continue;
        }
        let added = if destination.end <= range.start {
            Span {
                start: destination.start,
                end: range.start,
            }
        } else if range.end <= destination.start {
            Span {
                start: range.end,
                end: destination.end,
            }
        } else {
            return None;
        };
        let prefetch = Span {
            start: range.start.min(destination.start),
            end: range.end.max(destination.end),
        };
        if !wide
            || !prefetch.start.is_multiple_of(MEBIBYTE)
            || !prefetch.end.is_multiple_of(MEBIBYTE)
            || !free(added)
        {
            return None;
        }
        bridges.push(BridgeRange {
            slot: *slot,
            prefetch,
            added,
        });
    }
    Some(bridges)
}

pub fn validate_plan(plan: &Plan, current: &Snapshot) -> Result<(), PlanError> {
    if plan.schema != SCHEMA
        || snapshot_digest(current).map_err(|_| PlanError::InvalidReport)? != plan.source_sha256
        || current != &plan.source
    {
        return Err(PlanError::StaleSnapshot);
    }
    let expected = make_plan(
        current,
        plan.target,
        plan.size,
        plan.handoff.clone(),
        &plan.decoded,
    )?;
    if &expected != plan {
        return Err(PlanError::InvalidPlan);
    }
    Ok(())
}

pub fn valid_handoff(h: &Handoff) -> bool {
    h.path.starts_with('\\')
        && h.path.to_ascii_lowercase().ends_with(".efi")
        && h.path.len() <= 240
        && !h.path.contains('/')
        && !h.path.contains(':')
        && !h.path.contains("..")
        && !h.path.contains('\0')
        && h.sha256 != [0; 32]
}

pub fn validate_snapshot(s: &Snapshot) -> Result<(), PlanError> {
    if s.schema != SCHEMA
        || s.machine.is_empty()
        || s.firmware.is_empty()
        || s.machine.len() > 1024
        || s.firmware.len() > 1024
        || s.devices.len() > 1024
        || s.roots.len() > 64
        || s.available_mmio.len() > 4096
    {
        return Err(PlanError::InvalidReport);
    }
    if !s.errors.is_empty() || !s.enumeration_complete {
        return Err(PlanError::IncompleteReport);
    }
    for (i, d) in s.devices.iter().enumerate() {
        if d.slot.device > 31
            || d.slot.function > 7
            || d.bars.len() > 6
            || s.devices[..i].iter().any(|x| x.slot == d.slot)
        {
            return Err(PlanError::InvalidReport);
        }
        for (j, b) in d.bars.iter().enumerate() {
            if b.index > 5
                || !b.span.valid()
                || d.bars[..j].iter().any(|x| x.index == b.index)
                || !(b.span.end - b.span.start).is_power_of_two()
                || !b.span.start.is_multiple_of(b.span.end - b.span.start)
                || (b.width64 && (!b.memory || b.index == 5))
            {
                return Err(PlanError::InvalidReport);
            }
        }
    }
    if s.available_mmio.iter().any(|s| !s.valid())
        || s.roots.iter().any(|r| {
            r.first_bus > r.last_bus || r.memory.len() > 256 || r.memory.iter().any(|s| !s.valid())
        })
    {
        return Err(PlanError::InvalidReport);
    }
    Ok(())
}
