#!/usr/bin/env bash
set -euo pipefail
readonly REPO_ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
readonly CODE="${NVSTRAPS_OVMF_CODE:-/usr/share/OVMF/OVMF_CODE_4M.fd}"
readonly VARS="${NVSTRAPS_OVMF_VARS:-/usr/share/OVMF/OVMF_VARS_4M.fd}"
cd "${REPO_ROOT}"
mkdir -p target/qemu-external
readonly RUN="$(mktemp -d "${REPO_ROOT}/target/qemu-external/run-XXXXXXXX")"
mkdir "${RUN}/logs" "${RUN}/native" "${RUN}/model"
readonly BEFORE="$(sha256sum "${CODE}" | cut -d ' ' -f 1)"
cargo build -p nvstraps-external-efi --release --target x86_64-unknown-uefi
cargo build -p nvstraps-external-efi --features qemu-model --target x86_64-unknown-uefi
cargo build -p nvstraps-external-tool
readonly RELEASE="${REPO_ROOT}/target/x86_64-unknown-uefi/release"
readonly MODEL="${REPO_ROOT}/target/x86_64-unknown-uefi/debug"
readonly TOOL="${REPO_ROOT}/target/debug/nvstraps-external-tool"

run_vm() {
  local folder="$1" label="$2"
  # The root port is a real bridge with a 64-bit prefetchable range and nothing behind it.
  # The model puts its synthetic GPU there, so a plan for it changes real bridge registers.
  local devices=(-device pcie-root-port,id=nvrp,pref64-reserve=512M)
  # megasas-gen2 has a 64-bit BAR in registers 1-2 and another in 3-4, the layout on which
  # a BAR's register number and the number the firmware knows it by are no longer the same.
  # Only the native census gets it: its BARs would lie where the model's bridge has to grow.
  if [[ "${label}" == native-diagnostic ]]; then
    devices+=(-device megasas-gen2)
  else
    # The synthetic GPU borrows this controller's real firmware driver, outside the root port.
    # Unlike qemu-xhci, EHCI has a 32-bit BAR and leaves room for the bridge to grow.
    devices+=(-device usb-ehci,bus=pcie.0)
  fi
  local disk="${RUN}/${label}.fat.img"
  # vvfat's writable directory bridge can mis-reconstruct newly allocated files.
  # Use a real FAT image and read the guest's bytes back through mtools instead.
  truncate -s 128M "${disk}"
  mkfs.vfat -F 32 "${disk}"
  mcopy -s -i "${disk}" "${folder}"/* ::/
  cp -- "${VARS}" "${RUN}/${label}.vars.fd"
  local result=0
  # QEMU has no baseboard record of its own, and the machine identity needs one.
  timeout --signal=TERM "${3:-75}s" qemu-system-x86_64 \
    -machine q35,accel=tcg -m 512 \
    -smbios type=2,manufacturer=NvStrapsReBar,product=qemu-external \
    "${devices[@]}" \
    -drive "if=pflash,format=raw,unit=0,readonly=on,file=${CODE}" \
    -drive "if=pflash,format=raw,unit=1,file=${RUN}/${label}.vars.fd" \
    -drive "format=raw,file=${disk}" \
    -display none -serial stdio -monitor none -net none -no-reboot \
    2>&1 | tee "${RUN}/logs/${label}.log" || result=$?
  if [[ "${result}" != 0 ]]; then return "${result}"; fi
  if [[ "${label}" == *-diagnostic ]]; then
    mcopy -i "${disk}" ::/EFI/NvStraps/diagnostic.json "${folder}/NvStrapsDiagnostic.json"
  fi
}

cp -- "${RELEASE}/NvStrapsDiagnostic.efi" "${RUN}/native/probe.efi"
printf 'fs0:\\probe.efi\r\nreset -s\r\n' > "${RUN}/native/startup.nsh"
# A report from an earlier run is already on the disk. The census replaces it: the app must
# never be shown a machine that has since changed.
mkdir -p "${RUN}/native/EFI/NvStraps"
printf 'an earlier report\n' > "${RUN}/native/EFI/NvStraps/diagnostic.json"
run_vm "${RUN}/native" native-diagnostic
node tools/check-external-evidence.mjs diagnostic "${RUN}/native/NvStrapsDiagnostic.json" physical
cp -- "${RUN}/native/NvStrapsDiagnostic.json" "${RUN}/logs/native-diagnostic.json"

cp -- "${MODEL}/NvStrapsDiagnostic.efi" "${RUN}/model/probe.efi"
printf 'fs0:\\probe.efi\r\nreset -s\r\n' > "${RUN}/model/startup.nsh"
run_vm "${RUN}/model" model-diagnostic
node tools/check-external-evidence.mjs diagnostic "${RUN}/model/NvStrapsDiagnostic.json" qemuModel
cp -- "${RUN}/model/NvStrapsDiagnostic.json" "${RUN}/logs/model-diagnostic.json"
# The host names the ranges the operating system gives the PCI root. No operating system runs
# here, so the test names the firmware's own free MMIO above 4 GiB.
readonly DECODED="$(node -e '
  const report = JSON.parse(require("fs").readFileSync(process.argv[1], "utf8"));
  const hex = (value) => "0x" + value.toString(16);
  console.log(report.availableMmio.filter((span) => span.start >= 2 ** 32).map((span) => `${hex(span.start)}-${hex(span.end)}`).join(","));
' "${RUN}/model/NvStrapsDiagnostic.json")"
"${TOOL}" plan "${RUN}/model/NvStrapsDiagnostic.json" 0 1 0 0 8192 \
  '\EFI\NvStraps\Next.efi' "${MODEL}/NvStrapsHandoffProbe.efi" --cold-boot-experimental "${RUN}/plan.json" \
  "--decoded=${DECODED}"
node tools/check-external-evidence.mjs plan "${RUN}/plan.json"
"${TOOL}" package "${MODEL}/NvStrapsDiagnostic.efi" "${MODEL}/NvStrapsLoader.efi" "${RUN}/plan.json" "${RUN}/package"
cp -- "${MODEL}/NvStrapsHandoffProbe.efi" "${RUN}/package/EFI/NvStraps/Next.efi"
printf 'fs0:\\EFI\\BOOT\\BOOTX64.EFI\r\nreset -s\r\n' > "${RUN}/package/startup.nsh"
run_vm "${RUN}/package" model-chainload
node tools/check-external-evidence.mjs success "${RUN}/logs/model-chainload.log"

mkdir -p "${RUN}/production-reject/EFI/NvStraps"
cp -- "${RELEASE}/NvStrapsLoader.efi" "${RUN}/production-reject/loader.efi"
cp -- "${RUN}/plan.json" "${RUN}/production-reject/EFI/NvStraps/plan.json"
printf 'fs0:\\loader.efi\r\nreset -s\r\n' > "${RUN}/production-reject/startup.nsh"
run_vm "${RUN}/production-reject" production-reject
node tools/check-external-evidence.mjs rejection "${RUN}/logs/production-reject.log" 'test plan rejected by production loader'

mkdir -p "${RUN}/tampered/EFI/NvStraps"
cp -- "${MODEL}/NvStrapsLoader.efi" "${RUN}/tampered/loader.efi"
cp -- "${RUN}/plan.json" "${RUN}/tampered/EFI/NvStraps/plan.json"
printf 'changed successor' > "${RUN}/tampered/EFI/NvStraps/Next.efi"
printf 'fs0:\\loader.efi\r\nreset -s\r\n' > "${RUN}/tampered/startup.nsh"
run_vm "${RUN}/tampered" successor-reject
node tools/check-external-evidence.mjs rejection "${RUN}/logs/successor-reject.log" 'pinned successor missing or changed'

mkdir -p "${RUN}/restore-failure/EFI/NvStraps"
cp -- "${MODEL}/NvStrapsLoader.efi" "${RUN}/restore-failure/loader.efi"
cp -- "${RUN}/plan.json" "${RUN}/restore-failure/EFI/NvStraps/plan.json"
cp -- "${MODEL}/NvStrapsHandoffProbe.efi" "${RUN}/restore-failure/EFI/NvStraps/Next.efi"
printf 'permanent-write-failure' > "${RUN}/restore-failure/EFI/NvStraps/model-fault.txt"
printf 'fs0:\\loader.efi\r\nreset -s\r\n' > "${RUN}/restore-failure/startup.nsh"
if run_vm "${RUN}/restore-failure" restore-failure 20; then
  echo 'failed restoration unexpectedly returned to firmware' >&2; exit 1
else
  test "$?" -eq 124
fi
node tools/check-external-evidence.mjs rejection "${RUN}/logs/restore-failure.log" 'RESTORE FAILED; halted before firmware fallback'

test "${BEFORE}" = "$(sha256sum "${CODE}" | cut -d ' ' -f 1)"
cp -- "${RUN}/package/manifest.json" "${RUN}/logs/package-manifest.json"
printf '%s\n' \
  'PASS: disk-loaded native diagnostic on unmodified OVMF' \
  'PASS: diagnostic -> host plan -> immutable package -> EFI loader -> actual successor LoadImage/StartImage' \
  'PASS: the loader selected 8 GiB through Resizable BAR on the synthetic GPU, measured it and restored it on successor return' \
  'PASS: the plan extended a real bridge range on OVMF; the registers held it and returned to their first values' \
  'PASS: OVMF detached the EHCI driver and connected it again after restoration' \
  'PASS: production loader rejects synthetic plans; altered successor rejected before mutation' \
  'PASS: permanent write/restore failure halts before firmware fallback (expected VM timeout)' \
  'GPU model is synthetic. No claim about physical Turing, vendor flash, Windows or S3 resume.' \
  "OVMF code SHA-256 unchanged: ${BEFORE}" > "${RUN}/logs/RECEIPT.txt"
cat "${RUN}/logs/RECEIPT.txt"
