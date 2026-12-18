import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
const [mode, file, expected] = process.argv.slice(2);
const text = readFileSync(file, "utf8");
if (mode === "diagnostic") {
  const value = JSON.parse(text);
  assert.equal(value.schema, 1);
  assert.equal(value.environment, expected);
  assert(value.devices.length > 0, "diagnostic did not enumerate any PCI devices");
  assert(value.roots.length > 0, "diagnostic did not read root configuration");
  // The physical report comes from the real census code on OVMF, the one firmware CI can run it on.
  assert.deepEqual(value.errors, []);
  assert.match(value.machine, expected === "physical" ? /^smbios-sha256:[0-9a-f]{64}$/ : /./);
  // Both censuses run on the test machine, whose root port is a bridge with 64-bit range registers.
  const port = value.devices.find((device) => device.vendor === 0x1b36 && device.bridge);
  assert(port?.bridge.prefetch && port.bridge.prefetchWide, "diagnostic did not read the root port's 64-bit prefetchable range");
  if (expected === "qemuModel") {
    const gpu = value.devices.find((device) => device.vendor === 0x10de && device.product === 0x1e84);
    assert(gpu?.driverCount >= 1, "the model GPU must have a firmware driver");
    assert.equal(gpu.console, false);
  }
  if (expected === "physical") {
    // The test machine's megasas-gen2 (1000:0079): an I/O BAR, then 64-bit BARs in registers 1-2 and 3-4.
    const raid = value.devices.find((device) => device.vendor === 0x1000 && device.product === 0x79);
    assert(raid, "diagnostic did not read the megasas-gen2 test device");
    assert.deepEqual(raid.bars.map((bar) => [bar.index, bar.memory, bar.width64]), [[0, false, false], [1, true, true], [3, true, true]]);
    for (const bar of raid.bars) {
      const address = BigInt(bar.rawLow) & (bar.memory ? ~15n : ~3n);
      assert.equal(BigInt(bar.span.start) & 0xffffffffn, address, `BAR ${bar.index} starts where its register says`);
    }
  }
} else if (mode === "plan") {
  const plan = JSON.parse(text);
  assert.equal(plan.bridges.length, 1, "the plan must extend the root port's range");
  const [bridge] = plan.bridges;
  assert(bridge.prefetch.start <= plan.destination.start && plan.destination.end <= bridge.prefetch.end, "the extended range must hold the destination");
} else if (mode === "success") {
  const range = (pattern) => text.match(new RegExp(`${pattern} (0x[0-9a-f]+\\.\\.0x[0-9a-f]+)`))?.[1];
  const [before, applied, restored] = ["before", "applied", "restored"].map((moment) => range(`EXTERNAL-MODEL: bridge ${moment}`));
  const planned = range("EXTERNAL-LOADER: bridge \\S+ forwards");
  assert(before && planned, "the loader did not report the bridge it extended");
  assert.equal(applied, planned, "the bridge's registers must hold the planned range");
  assert.notEqual(applied, before);
  assert.equal(restored, before, "the bridge's registers must return to their first values");
  assert.match(text, /EXTERNAL-LOADER: firmware drivers on the target: [1-9]\d* before, 0 after/);
  assert.match(text, /EXTERNAL-LOADER: Resizable BAR offers 0x3fc0; control 0x00000821 -> 0x00000d21/);
  assert.match(text, /EXTERNAL-LOADER: firmware drivers attached again/);
  assert.match(text, /EXTERNAL-MODEL: firmware drivers after attach: [1-9]\d*/);
  for (const marker of ["aperture readback=8589934592", "EXTERNAL-HANDOFF: real LoadImage/StartImage reached successor", "restored=Ok(())", "EXTERNAL-MODEL: shared executor and chainload PASS"]) assert(text.includes(marker), `missing: ${marker}`);
  assert(!text.includes("panic; halted"));
} else if (mode === "rejection") {
  assert(text.includes(expected), `missing rejection: ${expected}`);
  assert(!text.includes("aperture readback="), "rejected plan reached mutation success");
  assert(!text.includes("EXTERNAL-HANDOFF:"), "rejected plan reached successor");
  assert(!text.includes("firmware drivers attached again") && !text.includes("firmware drivers after attach:"), "drivers reconnected without a successful restore");
} else throw new Error("expected diagnostic, plan, success or rejection mode");
console.log(`External EFI evidence passed: ${mode}`);
