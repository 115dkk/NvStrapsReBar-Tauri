use alloc::{format, string::String, vec, vec::Vec};
use core::{fmt::Write as _, time::Duration};
use nvstraps_external::{
    execute::{self, Machine},
    *,
};
use uefi::{
    CString16, Handle, Status,
    boot::{self, LoadImageSource},
    proto::{
        device_path::{
            DevicePath,
            build::{DevicePathBuilder, media::FilePath},
        },
        media::{
            file::{Directory, File, FileAttribute, FileInfo, FileMode},
            fs::SimpleFileSystem,
        },
    },
};

#[cfg(feature = "qemu-model")]
pub fn handoff_probe() -> Status {
    let _ = uefi::helpers::init();
    uefi::println!("EXTERNAL-HANDOFF: real LoadImage/StartImage reached successor");
    Status::SUCCESS
}

fn read_file(handle: Handle, path: &str, limit: usize) -> Result<Vec<u8>, &'static str> {
    let path = CString16::try_from(path).map_err(|_| "invalid UCS-2 path")?;
    let mut fs = crate::native::open::<SimpleFileSystem>(handle)?;
    let mut root = fs.open_volume().map_err(|_| "open volume failed")?;
    let mut file = root
        .open(&path, FileMode::Read, FileAttribute::empty())
        .map_err(|_| "open file failed")?
        .into_regular_file()
        .ok_or("not a regular file")?;
    let info = file
        .get_boxed_info::<FileInfo>()
        .map_err(|_| "file metadata unavailable")?;
    let len = usize::try_from(info.file_size()).map_err(|_| "file too large")?;
    if len > limit {
        return Err("file exceeds size limit");
    }
    let mut bytes = vec![0; len];
    let mut at = 0;
    while at < len {
        let n = file
            .read(&mut bytes[at..])
            .map_err(|_| "file read failed")?;
        if n == 0 {
            return Err("short file read");
        }
        at += n;
    }
    Ok(bytes)
}

fn own_device() -> Result<Handle, &'static str> {
    crate::native::open::<uefi::proto::loaded_image::LoadedImage>(boot::image_handle())?
        .device()
        .ok_or("image device absent")
}

fn ensure_directory(root: &mut Directory, path: &str) -> Result<(), &'static str> {
    let path = CString16::try_from(path).map_err(|_| "invalid directory path")?;
    root.open(&path, FileMode::CreateReadWrite, FileAttribute::DIRECTORY)
        .map_err(|_| "create output directory failed")?
        .into_directory()
        .ok_or("output path is not a directory")?;
    Ok(())
}

fn ensure_output_folder(device: Handle) -> Result<(), &'static str> {
    let mut fs = crate::native::open::<SimpleFileSystem>(device)?;
    let mut root = fs.open_volume().map_err(|_| "open output volume failed")?;
    ensure_directory(&mut root, "\\EFI")?;
    ensure_directory(&mut root, FOLDER)
}

fn write_new(path: &str, bytes: &[u8]) -> Result<(), &'static str> {
    let device = own_device()?;
    let path16 = CString16::try_from(path).map_err(|_| "invalid output path")?;
    let mut fs = crate::native::open::<SimpleFileSystem>(device)?;
    let mut root = fs.open_volume().map_err(|_| "open output volume failed")?;
    let mut file = root
        .open(&path16, FileMode::CreateReadWrite, FileAttribute::empty())
        .map_err(|_| "create output failed")?
        .into_regular_file()
        .ok_or("output is not a file")?;
    file.write(bytes).map_err(|_| "output write failed")?;
    file.flush().map_err(|_| "output flush failed")?;
    drop(file);
    drop(root);
    drop(fs);
    if read_file(device, path, MAX_REPORT_BYTES)? != bytes {
        return Err("output readback mismatch");
    }
    Ok(())
}

