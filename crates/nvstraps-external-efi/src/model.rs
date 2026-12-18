//! A synthetic Turing GPU on a real machine. Debug-only; run from disk on a real OVMF.
//!
//! The GPU is invented behind a real bridge, so a plan made for it changes that bridge's
//! registers on real firmware. An EHCI controller stands in for the GPU's driver binding.
use alloc::vec;
use nvstraps_external::{
    execute::{BridgeRegister, Machine, Register},
    *,
};

use crate::native::{Bridges, NativeMachine};

struct Census {
    source: Snapshot,
    stand_in: Slot,
    port: Slot,
    bar1: u64,
}
impl Census {
    fn read() -> Result<Self, &'static str> {
        const BAR1: u64 = 256 << 20;
        let mut source = crate::native::capture();
        source.environment = Environment::QemuModel;
        // The identity is the model's own, so a machine without the record it is taken from
        // can still run the model.
        source.machine = "QEMU synthetic Turing model v2".into();
        source.errors.retain(|error| !error.contains("SMBIOS"));
        let mut ports = source.devices.iter().filter_map(|device| {
            let bridge = device.bridge.as_ref()?;
            (bridge.prefetch_wide == Some(true)).then_some((
                device.slot,
                bridge.prefetch?,
                bridge.secondary,
            ))
        });
        let (port, range, bus) = ports
            .next()
            .ok_or("model needs a bridge with a 64-bit prefetchable range")?;
        if ports.next().is_some() {
            return Err("model needs exactly one such bridge");
        }
        let index = source
            .devices
            .iter()
            .position(|device| device.slot.bus == 0 && device.class == 0x0c0320)
            .ok_or("model needs an EHCI controller on the root bus")?;
        let stand_in = source.devices.remove(index);
        let bar1 = Span::from_size(range.start, BAR1)
            .filter(|span| range.contains(*span) && range.start.is_multiple_of(BAR1))
            .ok_or("model bridge range cannot hold BAR1")?;
        if source
            .devices
            .iter()
            .any(|device| device.slot.segment == port.segment && device.slot.bus == bus)
        {
            return Err("model bridge already has a device behind it");
        }
        source.devices.push(Device {
            slot: Slot {
                segment: port.segment,
                bus,
                device: 0,
                function: 0,
            },
            vendor: 0x10de,
            product: 0x1e84,
            subsystem: 0x1234,
            class: 0x030000,
            // Keep the synthetic GPU's decoding off until the transaction reads its straps.
            command: 0,
            bars: vec![
                Bar {
                    index: 0,
                    span: Span {
                        start: 0xc0000000,
                        end: 0xc1000000,
                    },
                    memory: true,
                    prefetchable: false,
                    width64: false,
                    raw_low: 0xc0000000,
                },
                Bar {
                    index: 1,
                    span: bar1,
                    memory: true,
                    prefetchable: true,
                    width64: true,
                    raw_low: bar1.start as u32 | 12,
                },
            ],
            bridge: None,
            driver_count: stand_in.driver_count,
            console: stand_in.console,
            straps: None,
        });
        source.devices.sort_by_key(|device| device.slot);
        Ok(Self {
            source,
            stand_in: stand_in.slot,
            port,
            bar1: bar1.start,
        })
    }
}

pub struct Model {
    pub source: Snapshot,
    regs: [u32; 5],
    hardware: NativeMachine,
    reserved: bool,
    pub fail_writes: bool,
    writes: usize,
}
impl Model {
    pub fn new() -> Result<Self, &'static str> {
        let census = Census::read()?;
        Ok(Self {
            regs: [
                0,
                census.bar1 as u32 | 12,
                (census.bar1 >> 32) as u32,
                0x80008000,
                0x80000000,
            ],
            hardware: NativeMachine::open(census.stand_in, Bridges::open([census.port])?)?,
            source: census.source,
            reserved: false,
            fail_writes: false,
            writes: 0,
        })
    }
}
fn index(r: Register) -> usize {
    match r {
        Register::Command => 0,
        Register::Bar1Low => 1,
        Register::Bar1High => 2,
        Register::Strap0 => 3,
        Register::Strap1 => 4,
    }
}
impl Machine for Model {
    fn snapshot(&mut self) -> Result<Snapshot, &'static str> {
        Ok(Census::read()?.source)
    }
    fn detach(&mut self) -> Result<(), &'static str> {
        self.hardware.detach()
    }
    fn attach(&mut self) {
        self.hardware.attach();
        if let Ok(count) = self.hardware.driver_count() {
            uefi::println!("EXTERNAL-MODEL: firmware drivers after attach: {count}");
        }
    }
    fn reserve(&mut self, _: Span) -> Result<(), &'static str> {
        if self.reserved {
            return Err("model already reserved");
        }
        self.reserved = true;
        Ok(())
    }
    fn release(&mut self, _: Span) -> Result<(), &'static str> {
        self.reserved = false;
        Ok(())
    }
    fn read(&mut self, r: Register) -> Result<u32, &'static str> {
        // The straps are behind BAR0, which answers only while memory decoding is on.
        if matches!(r, Register::Strap0 | Register::Strap1) && self.regs[0] & 2 == 0 {
            return Ok(u32::MAX);
        }
        Ok(self.regs[index(r)])
    }
    fn write(&mut self, r: Register, v: u32) -> Result<(), &'static str> {
        self.writes += 1;
        if self.fail_writes && self.writes >= 3 {
            return Err("model permanent write failure");
        }
        self.regs[index(r)] = v;
        Ok(())
    }
    fn aperture(&mut self) -> Result<u64, &'static str> {
        if self.regs[0] & 6 != 0 {
            return Err("model decoding still active");
        }
        Ok((64_u64 << 20) << (((self.regs[3] >> 14) & 3) + ((self.regs[4] >> 20) & 7)))
    }
    // The bridge is real, and so are these reads and writes.
    fn bridge_read(&mut self, bridge: Slot, r: BridgeRegister) -> Result<u32, &'static str> {
        self.hardware.bridge_read(bridge, r)
    }
    fn bridge_write(
        &mut self,
        bridge: Slot,
        r: BridgeRegister,
        value: u32,
    ) -> Result<(), &'static str> {
        self.hardware.bridge_write(bridge, r, value)
    }
}
