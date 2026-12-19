use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use thiserror::Error;

use crate::{
    BoardPath, DeploymentPlan, DeploymentWorkflow, FirmwareFingerprint, FirmwareInstallMethod,
    FirmwareInstallRoute, MachineIdentity, MachineProfile, PlanError, ProfileError,
    RecoveryCapability, RecoveryMethod, Sha256Digest, StepId,
};

static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug)]
pub struct DeploymentStore {
    root: PathBuf,
}

#[derive(Clone, Debug)]
pub struct ProvisionedDeployment {
    pub profile: MachineProfile,
    pub plan: DeploymentPlan,
    pub original_firmware_path: PathBuf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ArtifactKind {
    RustDriverFfs,
    LegacyPatchedFirmware,
    PatchedFirmware,
    LegacyPatchReceipt,
    FirmwareInjectionReceipt,
}

impl ArtifactKind {
    fn file_name(self) -> &'static str {
        match self {
            Self::RustDriverFfs => "rust-driver.ffs",
            Self::LegacyPatchedFirmware => "legacy-patched-firmware.bin",
            Self::PatchedFirmware => "patched-firmware.bin",
            Self::LegacyPatchReceipt => "legacy-patch-receipt.json",
            Self::FirmwareInjectionReceipt => "firmware-injection-receipt.json",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredArtifact {
    pub kind: ArtifactKind,
    pub path: PathBuf,
    pub byte_length: u64,
    pub sha256: Sha256Digest,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PackageFilePurpose {
    PatchedFirmware,
    OriginalRecoveryFirmware,
    MachineProfile,
    DeploymentPlan,
    LegacyPatchReceipt,
    FirmwareInjectionReceipt,
    OperatorInstructions,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeploymentPackageFile {
    pub relative_path: String,
    pub purpose: PackageFilePurpose,
    pub byte_length: u64,
    pub sha256: Sha256Digest,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeploymentPackageManifest {
    pub schema_version: u8,
    pub profile_id: String,
    pub board_path: BoardPath,
    pub machine: MachineIdentity,
    pub original_firmware: FirmwareFingerprint,
    pub patched_firmware: FirmwareFingerprint,
    pub recovery: RecoveryCapability,
    pub firmware_install: FirmwareInstallRoute,
    pub plan_revision: u32,
    pub files: Vec<DeploymentPackageFile>,
    pub manual_gates: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeploymentPackageReceipt {
    pub package_path: PathBuf,
    pub manifest: DeploymentPackageManifest,
    pub manifest_sha256: Sha256Digest,
    pub checksums_sha256: Sha256Digest,
    pub recovery_shortcut: Option<RecoveryShortcut>,
}

/// A byte-identical copy of the preserved original firmware written next to the
/// package under the vendor's recovery file name (for example `MSI.ROM` for the
/// MSI Flash BIOS Button). It is not part of the package manifest because it
/// lives outside the package folder; its bytes equal `recovery/original-firmware.bin`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryShortcut {
    pub path: PathBuf,
    pub file_name: String,
    pub byte_length: u64,
    pub sha256: Sha256Digest,
    /// True when the export destination is the root of a volume, where vendor
    /// recovery buttons look for the file.
    pub at_volume_root: bool,
}

impl DeploymentStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn provision_profile(
        &self,
        profile: &MachineProfile,
        source_firmware: impl AsRef<Path>,
    ) -> Result<ProvisionedDeployment, StoreError> {
        profile.validate()?;
        let source_firmware = source_firmware.as_ref();
        let inspected = crate::FirmwareFingerprint::inspect(source_firmware)?;
        if inspected.byte_length != profile.original_firmware.byte_length
            || inspected.sha256 != profile.original_firmware.sha256
        {
            return Err(StoreError::FirmwareChanged);
        }

        self.save_profile(profile)?;
        let original_firmware_path = self.original_firmware_path(&profile.profile_id)?;
        copy_new_verified(
            source_firmware,
            &original_firmware_path,
            &profile.original_firmware.sha256,
        )?;

        let plan = match self.load_plan(profile) {
            Ok(plan) => plan,
            Err(StoreError::MissingPlan(_)) => {
                let plan = DeploymentPlan::for_profile(profile)?;
                self.save_plan(profile, &plan)?;
                plan
            }
            Err(error) => return Err(error),
        };
        let mut workflow = DeploymentWorkflow::from_plan(self, profile, plan)?;
        for (step, value) in [
            (StepId::VerifyProfile, profile.profile_id.as_str()),
            (
                StepId::ConfirmRecovery,
                profile.recovery.method.evidence_value(),
            ),
            (
                StepId::PreserveOriginalFirmware,
                profile.original_firmware.sha256.as_str(),
            ),
        ] {
            if !workflow.plan().is_step_completed(step) {
                workflow.record_step(step, value)?;
            }
        }
        let plan = workflow.into_plan();

        Ok(ProvisionedDeployment {
            profile: profile.clone(),
            plan,
            original_firmware_path,
        })
    }

    pub fn save_profile(&self, profile: &MachineProfile) -> Result<(), StoreError> {
        profile.validate()?;
        let path = self.profile_path(&profile.profile_id)?;
        write_json_once(&path, profile)
    }

    pub fn load_profile(&self, profile_id: &str) -> Result<MachineProfile, StoreError> {
        let path = self.profile_path(profile_id)?;
        let profile: MachineProfile = read_json(&path)?;
        profile.validate()?;
        if profile.profile_id != profile_id {
            return Err(StoreError::ProfilePathMismatch);
        }
        Ok(profile)
    }

    pub fn delete_profile(&self, profile_id: &str) -> Result<(), StoreError> {
        validate_profile_id(profile_id)?;
        let profile_path = self
            .root
            .join("profiles")
            .join(format!("{profile_id}.json"));
        let plan_directory = self.root.join("plans").join(profile_id);
        let artifact_directory = self.root.join("artifacts").join(profile_id);

        fs::remove_file(&profile_path).map_err(|source| StoreError::Io {
            path: profile_path,
            source,
        })?;
        for directory in [plan_directory, artifact_directory] {
            match fs::remove_dir_all(&directory) {
                Ok(()) => {}
                Err(source) if source.kind() == io::ErrorKind::NotFound => {}
                Err(source) => {
                    return Err(StoreError::Io {
                        path: directory,
                        source,
                    });
                }
            }
        }
        Ok(())
    }

    pub fn list_profiles(&self) -> Result<Vec<MachineProfile>, StoreError> {
        let directory = self.root.join("profiles");
        if !directory.exists() {
            return Ok(Vec::new());
        }
        let mut profiles = Vec::new();
        for entry in fs::read_dir(&directory).map_err(|source| StoreError::Io {
            path: directory.clone(),
            source,
        })? {
            let entry = entry.map_err(|source| StoreError::Io {
                path: directory.clone(),
                source,
            })?;
            let path = entry.path();
            if path.extension().and_then(|value| value.to_str()) != Some("json") {
                continue;
            }
            let profile: MachineProfile = read_json(&path)?;
            profile.validate()?;
            if path.file_stem().and_then(|value| value.to_str())
                != Some(profile.profile_id.as_str())
            {
                return Err(StoreError::ProfilePathMismatch);
            }
            profiles.push(profile);
        }
        profiles.sort_by(|left, right| left.profile_id.cmp(&right.profile_id));
        Ok(profiles)
    }

    pub fn save_plan(
        &self,
        profile: &MachineProfile,
        plan: &DeploymentPlan,
    ) -> Result<(), StoreError> {
        plan.validate_for(profile)?;
        let path = self.plan_path(&profile.profile_id, plan.revision)?;
        write_json_once(&path, plan)
    }

    pub fn load_plan(&self, profile: &MachineProfile) -> Result<DeploymentPlan, StoreError> {
        profile.validate()?;
        let directory = self.plan_directory(&profile.profile_id)?;
        if !directory.exists() {
            return Err(StoreError::MissingPlan(profile.profile_id.clone()));
        }
        let mut latest: Option<DeploymentPlan> = None;
        for entry in fs::read_dir(&directory).map_err(|source| StoreError::Io {
            path: directory.clone(),
            source,
        })? {
            let entry = entry.map_err(|source| StoreError::Io {
                path: directory.clone(),
                source,
            })?;
            let path = entry.path();
            if path.extension().and_then(|value| value.to_str()) != Some("json") {
                continue;
            }
            let plan: DeploymentPlan = read_json(&path)?;
            plan.validate_for(profile)?;
            let path_revision = path
                .file_stem()
                .and_then(|value| value.to_str())
                .and_then(|value| value.parse::<u32>().ok())
                .ok_or_else(|| StoreError::InvalidPlanPath(path.clone()))?;
            if path_revision != plan.revision {
                return Err(StoreError::InvalidPlanPath(path));
            }
            if latest
                .as_ref()
                .is_none_or(|current| plan.revision > current.revision)
            {
                latest = Some(plan);
            }
        }
        latest.ok_or_else(|| StoreError::MissingPlan(profile.profile_id.clone()))
    }

    pub fn original_firmware_path(&self, profile_id: &str) -> Result<PathBuf, StoreError> {
        validate_profile_id(profile_id)?;
        Ok(self
            .root
            .join("artifacts")
            .join(profile_id)
            .join("original-firmware.bin"))
    }

    pub fn preserve_artifact(
        &self,
        profile: &MachineProfile,
        kind: ArtifactKind,
        bytes: &[u8],
    ) -> Result<StoredArtifact, StoreError> {
        profile.validate()?;
        if bytes.is_empty() {
            return Err(StoreError::EmptyArtifact);
        }
        let path = self.artifact_path(&profile.profile_id, kind)?;
        write_bytes_once(&path, bytes)?;
        let persisted = fs::read(&path).map_err(|source| StoreError::Io {
            path: path.clone(),
            source,
        })?;
        if persisted != bytes {
            return Err(StoreError::ImmutableConflict(path));
        }
        Ok(StoredArtifact {
            kind,
            path,
            byte_length: persisted.len() as u64,
            sha256: Sha256Digest::from_bytes(&persisted),
        })
    }

    pub fn load_artifact(
        &self,
        profile: &MachineProfile,
        kind: ArtifactKind,
    ) -> Result<(StoredArtifact, Vec<u8>), StoreError> {
        profile.validate()?;
        let path = self.artifact_path(&profile.profile_id, kind)?;
        let bytes = fs::read(&path).map_err(|source| StoreError::Io {
            path: path.clone(),
            source,
        })?;
        if bytes.is_empty() {
            return Err(StoreError::EmptyArtifact);
        }
        let artifact = StoredArtifact {
            kind,
            path,
            byte_length: bytes.len() as u64,
            sha256: Sha256Digest::from_bytes(&bytes),
        };
        Ok((artifact, bytes))
    }

    pub fn export_deployment_package(
        &self,
        profile: &MachineProfile,
        plan: &DeploymentPlan,
        expected_injection_receipt_sha256: &Sha256Digest,
        destination_root: impl AsRef<Path>,
        recovery_shortcut_file_name: Option<&str>,
    ) -> Result<DeploymentPackageReceipt, StoreError> {
        if let Some(file_name) = recovery_shortcut_file_name {
            validate_recovery_shortcut_name(file_name)?;
        }
        profile.validate()?;
        plan.validate_for(profile)?;
        let firmware_install = profile
            .firmware_install
            .clone()
            .ok_or(StoreError::PackageRequiresPinnedInstallRoute)?;
        let (patched_artifact, patched_bytes) =
            self.load_artifact(profile, ArtifactKind::PatchedFirmware)?;
        if plan
            .require_completed_value(
                StepId::VerifyPatchedArtifact,
                patched_artifact.sha256.as_str(),
            )
            .is_err()
        {
            return Err(StoreError::PatchedArtifactNotVerified);
        }

        let original_path = self.original_firmware_path(&profile.profile_id)?;
        let original_bytes = fs::read(&original_path).map_err(|source| StoreError::Io {
            path: original_path.clone(),
            source,
        })?;
        let original_fingerprint = FirmwareFingerprint::inspect(&original_path)?;
        if original_fingerprint.byte_length != profile.original_firmware.byte_length
            || original_fingerprint.sha256 != profile.original_firmware.sha256
        {
            return Err(StoreError::FirmwareChanged);
        }

        let legacy_receipt = if profile.board_path == BoardPath::LegacyAbove4g {
            let receipt = self
                .load_artifact(profile, ArtifactKind::LegacyPatchReceipt)
                .map_err(|error| match error {
                    StoreError::Io { source, .. } if source.kind() == io::ErrorKind::NotFound => {
                        StoreError::MissingLegacyPatchReceipt
                    }
                    other => other,
                })?;
            if plan
                .require_completed_value(StepId::ApplyLegacyBoardPatches, receipt.0.sha256.as_str())
                .is_err()
            {
                return Err(StoreError::LegacyPatchReceiptNotVerified);
            }
            Some(receipt)
        } else {
            None
        };
        let firmware_injection_receipt = self
            .load_artifact(profile, ArtifactKind::FirmwareInjectionReceipt)
            .map_err(|error| match error {
                StoreError::Io { source, .. } if source.kind() == io::ErrorKind::NotFound => {
                    StoreError::MissingFirmwareInjectionReceipt
                }
                other => other,
            })?;
        if firmware_injection_receipt.0.sha256 != *expected_injection_receipt_sha256 {
            return Err(StoreError::FirmwareInjectionReceiptChanged);
        }

        let destination_root = destination_root.as_ref();
        if !destination_root.is_absolute() {
            return Err(StoreError::PackageDestinationMustBeAbsolute);
        }
        let destination_root =
            fs::canonicalize(destination_root).map_err(|source| StoreError::Io {
                path: destination_root.to_owned(),
                source,
            })?;
        if !destination_root.is_dir() {
            return Err(StoreError::PackageDestinationNotDirectory(destination_root));
        }
        let profile_suffix = profile
            .profile_id
            .strip_prefix("nvstraps-")
            .expect("validated profile IDs always have the nvstraps prefix");
        let package_path = destination_root.join(format!("NvStrapsReBar-{profile_suffix}"));
        if package_path.exists() {
            return Err(StoreError::PackageAlreadyExists(package_path));
        }
        let shortcut_path =
            recovery_shortcut_file_name.map(|file_name| destination_root.join(file_name));
        if let Some(path) = shortcut_path.as_ref().filter(|path| path.exists()) {
            let existing = fs::read(path).map_err(|source| StoreError::Io {
                path: path.clone(),
                source,
            })?;
            if existing != original_bytes {
                return Err(StoreError::RecoveryShortcutConflict(path.clone()));
            }
        }
        let staging_path = destination_root.join(format!(
            ".NvStrapsReBar-{}-{}-{}.tmp",
            profile_suffix,
            std::process::id(),
            TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&staging_path).map_err(|source| StoreError::Io {
            path: staging_path.clone(),
            source,
        })?;

        let result = (|| {
            let mut files = Vec::new();
            files.push(write_package_file(
                &staging_path,
                &format!("flash/{}", firmware_install.artifact_file_name),
                PackageFilePurpose::PatchedFirmware,
                &patched_bytes,
            )?);
            files.push(write_package_file(
                &staging_path,
                "recovery/original-firmware.bin",
                PackageFilePurpose::OriginalRecoveryFirmware,
                &original_bytes,
            )?);

            let profile_relative = "receipts/machine-profile.json";
            let profile_bytes = json_bytes(&staging_path.join(profile_relative), profile)?;
            files.push(write_package_file(
                &staging_path,
                profile_relative,
                PackageFilePurpose::MachineProfile,
                &profile_bytes,
            )?);
            let plan_relative = "receipts/deployment-plan.json";
            let plan_bytes = json_bytes(&staging_path.join(plan_relative), plan)?;
            files.push(write_package_file(
                &staging_path,
                plan_relative,
                PackageFilePurpose::DeploymentPlan,
                &plan_bytes,
            )?);
            files.push(write_package_file(
                &staging_path,
                "receipts/firmware-injection-receipt.json",
                PackageFilePurpose::FirmwareInjectionReceipt,
                &firmware_injection_receipt.1,
            )?);
            if let Some((_, receipt_bytes)) = legacy_receipt.as_ref() {
                files.push(write_package_file(
                    &staging_path,
                    "receipts/legacy-patch-receipt.json",
                    PackageFilePurpose::LegacyPatchReceipt,
                    receipt_bytes,
                )?);
            }

            let manual_gates = manual_gates(profile);
            let instructions = operator_instructions(
                profile,
                &firmware_install,
                &manual_gates,
                recovery_shortcut_file_name,
            );
            files.push(write_package_file(
                &staging_path,
                "DEPLOYMENT.txt",
                PackageFilePurpose::OperatorInstructions,
                instructions.as_bytes(),
            )?);
            let korean_instructions = korean_operator_instructions(
                profile,
                &firmware_install,
                recovery_shortcut_file_name,
            );
            files.push(write_package_file(
                &staging_path,
                "DEPLOYMENT.ko.txt",
                PackageFilePurpose::OperatorInstructions,
                korean_instructions.as_bytes(),
            )?);
            files.sort_by(|left, right| left.relative_path.cmp(&right.relative_path));

            let manifest = DeploymentPackageManifest {
                schema_version: 1,
                profile_id: profile.profile_id.clone(),
                board_path: profile.board_path,
                machine: profile.identity.clone(),
                original_firmware: profile.original_firmware.clone(),
                patched_firmware: FirmwareFingerprint {
                    file_name: firmware_install.artifact_file_name.clone(),
                    byte_length: patched_artifact.byte_length,
                    sha256: patched_artifact.sha256.clone(),
                },
                recovery: profile.recovery.clone(),
                firmware_install,
                plan_revision: plan.revision,
                files,
                manual_gates,
            };
            let manifest_relative = "deployment-manifest.json";
            let manifest_bytes = json_bytes(&staging_path.join(manifest_relative), &manifest)?;
            write_bytes_once(&staging_path.join(manifest_relative), &manifest_bytes)?;
            let manifest_sha256 = Sha256Digest::from_bytes(&manifest_bytes);

            let mut checksums = String::new();
            for file in &manifest.files {
                use std::fmt::Write as _;
                writeln!(checksums, "{} *{}", file.sha256, file.relative_path)
                    .expect("writing checksums to a string cannot fail");
            }
            use std::fmt::Write as _;
            writeln!(checksums, "{} *{manifest_relative}", manifest_sha256)
                .expect("writing checksums to a string cannot fail");
            let checksums_bytes = checksums.into_bytes();
            write_bytes_once(&staging_path.join("SHA256SUMS.txt"), &checksums_bytes)?;
            let checksums_sha256 = Sha256Digest::from_bytes(&checksums_bytes);

            verify_package_files(
                &staging_path,
                &manifest,
                &manifest_sha256,
                &checksums_sha256,
            )?;
            // Written before the package is published: a failure here leaves no
            // package behind, and a later rename failure leaves only a copy whose
            // bytes equal the original image, which a retry accepts as identical.
            let recovery_shortcut = match (recovery_shortcut_file_name, shortcut_path.as_ref()) {
                (Some(file_name), Some(path)) => Some(write_recovery_shortcut(
                    path,
                    file_name,
                    &original_bytes,
                    destination_root.parent().is_none(),
                )?),
                _ => None,
            };
            fs::rename(&staging_path, &package_path).map_err(|source| StoreError::Io {
                path: package_path.clone(),
                source,
            })?;
            Ok(DeploymentPackageReceipt {
                package_path: package_path.clone(),
                manifest,
                manifest_sha256,
                checksums_sha256,
                recovery_shortcut,
            })
        })();

        if result.is_err() && staging_path.exists() {
            let _ = fs::remove_dir_all(&staging_path);
        }
        result
    }

    fn profile_path(&self, profile_id: &str) -> Result<PathBuf, StoreError> {
        validate_profile_id(profile_id)?;
        Ok(self
            .root
            .join("profiles")
            .join(format!("{profile_id}.json")))
    }

    fn artifact_path(&self, profile_id: &str, kind: ArtifactKind) -> Result<PathBuf, StoreError> {
        validate_profile_id(profile_id)?;
        Ok(self
            .root
            .join("artifacts")
            .join(profile_id)
            .join(kind.file_name()))
    }

    fn plan_directory(&self, profile_id: &str) -> Result<PathBuf, StoreError> {
        validate_profile_id(profile_id)?;
        Ok(self.root.join("plans").join(profile_id))
    }

    fn plan_path(&self, profile_id: &str, revision: u32) -> Result<PathBuf, StoreError> {
        Ok(self
            .plan_directory(profile_id)?
            .join(format!("{revision:010}.json")))
    }
}

fn write_package_file(
    root: &Path,
    relative_path: &str,
    purpose: PackageFilePurpose,
    bytes: &[u8],
) -> Result<DeploymentPackageFile, StoreError> {
    let relative = Path::new(relative_path);
    if relative.is_absolute()
        || relative
            .components()
            .any(|component| !matches!(component, std::path::Component::Normal(_)))
    {
        return Err(StoreError::InvalidPackageRelativePath(
            relative_path.to_owned(),
        ));
    }
    let path = root.join(relative);
    write_bytes_once(&path, bytes)?;
    let persisted = fs::read(&path).map_err(|source| StoreError::Io {
        path: path.clone(),
        source,
    })?;
    if persisted != bytes {
        return Err(StoreError::PackageVerificationFailed(relative_path.into()));
    }
    Ok(DeploymentPackageFile {
        relative_path: relative_path.to_owned(),
        purpose,
        byte_length: persisted.len() as u64,
        sha256: Sha256Digest::from_bytes(&persisted),
    })
}

fn json_bytes(path: &Path, value: &impl Serialize) -> Result<Vec<u8>, StoreError> {
    let mut bytes = serde_json::to_vec_pretty(value).map_err(|source| StoreError::Json {
        path: path.to_owned(),
        source,
    })?;
    bytes.push(b'\n');
    Ok(bytes)
}

fn manual_gates(profile: &MachineProfile) -> Vec<String> {
    vec![
        "Confirm that the live board, BIOS, GPU topology, and source image still match the machine profile before flashing.".into(),
        "Use only the pinned vendor install route; never bypass capsule signatures or vendor integrity checks.".into(),
        match profile.recovery.method {
            RecoveryMethod::None => "This board has no way to put the original BIOS back if the install fails. Keep recovery/original-firmware.bin: a repair shop or an SPI programmer needs it.".into(),
            _ => format!(
                "Keep the documented recovery route ready before flashing: {}",
                profile.recovery.note
            ),
        },
        match profile.board_path {
            BoardPath::NativeResizableBar => {
                "In firmware setup, enable native Resizable BAR and Above 4G decoding, and disable CSM.".into()
            }
            BoardPath::LegacyAbove4g => {
                "In firmware setup, enable Above 4G decoding and disable CSM.".into()
            }
        },
        "Do not interrupt power. After the install the PC may restart several times, and some restarts take longer than usual. Wait until it starts normally. Treat the vendor flash completion and the first successful reboot as physical confirmations.".into(),
    ]
}

fn operator_instructions(
    profile: &MachineProfile,
    firmware_install: &FirmwareInstallRoute,
    manual_gates: &[String],
    recovery_shortcut_file_name: Option<&str>,
) -> String {
    use std::fmt::Write as _;

    let mut output = format!(
        "NvStrapsReBar verified deployment package\n\nProfile: {}\nBoard: {} {}\nBIOS: {} {} ({})\nPatched image: flash/{}\nInstall method: {:?}\n",
        profile.profile_id,
        profile.identity.board_manufacturer,
        profile.identity.board_product,
        profile.identity.bios_vendor,
        profile.identity.bios_version,
        profile.identity.bios_release_date,
        firmware_install.artifact_file_name,
        firmware_install.method,
    );
    if !firmware_install.official_instructions_url.is_empty() {
        writeln!(
            output,
            "Official instructions: {}",
            firmware_install.official_instructions_url
        )
        .expect("writing instructions to a string cannot fail");
    }
    write!(
        output,
        "Install note: {}\nRecovery method: {:?}\nRecovery image: recovery/original-firmware.bin\nRecovery note: {}\n\nVerify every file with SHA256SUMS.txt before use.\n\nManual gates:\n",
        firmware_install.note, profile.recovery.method, profile.recovery.note,
    )
    .expect("writing instructions to a string cannot fail");
    if let Some(file_name) = recovery_shortcut_file_name {
        writeln!(
            output,
            "Recovery copy: ../{file_name} (same bytes as recovery/original-firmware.bin)\n"
        )
        .expect("writing instructions to a string cannot fail");
    }
    for (index, gate) in manual_gates.iter().enumerate() {
        writeln!(output, "{}. {gate}", index + 1)
            .expect("writing instructions to a string cannot fail");
    }
    output
}

fn korean_install_method(method: FirmwareInstallMethod) -> &'static str {
    match method {
        FirmwareInstallMethod::FirmwareSetupUtility => "BIOS 화면의 BIOS 업데이트 도구",
        FirmwareInstallMethod::UsbFlashback => "USB Flashback 버튼",
        FirmwareInstallMethod::VendorWindowsUtility => "Windows용 제조사 프로그램",
        FirmwareInstallMethod::ExternalSpiProgrammer => "외부 SPI 프로그래머",
    }
}

fn korean_recovery_method(method: RecoveryMethod) -> &'static str {
    match method {
        RecoveryMethod::DualBios => "듀얼 BIOS",
        RecoveryMethod::UsbFlashback => "USB Flashback 버튼",
        RecoveryMethod::VendorRecovery => "제조사 복구 기능",
        RecoveryMethod::ExternalSpiProgrammer => "외부 SPI 프로그래머",
        RecoveryMethod::None => "없음",
    }
}

/// Korean operator instructions for reading away from the app (on a phone or
/// another PC) while the vendor tool owns the screen. Steps are written as the
/// reader's actions, in 합니다체 with -세요 instructions.
fn korean_operator_instructions(
    profile: &MachineProfile,
    firmware_install: &FirmwareInstallRoute,
    recovery_shortcut_file_name: Option<&str>,
) -> String {
    use std::fmt::Write as _;
    let identity = &profile.identity;
    let artifact = &firmware_install.artifact_file_name;
    let mut output = String::new();
    let mut line = |text: String| {
        writeln!(output, "{text}").expect("writing instructions to a string cannot fail");
    };
    line("NvStrapsReBar 설치 안내".into());
    line(String::new());
    line("이 폴더의 파일은 아래 PC에서만 쓰세요.".into());
    line(format!(
        "메인보드: {} {}",
        identity.board_manufacturer, identity.board_product
    ));
    line(format!(
        "BIOS: {} {} ({})",
        identity.bios_vendor, identity.bios_version, identity.bios_release_date
    ));
    line(format!("이 PC 기록: {}", profile.profile_id));
    line(String::new());
    line("폴더 안의 파일".into());
    line(format!("- flash/{artifact}: 설치할 BIOS 파일입니다."));
    line("- recovery/original-firmware.bin: 원본 BIOS 파일입니다. 문제가 생겼을 때 되돌리는 데 씁니다.".into());
    if let Some(file_name) = recovery_shortcut_file_name {
        line(format!(
            "- ../{file_name}: 이 폴더 바깥에 저장한 원본 BIOS 사본입니다. 내용은 recovery/original-firmware.bin과 같습니다."
        ));
    }
    line("- SHA256SUMS.txt: 파일이 손상되지 않았는지 확인하는 값입니다.".into());
    line(String::new());
    line(format!(
        "설치 방법: {}",
        korean_install_method(firmware_install.method)
    ));
    if !firmware_install.official_instructions_url.is_empty() {
        line(format!(
            "제조사 안내서: {}",
            firmware_install.official_instructions_url
        ));
    }
    line(format!("설치 메모: {}", firmware_install.note));
    line(format!(
        "복구 방법: {}",
        korean_recovery_method(profile.recovery.method)
    ));
    line(format!("복구 메모: {}", profile.recovery.note));
    line(String::new());
    line("순서".into());
    line(match (profile.recovery.method, recovery_shortcut_file_name) {
        (RecoveryMethod::None, _) => "1. 이 보드에는 설치가 실패했을 때 원본 BIOS를 되돌릴 방법이 없습니다. recovery/original-firmware.bin은 지우지 마세요. 수리점이나 SPI 프로그래머로 되돌릴 때 필요합니다.".into(),
        (_, Some(file_name)) => format!(
            "1. 복구 수단을 먼저 준비하세요. {file_name} 파일이 USB의 최상위 폴더에 있는지 확인하세요."
        ),
        (_, None) => "1. 복구 수단을 먼저 준비하세요. 복구 메모에 따라 recovery/original-firmware.bin을 준비하세요.".into(),
    });
    line("2. 이 PC의 메인보드와 BIOS가 위에 적힌 것과 같은지 확인하세요.".into());
    line(format!(
        "3. 설치 방법({})에 따라 flash 폴더의 BIOS 파일({artifact})을 설치하세요. 제조사 도구가 서명이나 무결성 검사에서 이 파일을 거부하면 설치를 멈추세요.",
        korean_install_method(firmware_install.method)
    ));
    line("4. 설치가 끝날 때까지 전원을 끄지 마세요. 설치 뒤에 PC가 여러 번 다시 시작될 수 있고, 평소보다 오래 걸릴 때도 있습니다. 정상적으로 켜질 때까지 기다리세요.".into());
    line(match profile.board_path {
        BoardPath::NativeResizableBar => {
            "5. BIOS 설정에서 Above 4G Decoding과 Re-Size BAR를 켜고 CSM을 끈 뒤 저장하세요.".into()
        }
        BoardPath::LegacyAbove4g => {
            "5. BIOS 설정에서 Above 4G Decoding을 켜고 CSM을 끈 뒤 저장하세요.".into()
        }
    });
    line("6. PC가 다시 켜지면 NvStrapsReBar 앱을 다시 여세요. 앱이 설치 결과를 확인합니다.".into());
    output
}

fn validate_recovery_shortcut_name(file_name: &str) -> Result<(), StoreError> {
    let valid = !file_name.is_empty()
        && file_name.len() <= 64
        && !file_name.starts_with('.')
        && file_name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'));
    if valid {
        Ok(())
    } else {
        Err(StoreError::InvalidRecoveryShortcutName(
            file_name.to_owned(),
        ))
    }
}

fn write_recovery_shortcut(
    path: &Path,
    file_name: &str,
    original_bytes: &[u8],
    at_volume_root: bool,
) -> Result<RecoveryShortcut, StoreError> {
    write_bytes_once(path, original_bytes).map_err(|error| match error {
        StoreError::ImmutableConflict(path) => StoreError::RecoveryShortcutConflict(path),
        other => other,
    })?;
    let persisted = fs::read(path).map_err(|source| StoreError::Io {
        path: path.to_owned(),
        source,
    })?;
    if persisted != original_bytes {
        return Err(StoreError::PackageVerificationFailed(file_name.to_owned()));
    }
    Ok(RecoveryShortcut {
        path: path.to_owned(),
        file_name: file_name.to_owned(),
        byte_length: persisted.len() as u64,
        sha256: Sha256Digest::from_bytes(&persisted),
        at_volume_root,
    })
}

fn verify_package_files(
    root: &Path,
    manifest: &DeploymentPackageManifest,
    manifest_sha256: &Sha256Digest,
    checksums_sha256: &Sha256Digest,
) -> Result<(), StoreError> {
    for file in &manifest.files {
        let path = root.join(&file.relative_path);
        let bytes = fs::read(&path).map_err(|source| StoreError::Io {
            path: path.clone(),
            source,
        })?;
        if bytes.len() as u64 != file.byte_length || Sha256Digest::from_bytes(&bytes) != file.sha256
        {
            return Err(StoreError::PackageVerificationFailed(
                file.relative_path.clone(),
            ));
        }
    }
    for (relative_path, expected) in [
        ("deployment-manifest.json", manifest_sha256),
        ("SHA256SUMS.txt", checksums_sha256),
    ] {
        let path = root.join(relative_path);
        let bytes = fs::read(&path).map_err(|source| StoreError::Io {
            path: path.clone(),
            source,
        })?;
        if Sha256Digest::from_bytes(&bytes) != *expected {
            return Err(StoreError::PackageVerificationFailed(relative_path.into()));
        }
    }
    Ok(())
}

#[derive(Debug, Error)]
pub enum StoreError {
    #[error(transparent)]
    InvalidProfile(#[from] ProfileError),
    #[error(transparent)]
    InvalidPlan(#[from] PlanError),
    #[error("deployment profile ID is malformed")]
    InvalidProfileId,
    #[error("persisted profile ID does not match its path")]
    ProfilePathMismatch,
    #[error("persisted deployment plan revision does not match its path: {0}")]
    InvalidPlanPath(PathBuf),
    #[error("profile {0} has no deployment plan")]
    MissingPlan(String),
    #[error("the source firmware changed after it was fingerprinted")]
    FirmwareChanged,
    #[error("deployment artifacts must not be empty")]
    EmptyArtifact,
    #[error("persisted content conflicts with an immutable deployment record: {0}")]
    ImmutableConflict(PathBuf),
    #[error("deployment packages require a current profile with a pinned install route")]
    PackageRequiresPinnedInstallRoute,
    #[error("the patched firmware artifact has not been verified by the deployment plan")]
    PatchedArtifactNotVerified,
    #[error("the firmware injection receipt required by this profile is missing")]
    MissingFirmwareInjectionReceipt,
    #[error("the firmware injection receipt changed after backend validation")]
    FirmwareInjectionReceiptChanged,
    #[error("the legacy patch receipt required by this profile is missing")]
    MissingLegacyPatchReceipt,
    #[error("the legacy patch receipt does not match the deployment plan evidence")]
    LegacyPatchReceiptNotVerified,
    #[error("the deployment package destination must be an absolute path")]
    PackageDestinationMustBeAbsolute,
    #[error("the deployment package destination is not a directory: {0}")]
    PackageDestinationNotDirectory(PathBuf),
    #[error("a deployment package already exists and will not be overwritten: {0}")]
    PackageAlreadyExists(PathBuf),
    #[error("deployment package relative path is unsafe: {0}")]
    InvalidPackageRelativePath(String),
    #[error("deployment package file failed read-back verification: {0}")]
    PackageVerificationFailed(String),
    #[error("recovery copy file name is unsafe: {0}")]
    InvalidRecoveryShortcutName(String),
    #[error(
        "a different file already uses the recovery copy name and will not be overwritten: {0}"
    )]
    RecoveryShortcutConflict(PathBuf),
    #[error("failed to access {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("failed to decode {path}: {source}")]
    Json {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
}

fn validate_profile_id(value: &str) -> Result<(), StoreError> {
    let Some(suffix) = value.strip_prefix("nvstraps-") else {
        return Err(StoreError::InvalidProfileId);
    };
    if suffix.len() != 24
        || !suffix
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
    {
        return Err(StoreError::InvalidProfileId);
    }
    Ok(())
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T, StoreError> {
    let bytes = fs::read(path).map_err(|source| StoreError::Io {
        path: path.to_owned(),
        source,
    })?;
    serde_json::from_slice(&bytes).map_err(|source| StoreError::Json {
        path: path.to_owned(),
        source,
    })
}

fn write_json_once(path: &Path, value: &impl Serialize) -> Result<(), StoreError> {
    let mut bytes = serde_json::to_vec_pretty(value).map_err(|source| StoreError::Json {
        path: path.to_owned(),
        source,
    })?;
    bytes.push(b'\n');
    write_bytes_once(path, &bytes)
}

fn write_bytes_once(path: &Path, bytes: &[u8]) -> Result<(), StoreError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|source| StoreError::Io {
            path: parent.to_owned(),
            source,
        })?;
    }
    if path.exists() {
        return ensure_same_file(path, bytes);
    }

    let temporary = temporary_path(path);
    let result = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .map_err(|source| StoreError::Io {
                path: temporary.clone(),
                source,
            })?;
        file.write_all(bytes).map_err(|source| StoreError::Io {
            path: temporary.clone(),
            source,
        })?;
        file.sync_all().map_err(|source| StoreError::Io {
            path: temporary.clone(),
            source,
        })?;
        drop(file);
        match fs::rename(&temporary, path) {
            Ok(()) => {}
            Err(_) if path.exists() => ensure_same_file(path, bytes)?,
            Err(source) => {
                return Err(StoreError::Io {
                    path: path.to_owned(),
                    source,
                });
            }
        }
        Ok(())
    })();
    if result.is_err() || temporary.exists() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

fn ensure_same_file(path: &Path, expected: &[u8]) -> Result<(), StoreError> {
    let actual = fs::read(path).map_err(|source| StoreError::Io {
        path: path.to_owned(),
        source,
    })?;
    if actual == expected {
        Ok(())
    } else {
        Err(StoreError::ImmutableConflict(path.to_owned()))
    }
}

fn copy_new_verified(
    source: &Path,
    destination: &Path,
    expected_sha256: &Sha256Digest,
) -> Result<(), StoreError> {
    if destination.exists() {
        let fingerprint = crate::FirmwareFingerprint::inspect(destination)?;
        return if fingerprint.sha256 == *expected_sha256 {
            Ok(())
        } else {
            Err(StoreError::ImmutableConflict(destination.to_owned()))
        };
    }
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent).map_err(|source| StoreError::Io {
            path: parent.to_owned(),
            source,
        })?;
    }
    let temporary = temporary_path(destination);
    let result = (|| {
        let mut input = File::open(source).map_err(|error| StoreError::Io {
            path: source.to_owned(),
            source: error,
        })?;
        let mut output = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .map_err(|source| StoreError::Io {
                path: temporary.clone(),
                source,
            })?;
        io::copy(&mut input, &mut output).map_err(|source| StoreError::Io {
            path: temporary.clone(),
            source,
        })?;
        output.sync_all().map_err(|source| StoreError::Io {
            path: temporary.clone(),
            source,
        })?;
        drop(output);
        let copied = crate::FirmwareFingerprint::inspect(&temporary)?;
        if copied.sha256 != *expected_sha256 {
            return Err(StoreError::FirmwareChanged);
        }
        match fs::rename(&temporary, destination) {
            Ok(()) => {}
            Err(_) if destination.exists() => {
                let existing = crate::FirmwareFingerprint::inspect(destination)?;
                if existing.sha256 != *expected_sha256 {
                    return Err(StoreError::ImmutableConflict(destination.to_owned()));
                }
            }
            Err(source) => {
                return Err(StoreError::Io {
                    path: destination.to_owned(),
                    source,
                });
            }
        }
        Ok(())
    })();
    if result.is_err() || temporary.exists() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

fn temporary_path(destination: &Path) -> PathBuf {
    let sequence = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let name = destination
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("deployment");
    destination.with_file_name(format!(".{name}.{}.{}.tmp", std::process::id(), sequence))
}

#[cfg(test)]
mod tests {
    use std::{
        sync::atomic::{AtomicU64, Ordering},
        time::{SystemTime, UNIX_EPOCH},
    };