fn save_new(path: &str, bytes: &[u8]) -> Result<(), &'static str> {
    let device = own_device()?;
    ensure_output_folder(device)?;
    if let Ok(old) = read_file(device, path, MAX_REPORT_BYTES) {
        return if old == bytes {
            Ok(())
        } else {
            Err("output already exists with different contents")
        };
    }
    let path16 = CString16::try_from(path).map_err(|_| "invalid output path")?;
    let mut fs = crate::native::open::<SimpleFileSystem>(device)?;
    let mut root = fs.open_volume().map_err(|_| "open output volume failed")?;
    // A successful open, including a directory, always constitutes an existing output.
    match root.open(&path16, FileMode::Read, FileAttribute::empty()) {
        Ok(_) => return Err("output already exists"),
        Err(error) if error.status() == Status::NOT_FOUND => {}
        Err(_) => return Err("output existence check failed"),
    }
    drop(root);
    drop(fs);
    write_new(path, bytes)
}

fn delete_file(path: &str) -> Result<(), &'static str> {
    let device = own_device()?;
    let path = CString16::try_from(path).map_err(|_| "invalid delete path")?;
    let mut fs = crate::native::open::<SimpleFileSystem>(device)?;
    let mut root = fs.open_volume().map_err(|_| "open output volume failed")?;
    match root.open(&path, FileMode::ReadWrite, FileAttribute::empty()) {
        Ok(file) => file.delete().map_err(|_| "output deletion failed"),
        Err(error) if error.status() == Status::NOT_FOUND => Ok(()),
        Err(_) => Err("output open for deletion failed"),
    }
}

fn save_replace(path: &str, bytes: &[u8]) -> Result<(), &'static str> {
    ensure_output_folder(own_device()?)?;
    delete_file(path)?;
    write_new(path, bytes)
}

fn write_last_error(program: &str, reason: &str) {
    let contents = format!("schema=1\nprogram={program}\nreason={reason}\n");
    let _ = save_replace(LAST_ERROR, contents.as_bytes());
}

fn clear_last_error() {
    let _ = delete_file(LAST_ERROR);
}

pub fn diagnostic() -> Status {
    if uefi::helpers::init().is_err() {
        return Status::ABORTED;
    }
    uefi::println!("EXTERNAL-DIAGNOSTIC: start; PCI and firmware state read-only");
    #[cfg(not(feature = "qemu-model"))]
    let snapshot = crate::native::capture();
    #[cfg(feature = "qemu-model")]
    let snapshot = match crate::model::Model::new() {
        Ok(model) => model.source,
        Err(error) => {
            write_last_error("diagnostic", error);
            uefi::println!("EXTERNAL-DIAGNOSTIC: {error}");
            return Status::ABORTED;
        }
    };
    for error in &snapshot.errors {
        uefi::println!("EXTERNAL-DIAGNOSTIC: incomplete: {error}");
    }
    match serde_json::to_vec_pretty(&snapshot)
        .map_err(|_| "diagnostic encoding failed")
        .and_then(|bytes| save_replace(REPORT, &bytes))
    {
        Ok(()) => {
            clear_last_error();
            uefi::println!(
                "EXTERNAL-DIAGNOSTIC: saved \\EFI\\NvStraps\\diagnostic.json; returning to the firmware boot order in 5 seconds"
            );
            boot::stall(Duration::from_secs(5));
            Status::SUCCESS
        }
        Err(error) => {
            write_last_error("diagnostic", error);
            uefi::println!("EXTERNAL-DIAGNOSTIC: {error}");
            boot::stall(Duration::from_secs(10));
            Status::ABORTED
        }
    }
}

fn prepare_handoff(handoff: &Handoff) -> Result<Handle, &'static str> {
    let mut candidate = None;
    for handle in crate::native::handles::<SimpleFileSystem>()? {
        let Ok(bytes) = read_file(handle, &handoff.path, 32 * 1024 * 1024) else {
            continue;
        };
        if digest(&bytes) != handoff.sha256 {
            continue;
        }
        if candidate.is_some() {
            return Err("ambiguous successor: multiple matching volumes");
        }
        candidate = Some((handle, bytes));
    }
    let (handle, bytes) = candidate.ok_or("pinned successor missing or changed")?;
    let path = CString16::try_from(handoff.path.as_str()).map_err(|_| "invalid successor path")?;
    let device = crate::native::open::<DevicePath>(handle)?;
    let mut storage = Vec::new();
    let file_path = DevicePathBuilder::with_vec(&mut storage)
        .push(&FilePath { path_name: &path })
        .map_err(|_| "successor path build failed")?
        .finalize()
        .map_err(|_| "successor path finalization failed")?;
    let full = device
        .append_path(file_path)
        .map_err(|_| "device path append failed")?;
    boot::load_image(
        boot::image_handle(),
        LoadImageSource::FromBuffer {
            buffer: &bytes,
            file_path: Some(&full),
        },
    )
    .map_err(|_| "successor LoadImage/authentication failed")
}