    use crate::{
        BoardPath, EvidenceKind, FirmwareFingerprint, FirmwareInstallMethod, FirmwareInstallRoute,
        GpuFingerprint, MachineIdentity, PciLocation, RecoveryCapability, RecoveryMethod,
        StepEvidence, StepState,
    };

    use super::*;

    static TEST_SEQUENCE: AtomicU64 = AtomicU64::new(0);

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new() -> Self {
            let nonce = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "nvstraps-deploy-{}-{nonce}-{}",
                std::process::id(),
                TEST_SEQUENCE.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            assert!(self.0.starts_with(std::env::temp_dir()));
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn profile(firmware: FirmwareFingerprint) -> MachineProfile {
        profile_with_official_instructions(firmware, "https://vendor.invalid/manual")
    }

    fn profile_with_official_instructions(
        firmware: FirmwareFingerprint,
        official_instructions_url: &str,
    ) -> MachineProfile {
        MachineProfile::create(
            "test machine",
            BoardPath::NativeResizableBar,
            MachineIdentity {
                board_manufacturer: "Board vendor".into(),
                board_product: "Board product".into(),
                board_version: "1".into(),
                bios_vendor: "BIOS vendor".into(),
                bios_version: "2".into(),
                bios_release_date: "2026-08-14".into(),
                gpus: vec![GpuFingerprint {
                    vendor_id: 0x10de,
                    device_id: 0x1e81,
                    subsystem_vendor_id: 0x1462,
                    subsystem_device_id: 0x3755,
                    location: PciLocation {
                        bus: 1,
                        device: 0,
                        function: 0,
                    },
                    bridge_location: PciLocation {
                        bus: 0,
                        device: 1,
                        function: 0,
                    },
                    bar0_base: 0x8000_0000,
                    bar0_top: 0x80ff_ffff,
                }],
            },
            firmware,
            RecoveryCapability {
                method: RecoveryMethod::UsbFlashback,
                tested_or_documented: true,
                note: "documented rear-panel recovery".into(),
            },
            FirmwareInstallRoute {
                method: FirmwareInstallMethod::FirmwareSetupUtility,
                artifact_file_name: "vendor-bios.bin".into(),
                tested_or_documented: true,
                official_instructions_url: official_instructions_url.into(),
                note: "Select the pinned image in firmware setup".into(),
            },
        )
        .unwrap()
    }

    #[test]
    fn instruction_texts_include_only_present_official_addresses_and_restart_guidance() {
        let firmware = FirmwareFingerprint {
            file_name: "vendor-bios.bin".into(),
            byte_length: 4,
            sha256: Sha256Digest::from_bytes(b"test"),
        };
        let with_address = profile(firmware.clone());
        let with_route = with_address.firmware_install.as_ref().unwrap();
        let english = operator_instructions(
            &with_address,
            with_route,
            &manual_gates(&with_address),
            None,
        );
        let korean = korean_operator_instructions(&with_address, with_route, None);
        assert!(english.contains("Official instructions: https://vendor.invalid/manual\n"));
        assert!(korean.contains("제조사 안내서: https://vendor.invalid/manual\n"));
        assert!(english.contains(
            "Do not interrupt power. After the install the PC may restart several times, and some restarts take longer than usual. Wait until it starts normally."
        ));
        assert!(korean.contains("4. 설치가 끝날 때까지 전원을 끄지 마세요. 설치 뒤에 PC가 여러 번 다시 시작될 수 있고, 평소보다 오래 걸릴 때도 있습니다. 정상적으로 켜질 때까지 기다리세요."));
        assert!(korean.contains(
            "6. PC가 다시 켜지면 NvStrapsReBar 앱을 다시 여세요. 앱이 설치 결과를 확인합니다."
        ));

        let without_address = profile_with_official_instructions(firmware, "  \t");
        let without_route = without_address.firmware_install.as_ref().unwrap();
        let english = operator_instructions(
            &without_address,
            without_route,
            &manual_gates(&without_address),
            None,
        );
        let korean = korean_operator_instructions(&without_address, without_route, None);
        assert!(!english.contains("Official instructions:"));
        assert!(!korean.contains("제조사 안내서:"));
    }

    #[test]
    fn instruction_texts_say_so_when_the_board_has_no_way_to_recover() {
        let firmware = FirmwareFingerprint {
            file_name: "vendor-bios.bin".into(),
            byte_length: 4,
            sha256: Sha256Digest::from_bytes(b"test"),
        };
        let with_recovery = profile(firmware);
        let mut without_recovery = with_recovery.clone();
        without_recovery.recovery.method = RecoveryMethod::None;
        let route = without_recovery.firmware_install.as_ref().unwrap();

        let english = operator_instructions(
            &without_recovery,
            route,
            &manual_gates(&without_recovery),
            None,
        );
        let korean = korean_operator_instructions(&without_recovery, route, None);
        assert!(english.contains("Recovery method: None\n"));
        assert!(english.contains(
            "This board has no way to put the original BIOS back if the install fails. Keep recovery/original-firmware.bin"
        ));
        assert!(!english.contains("Keep the documented recovery route ready"));
        assert!(korean.contains("복구 방법: 없음\n"));
        assert!(
            korean
                .contains("1. 이 보드에는 설치가 실패했을 때 원본 BIOS를 되돌릴 방법이 없습니다.")
        );
        assert!(!korean.contains("복구 수단을 먼저 준비하세요"));

        // A board with a recovery method keeps the old first step.
        let korean = korean_operator_instructions(&with_recovery, route, None);
        assert!(korean.contains("1. 복구 수단을 먼저 준비하세요."));
    }

    #[test]
    fn provisioning_is_append_only_verified_and_idempotent() {
        let directory = TestDirectory::new();
        let source = directory.0.join("vendor-bios.bin");
        fs::write(&source, b"known vendor firmware image").unwrap();
        let firmware = FirmwareFingerprint::inspect(&source).unwrap();
        let profile = profile(firmware.clone());
        let store = DeploymentStore::new(directory.0.join("store"));

        let provisioned = store.provision_profile(&profile, &source).unwrap();
        assert_eq!(
            FirmwareFingerprint::inspect(&provisioned.original_firmware_path)
                .unwrap()
                .sha256,
            firmware.sha256
        );
        assert_eq!(
            provisioned.plan.active_step().unwrap().id,
            StepId::PrepareRustDriver
        );
        assert_eq!(provisioned.plan.revision, 3);
        assert_eq!(store.list_profiles().unwrap(), vec![profile.clone()]);

        let repeated = store.provision_profile(&profile, &source).unwrap();
        assert_eq!(repeated.plan, provisioned.plan);
        let snapshots = fs::read_dir(directory.0.join("store/plans").join(&profile.profile_id))
            .unwrap()
            .count();
        assert_eq!(snapshots, 4);
    }

    #[test]
    fn deleting_profile_removes_its_record_plans_and_artifacts_only() {
        let directory = TestDirectory::new();
        let first_source = directory.0.join("first.bin");
        let second_source = directory.0.join("second.bin");
        fs::write(&first_source, b"first known firmware").unwrap();
        fs::write(&second_source, b"second known firmware").unwrap();
        let first = profile(FirmwareFingerprint::inspect(&first_source).unwrap());
        let second = profile(FirmwareFingerprint::inspect(&second_source).unwrap());
        let store = DeploymentStore::new(directory.0.join("store"));
        let first_plan = store.provision_profile(&first, &first_source).unwrap().plan;
        let second_plan = store
            .provision_profile(&second, &second_source)
            .unwrap()
            .plan;
        store
            .preserve_artifact(&first, ArtifactKind::RustDriverFfs, b"first driver")
            .unwrap();
        let second_driver = store
            .preserve_artifact(&second, ArtifactKind::RustDriverFfs, b"second driver")
            .unwrap();

        let first_profile_path = store.profile_path(&first.profile_id).unwrap();
        let first_plan_directory = store.plan_directory(&first.profile_id).unwrap();
        let first_artifact_directory = store
            .original_firmware_path(&first.profile_id)
            .unwrap()
            .parent()
            .unwrap()
            .to_owned();
        assert!(first_profile_path.is_file());
        assert!(first_plan_directory.is_dir());
        assert!(first_artifact_directory.is_dir());
        assert_eq!(store.load_plan(&first).unwrap(), first_plan);

        store.delete_profile(&first.profile_id).unwrap();

        assert!(!first_profile_path.exists());
        assert!(!first_plan_directory.exists());
        assert!(!first_artifact_directory.exists());
        assert_eq!(store.list_profiles().unwrap(), vec![second.clone()]);
        assert_eq!(store.load_profile(&second.profile_id).unwrap(), second);
        assert_eq!(store.load_plan(&second).unwrap(), second_plan);
        assert_eq!(
            store
                .load_artifact(&second, ArtifactKind::RustDriverFfs)
                .unwrap(),
            (second_driver, b"second driver".to_vec())
        );
    }

    #[test]
    fn deleting_profile_accepts_missing_plan_and_artifact_directories() {
        let directory = TestDirectory::new();
        let firmware = FirmwareFingerprint {
            file_name: "vendor-bios.bin".into(),
            byte_length: 4,
            sha256: Sha256Digest::from_bytes(b"test"),
        };
        let profile = profile(firmware);
        let store = DeploymentStore::new(directory.0.join("store"));
        store.save_profile(&profile).unwrap();

        store.delete_profile(&profile.profile_id).unwrap();

        assert!(store.list_profiles().unwrap().is_empty());
    }

    #[test]
    fn deleting_an_unknown_profile_returns_the_load_profile_error_kind() {
        let directory = TestDirectory::new();
        let store = DeploymentStore::new(directory.0.join("store"));
        let missing_id = "nvstraps-000000000000000000000000";

        assert!(matches!(
            store.load_profile(missing_id),
            Err(StoreError::Io { source, .. })
                if source.kind() == std::io::ErrorKind::NotFound
        ));
        assert!(matches!(
            store.delete_profile(missing_id),
            Err(StoreError::Io { source, .. })
                if source.kind() == std::io::ErrorKind::NotFound
        ));
    }

    #[test]
    fn deleting_an_unsafe_profile_id_is_rejected_without_removing_files() {
        let directory = TestDirectory::new();
        let source = directory.0.join("vendor-bios.bin");
        fs::write(&source, b"known firmware").unwrap();
        let profile = profile(FirmwareFingerprint::inspect(&source).unwrap());
        let store = DeploymentStore::new(directory.0.join("store"));
        let provisioned = store.provision_profile(&profile, &source).unwrap();
        let profile_path = store.profile_path(&profile.profile_id).unwrap();
        let plan_directory = store.plan_directory(&profile.profile_id).unwrap();
        let artifact_directory = provisioned
            .original_firmware_path
            .parent()
            .unwrap()
            .to_owned();
        let unsafe_ids = [
            "..".to_owned(),
            format!("{}/..", profile.profile_id),
            format!("{}\\..", profile.profile_id),
        ];

        for unsafe_id in unsafe_ids {
            assert!(matches!(
                store.delete_profile(&unsafe_id),
                Err(StoreError::InvalidProfileId)
            ));
        }

        assert!(profile_path.is_file());
        assert!(plan_directory.is_dir());
        assert!(artifact_directory.is_dir());
        assert_eq!(store.list_profiles().unwrap(), vec![profile]);
    }

    #[test]
    fn immutable_records_reject_changed_content_and_path_traversal() {
        let directory = TestDirectory::new();
        let source = directory.0.join("vendor-bios.bin");
        fs::write(&source, b"known firmware").unwrap();
        let profile = profile(FirmwareFingerprint::inspect(&source).unwrap());
        let store = DeploymentStore::new(directory.0.join("store"));
        store.provision_profile(&profile, &source).unwrap();

        let mut conflicting = profile.clone();
        conflicting.display_name = "changed after persistence".into();
        assert!(matches!(
            store.save_profile(&conflicting),
            Err(StoreError::ImmutableConflict(_))
        ));
        assert!(matches!(
            store.load_profile("../../escape"),
            Err(StoreError::InvalidProfileId)
        ));
    }

    #[test]
    fn malformed_plan_history_is_never_silently_skipped() {
        let directory = TestDirectory::new();
        let source = directory.0.join("vendor-bios.bin");
        fs::write(&source, b"known firmware").unwrap();
        let profile = profile(FirmwareFingerprint::inspect(&source).unwrap());
        let store = DeploymentStore::new(directory.0.join("store"));
        let provisioned = store.provision_profile(&profile, &source).unwrap();

        let corrupt_path = directory
            .0
            .join("store/plans")
            .join(&profile.profile_id)
            .join("0000000004.json");
        fs::write(&corrupt_path, b"not json").unwrap();
        assert!(matches!(
            store.load_plan(&profile),
            Err(StoreError::Json { .. })
        ));
        assert_eq!(provisioned.plan.steps[0].state, StepState::Completed);
    }

    #[test]
    fn generated_artifacts_are_immutable_and_rehashed_after_persistence() {
        let directory = TestDirectory::new();
        let source = directory.0.join("vendor-bios.bin");
        fs::write(&source, b"known firmware").unwrap();
        let profile = profile(FirmwareFingerprint::inspect(&source).unwrap());
        let store = DeploymentStore::new(directory.0.join("store"));
        store.provision_profile(&profile, &source).unwrap();

        let first = store
            .preserve_artifact(&profile, ArtifactKind::RustDriverFfs, b"verified FFS")
            .unwrap();
        assert_eq!(first.sha256, Sha256Digest::from_bytes(b"verified FFS"));
        let (loaded, bytes) = store
            .load_artifact(&profile, ArtifactKind::RustDriverFfs)
            .unwrap();
        assert_eq!(loaded, first);
        assert_eq!(bytes, b"verified FFS");
        assert!(matches!(
            store.preserve_artifact(&profile, ArtifactKind::RustDriverFfs, b"different FFS"),
            Err(StoreError::ImmutableConflict(_))
        ));
    }

    #[test]
    fn verified_package_is_complete_reproducible_and_never_overwritten() {
        let directory = TestDirectory::new();
        let source = directory.0.join("vendor-bios.bin");
        fs::write(&source, b"known vendor firmware image").unwrap();
        let profile = profile(FirmwareFingerprint::inspect(&source).unwrap());
        let store = DeploymentStore::new(directory.0.join("store"));
        let mut plan = store.provision_profile(&profile, &source).unwrap().plan;

        let driver = store
            .preserve_artifact(&profile, ArtifactKind::RustDriverFfs, b"verified Rust FFS")
            .unwrap();
        plan.complete(
            StepId::PrepareRustDriver,
            StepEvidence::new(EvidenceKind::RustDriverSha256, driver.sha256.to_string()).unwrap(),
        )
        .unwrap();
        store.save_plan(&profile, &plan).unwrap();
        let patched = store
            .preserve_artifact(
                &profile,
                ArtifactKind::PatchedFirmware,
                b"verified patched firmware image",
            )
            .unwrap();
        plan.complete(
            StepId::VerifyPatchedArtifact,
            StepEvidence::new(
                EvidenceKind::PatchedFirmwareSha256,
                patched.sha256.to_string(),
            )
            .unwrap(),
        )
        .unwrap();
        store.save_plan(&profile, &plan).unwrap();
        let firmware_injection_receipt = br#"{"schemaVersion":1,"targetCount":1}"#;
        let persisted_firmware_injection_receipt = store
            .preserve_artifact(
                &profile,
                ArtifactKind::FirmwareInjectionReceipt,
                firmware_injection_receipt,
            )
            .unwrap();
        assert_eq!(
            persisted_firmware_injection_receipt
                .path
                .file_name()
                .unwrap(),
            "firmware-injection-receipt.json"
        );

        let destination = directory.0.join("usb");
        fs::create_dir(&destination).unwrap();
        assert!(matches!(
            store.export_deployment_package(
                &profile,
                &plan,
                &Sha256Digest::from_bytes(b"stale validated receipt"),
                &destination,
                None,
            ),
            Err(StoreError::FirmwareInjectionReceiptChanged)
        ));
        let receipt = store
            .export_deployment_package(
                &profile,
                &plan,
                &persisted_firmware_injection_receipt.sha256,
                &destination,
                None,
            )
            .unwrap();
        assert_eq!(
            fs::read(receipt.package_path.join("flash/vendor-bios.bin")).unwrap(),
            b"verified patched firmware image"
        );
        assert_eq!(
            fs::read(receipt.package_path.join("recovery/original-firmware.bin")).unwrap(),
            b"known vendor firmware image"
        );
        let persisted_manifest: DeploymentPackageManifest = serde_json::from_slice(
            &fs::read(receipt.package_path.join("deployment-manifest.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(persisted_manifest, receipt.manifest);
        assert_eq!(persisted_manifest.files.len(), 7);
        assert_eq!(receipt.recovery_shortcut, None);
        assert_eq!(
            fs::read(
                receipt
                    .package_path
                    .join("receipts/firmware-injection-receipt.json")
            )
            .unwrap(),
            firmware_injection_receipt
        );
        assert!(persisted_manifest.files.iter().any(|file| {
            file.relative_path == "receipts/firmware-injection-receipt.json"
                && file.purpose == PackageFilePurpose::FirmwareInjectionReceipt
                && file.sha256 == Sha256Digest::from_bytes(firmware_injection_receipt)
        }));
        assert_eq!(
            Sha256Digest::from_bytes(
                fs::read(receipt.package_path.join("deployment-manifest.json")).unwrap()
            ),
            receipt.manifest_sha256
        );
        assert!(receipt.package_path.join("SHA256SUMS.txt").is_file());
        assert!(receipt.package_path.join("DEPLOYMENT.txt").is_file());
        let korean = fs::read_to_string(receipt.package_path.join("DEPLOYMENT.ko.txt")).unwrap();
        assert!(korean.starts_with("NvStrapsReBar 설치 안내\n"));
        assert!(korean.contains("- flash/vendor-bios.bin: 설치할 BIOS 파일입니다."));
        assert!(korean.contains("설치 방법: BIOS 화면의 BIOS 업데이트 도구"));
        assert!(korean.contains("복구 방법: USB Flashback 버튼"));
        assert!(korean.contains("Above 4G Decoding"));
        assert!(persisted_manifest.files.iter().any(|file| {
            file.relative_path == "DEPLOYMENT.ko.txt"
                && file.purpose == PackageFilePurpose::OperatorInstructions
                && file.sha256 == Sha256Digest::from_bytes(korean.as_bytes())
        }));
        assert!(
            fs::read_to_string(receipt.package_path.join("SHA256SUMS.txt"))
                .unwrap()
                .contains(" *DEPLOYMENT.ko.txt\n")
        );
        assert!(matches!(
            store.export_deployment_package(
                &profile,
                &plan,
                &persisted_firmware_injection_receipt.sha256,
                &destination,
                None,
            ),
            Err(StoreError::PackageAlreadyExists(_))
        ));
    }

    #[test]
    fn package_export_writes_a_recovery_copy_without_overwriting_another_file() {
        let directory = TestDirectory::new();
        let source = directory.0.join("vendor-bios.bin");
        fs::write(&source, b"known vendor firmware image").unwrap();
        let profile = profile(FirmwareFingerprint::inspect(&source).unwrap());
        let store = DeploymentStore::new(directory.0.join("store"));
        let mut plan = store.provision_profile(&profile, &source).unwrap().plan;
        let driver = store
            .preserve_artifact(&profile, ArtifactKind::RustDriverFfs, b"verified Rust FFS")
            .unwrap();
        plan.complete(
            StepId::PrepareRustDriver,
            StepEvidence::new(EvidenceKind::RustDriverSha256, driver.sha256.to_string()).unwrap(),
        )
        .unwrap();
        let patched = store
            .preserve_artifact(&profile, ArtifactKind::PatchedFirmware, b"patched image")
            .unwrap();
        plan.complete(
            StepId::VerifyPatchedArtifact,
            StepEvidence::new(
                EvidenceKind::PatchedFirmwareSha256,
                patched.sha256.to_string(),
            )
            .unwrap(),
        )
        .unwrap();
        store.save_plan(&profile, &plan).unwrap();
        let injection_receipt = store
            .preserve_artifact(
                &profile,
                ArtifactKind::FirmwareInjectionReceipt,
                br#"{"schemaVersion":1}"#,
            )
            .unwrap();

        let unsafe_name = directory.0.join("unsafe-name");
        fs::create_dir(&unsafe_name).unwrap();
        for name in ["../MSI.ROM", "", ".MSI.ROM", "MSI ROM", "MSI/ROM"] {
            assert!(matches!(
                store.export_deployment_package(
                    &profile,
                    &plan,
                    &injection_receipt.sha256,
                    &unsafe_name,
                    Some(name),
                ),
                Err(StoreError::InvalidRecoveryShortcutName(_))
            ));
        }
        assert_eq!(fs::read_dir(&unsafe_name).unwrap().count(), 0);

        let conflicting = directory.0.join("conflicting-usb");
        fs::create_dir(&conflicting).unwrap();
        fs::write(conflicting.join("MSI.ROM"), b"a different BIOS image").unwrap();
        assert!(matches!(
            store.export_deployment_package(
                &profile,
                &plan,
                &injection_receipt.sha256,
                &conflicting,
                Some("MSI.ROM"),
            ),
            Err(StoreError::RecoveryShortcutConflict(_))
        ));
        assert_eq!(
            fs::read(conflicting.join("MSI.ROM")).unwrap(),
            b"a different BIOS image"
        );
        assert_eq!(fs::read_dir(&conflicting).unwrap().count(), 1);

        let usb = directory.0.join("usb");
        fs::create_dir(&usb).unwrap();
        let receipt = store
            .export_deployment_package(
                &profile,
                &plan,
                &injection_receipt.sha256,
                &usb,
                Some("MSI.ROM"),
            )
            .unwrap();
        let shortcut = receipt.recovery_shortcut.as_ref().unwrap();
        assert_eq!(shortcut.file_name, "MSI.ROM");
        assert_eq!(
            shortcut.path,
            fs::canonicalize(&usb).unwrap().join("MSI.ROM")
        );
        assert!(!shortcut.at_volume_root);
        assert_eq!(
            fs::read(&shortcut.path).unwrap(),
            fs::read(receipt.package_path.join("recovery/original-firmware.bin")).unwrap()
        );
        assert_eq!(shortcut.sha256, profile.original_firmware.sha256);
        assert!(
            receipt
                .manifest
                .files
                .iter()
                .all(|file| file.relative_path != "MSI.ROM")
        );
        let korean = fs::read_to_string(receipt.package_path.join("DEPLOYMENT.ko.txt")).unwrap();
        assert!(korean.contains("MSI.ROM 파일이 USB의 최상위 폴더에 있는지 확인하세요."));
        let english = fs::read_to_string(receipt.package_path.join("DEPLOYMENT.txt")).unwrap();
        assert!(english.contains("Recovery copy: ../MSI.ROM"));

        // An identical copy left by an earlier export is accepted, not rewritten.
        fs::remove_dir_all(&receipt.package_path).unwrap();
        let again = store
            .export_deployment_package(
                &profile,
                &plan,
                &injection_receipt.sha256,
                &usb,
                Some("MSI.ROM"),
            )
            .unwrap();
        assert_eq!(
            again.recovery_shortcut.as_ref().unwrap().sha256,
            shortcut.sha256
        );
    }

    #[test]
    fn package_export_refuses_unverified_artifacts_and_relative_destinations() {
        let directory = TestDirectory::new();
        let source = directory.0.join("vendor-bios.bin");
        fs::write(&source, b"known firmware").unwrap();
        let profile = profile(FirmwareFingerprint::inspect(&source).unwrap());
        let store = DeploymentStore::new(directory.0.join("store"));
        let plan = store.provision_profile(&profile, &source).unwrap().plan;
        store
            .preserve_artifact(&profile, ArtifactKind::PatchedFirmware, b"unverified")
            .unwrap();
        assert!(matches!(
            store.export_deployment_package(
                &profile,
                &plan,
                &Sha256Digest::from_bytes(b"missing receipt"),
                &directory.0,
                None,
            ),
            Err(StoreError::PatchedArtifactNotVerified)
        ));

        let mut verified = plan;
        let driver = store
            .preserve_artifact(&profile, ArtifactKind::RustDriverFfs, b"driver")
            .unwrap();
        verified
            .complete(
                StepId::PrepareRustDriver,
                StepEvidence::new(EvidenceKind::RustDriverSha256, driver.sha256.to_string())
                    .unwrap(),
            )
            .unwrap();
        let (_, patched_bytes) = store
            .load_artifact(&profile, ArtifactKind::PatchedFirmware)
            .unwrap();
        verified
            .complete(
                StepId::VerifyPatchedArtifact,
                StepEvidence::new(
                    EvidenceKind::PatchedFirmwareSha256,
                    Sha256Digest::from_bytes(patched_bytes).to_string(),
                )
                .unwrap(),
            )
            .unwrap();
        assert!(matches!(
            store.export_deployment_package(
                &profile,
                &verified,
                &Sha256Digest::from_bytes(b"missing receipt"),
                &directory.0,
                None,
            ),
            Err(StoreError::MissingFirmwareInjectionReceipt)
        ));
        let injection_receipt = store
            .preserve_artifact(
                &profile,
                ArtifactKind::FirmwareInjectionReceipt,
                br#"{"schemaVersion":1}"#,
            )
            .unwrap();
        assert!(matches!(
            store.export_deployment_package(
                &profile,
                &verified,
                &injection_receipt.sha256,
                "relative-usb",
                None,
            ),
            Err(StoreError::PackageDestinationMustBeAbsolute)
        ));
    }
}