fn hash_hex(hash: &[u8; 32]) -> String {
    let mut value = String::with_capacity(64);
    for byte in hash {
        let _ = write!(value, "{byte:02x}");
    }
    value
}

/// Prints what each bridge of the plan forwards right now, read from its registers.
#[cfg(feature = "qemu-model")]
fn print_bridges(machine: &mut impl Machine, plan: &Plan, moment: &str) {
    use execute::BridgeRegister::{BaseUpper, LimitUpper, Window};
    for bridge in &plan.bridges {
        let window = [Window, BaseUpper, LimitUpper]
            .map(|register| machine.bridge_read(bridge.slot, register).unwrap_or(0));
        match execute::bridge_range(window) {
            Some(range) => uefi::println!(
                "EXTERNAL-MODEL: bridge {moment} {:#x}..{:#x}",
                range.start,
                range.end
            ),
            None => uefi::println!("EXTERNAL-MODEL: bridge {moment} unreadable"),
        }
    }
}

fn undo(machine: &mut impl Machine, applied: &execute::Applied) -> Result<(), &'static str> {
    execute::restore(
        machine,
        &applied.saved,
        applied.destination,
        applied.reserved,
    )?;
    if applied.detached {
        machine.attach();
        uefi::println!("EXTERNAL-LOADER: firmware drivers attached again");
    }
    Ok(())
}

fn run() -> Result<(), String> {
    let bytes = read_file(own_device()?, PLAN, MAX_REPORT_BYTES)?;
    let plan: Plan = serde_json::from_slice(&bytes).map_err(|_| "invalid plan JSON")?;
    #[cfg(not(feature = "qemu-model"))]
    let mut machine = {
        if plan.source.environment != Environment::Physical {
            return Err("test plan rejected by production loader".into());
        }
        crate::native::NativeMachine::new(&plan)?
    };
    #[cfg(feature = "qemu-model")]
    let mut machine = {
        let mut model = crate::model::Model::new()?;
        model.fail_writes = read_file(own_device()?, "\\EFI\\NvStraps\\model-fault.txt", 64)
            .is_ok_and(|value| value == b"permanent-write-failure");
        model
    };
    let current = machine.snapshot()?;
    validate_plan(&plan, &current).map_err(|_| {
        plan.source
            .difference(&current, plan.target)
            .unwrap_or("the machine differs from the diagnostic: the plan no longer fits it")
    })?;
    let next = prepare_handoff(&plan.handoff)?;
    uefi::println!(
        "EXTERNAL-LOADER: successor authenticated; target={:?} environment={:?}",
        plan.target,
        plan.source.environment
    );
    #[cfg(feature = "qemu-model")]
    print_bridges(&mut machine, &plan, "before");
    let applied = match execute::apply(&mut machine, &plan) {
        Ok(receipt) => receipt,
        Err(error) => {
            let _ = boot::unload_image(next);
            uefi::println!(
                "EXTERNAL-LOADER: failed={} rollback_failed={}",
                error.reason,
                error.rollback_failed
            );
            if error.rollback_failed {
                halt_failed_restore();
            }
            // The register and both values, for whoever reads last-error.txt.
            let mut reason = String::from(error.reason);
            if let Some(bytes) = error.measured {
                let _ = write!(reason, ": BAR1 measured {bytes} bytes");
            }
            if let Some(mismatch) = error.mismatch {
                let _ = write!(
                    reason,
                    ": {:?} wrote {:#010x} read {:#010x}",
                    mismatch.register, mismatch.wrote, mismatch.read
                );
            }
            if let Some(offered) = error.offered {
                let _ = write!(reason, ": Resizable BAR offers {offered:#x}");
            }
            if let Some([wrote, read]) = error.control {
                let _ = write!(reason, ": control wrote {wrote:#010x} read {read:#010x}");
            }
            return Err(reason);
        }
    };
    if applied.detached {
        let before = current
            .devices
            .iter()
            .find(|device| device.slot == plan.target)
            .map_or(0, |device| device.driver_count);
        uefi::println!("EXTERNAL-LOADER: firmware drivers on the target: {before} before, 0 after");
    }
    clear_last_error();
    let [old, new] = applied.control;
    uefi::println!(
        "EXTERNAL-LOADER: Resizable BAR offers {:#x}; control {old:#010x} -> {new:#010x}",
        applied.offered
    );
    uefi::println!(
        "EXTERNAL-LOADER: aperture readback={} base={:#x}",
        applied.measured_bytes,
        applied.destination.start
    );
    for bridge in &plan.bridges {
        uefi::println!(
            "EXTERNAL-LOADER: bridge {:02x}:{:02x}.{:x} forwards {:#x}..{:#x}",
            bridge.slot.bus,
            bridge.slot.device,
            bridge.slot.function,
            bridge.prefetch.start,
            bridge.prefetch.end
        );
    }
    #[cfg(feature = "qemu-model")]
    print_bridges(&mut machine, &plan, "applied");
    let receipt = format!(
        "schema=1\nenvironment={:?}\nsource={}\ntarget={:04x}:{:02x}:{:02x}.{:x}\nsizeBytes={}\nbar1Base={:#x}\nmeasuredBytes={}\nphase=before-handoff\n",
        plan.source.environment,
        hash_hex(&plan.source_sha256),
        plan.target.segment,
        plan.target.bus,
        plan.target.device,
        plan.target.function,
        plan.size,
        applied.destination.start,
        applied.measured_bytes
    );
    let receipt_hash = digest(receipt.as_bytes());
    let name = format!(
        "{RECEIPT_PREFIX}{:02x}{:02x}{:02x}{:02x}{RECEIPT_SUFFIX}",
        receipt_hash[0], receipt_hash[1], receipt_hash[2], receipt_hash[3]
    );
    if let Err(error) = save_new(&name, receipt.as_bytes()) {
        let rollback = undo(&mut machine, &applied);
        let _ = boot::unload_image(next);
        uefi::println!("EXTERNAL-LOADER: receipt failure; rollback={rollback:?}");
        if rollback.is_err() {
            halt_failed_restore();
        }
        return Err(error.into());
    }
    let result = boot::start_image(next);
    // A successor normally never returns. Returning to firmware must undo our
    // change before exposing the pre-existing PCI_IO resource descriptions again.
    let rollback = undo(&mut machine, &applied);
    let _ = boot::unload_image(next);
    uefi::println!("EXTERNAL-LOADER: successor returned={result:?}; restored={rollback:?}");
    #[cfg(feature = "qemu-model")]
    print_bridges(&mut machine, &plan, "restored");
    if rollback.is_err() {
        halt_failed_restore();
    }
    #[cfg(feature = "qemu-model")]
    {
        if result.is_ok() {
            uefi::println!(
                "EXTERNAL-MODEL: shared executor and chainload PASS; no physical GPU proof"
            );
            // The debug-only CI payload is the removable-media boot target. Returning
            // SUCCESS opens OVMF's setup UI; shut down the test VM after verified undo.
            uefi::runtime::reset(uefi::runtime::ResetType::SHUTDOWN, Status::SUCCESS, None);
        }
    }
    Err("successor returned instead of booting".into())
}

pub fn loader() -> Status {
    if uefi::helpers::init().is_err() {
        return Status::ABORTED;
    }
    match run() {
        Ok(()) => Status::SUCCESS,
        Err(error) => {
            write_last_error("loader", &error);
            uefi::println!("EXTERNAL-LOADER: stopped: {error}");
            boot::stall(Duration::from_secs(5));
            Status::ABORTED
        }
    }
}

fn halt_failed_restore() -> ! {
    uefi::println!(
        "EXTERNAL-LOADER: RESTORE FAILED; halted before firmware fallback; cold power-off required"
    );
    loop {
        core::hint::spin_loop();
    }
}
