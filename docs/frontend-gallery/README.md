# Frontend gallery

The current English and Korean interface of the NvStrapsReBar app, in the order a user meets it:
home, the four install steps, and the pages used after installation.

> [!NOTE]
> These captures come from the production build running the repository's browser-preview
> fixtures, so every screen carries the "PREVIEW DATA" bar. They do not show native WebView2
> behaviour, native dialogs, firmware reads or writes, flashing, restarts, or results from NVIDIA
> hardware. They were taken in headless Chromium on Windows, so Korean text uses the bundled
> Pretendard and English text Segoe UI, as in the Windows app. The two screens of the Linux app
> were taken in headless Chromium on Linux, by the project's CI.

The 900 px captures show the smallest supported desktop window. Every image is captured at device
scale 2.

To capture the gallery again after the interface changes:

```sh
npm run build
node scripts/capture-frontend-gallery.mjs
```

The script replaces the PNGs of the system it runs on: the screens of the Linux app on Linux and
all the others on Windows. Pass name prefixes such as `11` to capture only those images, and set
`NVSTRAPS_GALLERY_CHROMIUM` to a Chromium binary when the browser bundled with `@playwright/test` is
not installed.

The screens of the Linux app need no Linux PC. The "Frontend and browser checks" job of the
[Tauri application workflow](../../.github/workflows/Tauri.yml) captures them on every run and
uploads them as the `linux-gallery` artifact, and the files here are copied from it.

## Home

### 1. Resizable BAR is on · English, 1180 × 760

After NvStrapsReBar has expanded the GPU, home shows its BAR size and links to the rest of the app:
BAR Settings, the per-game switches, steps for a BIOS or hardware change, and the
route that leaves the BIOS alone.

![English home screen with Resizable BAR on at 8 GiB](01-home-on-en-1180x760.png)

### 2. 처음 여는 화면 · 한국어, 1180 × 760

드라이버가 아직 실행된 적 없는 PC에서 앱을 열면 나오는 화면입니다. 지금 BAR 크기와 켰을 때의 크기, 사용자가
할 일 세 가지, 준비물, 설치 전에 확인한 항목이 나옵니다. 'BIOS 수정 없이'를 누르면 BIOS를 고치지 않는
방식으로 넘어갑니다.

![한국어 첫 화면: 256 MiB에서 8 GiB로 늘어나는 크기와 할 일 목록](02-home-start-ko-1180x760.png)

## Install

### 3. Choose the motherboard BIOS file · English, 1180 × 760

Step 1 of four. The screen shows the detected board and which file in the vendor download to choose.
The empty box opens the file chooser when pressed and takes a file dropped on it.

![English step 1 asking for the motherboard BIOS file](03-install-choose-file-en-1180x760.png)

### 4. 설치와 복구 방법 확인 · 한국어, 900 × 760

앱에 등록된 보드(MSI PRO Z690-A DDR4)에서는 설치 방법(M-FLASH)과 복구 방법(Flash BIOS Button)이 미리 골라져
있습니다. 고른 파일의 이름과 크기, 두 방법을 확인할 MSI 안내서 주소도 함께 나옵니다.

![900×760 한국어 설치·복구 방법 확인 화면](04-install-routes-ko-900x760.png)

### 5. Save to USB · English, 900 × 760

The install BIOS file passed the check. The screen lists what goes to the USB drive: the install
file under its original name, MSI.ROM for Flash BIOS Button recovery, and the instructions in
English and Korean.

![English Save to USB screen at the 900 px minimum width](05-install-save-en-900x760.png)

### 6. BIOS 화면에서 설치 · 한국어, 1180 × 760

2단계입니다. M-FLASH로 설치하는 순서, 바꿔야 할 BIOS 설정 세 가지(Above 4G Decoding 켜기, CSM 끄기,
Re-Size BAR 켜기), 설치가 잘못됐을 때 복구하는 방법이 나옵니다. BIOS 화면으로 다시 시작하기 전에 확인 창이
한 번 더 뜹니다.

![한국어 2단계: M-FLASH 설치 순서와 BIOS 설정](06-install-guide-ko-1180x760.png)

### 7. Record what you did in BIOS setup · English, 900 × 760

Back in Windows, the screen shows that NvStrapsReBar ran during this boot. The user then records
the two things only they can confirm: the M-FLASH install and the BIOS settings.

![English record screen after returning from BIOS setup](07-install-record-en-900x760.png)

### 8. 켤 준비 · 한국어, 1180 × 760

3단계입니다. GPU마다 지금 크기와 켰을 때의 크기가 나옵니다. '이 설정으로 저장'을 누르면 설정을 저장하고 다시
읽어 저장됐는지 확인하며, 설정은 다시 시작한 뒤에 적용됩니다.

![한국어 3단계: RTX 2080 SUPER를 256 MiB에서 8 GiB로 켜는 화면](08-turn-on-ko-1180x760.png)

## After installation

### 9. Only some GPUs are expanded · English, 900 × 760

With two GPUs, home shows which one is still at 256 MiB and links to BAR Settings.

![English home screen with one GPU expanded and one at 256 MiB](09-home-mixed-en-900x760.png)

### 10. BAR Settings · English, 1180 × 760

The expansion switch, the size each GPU gets after the next restart, and the advanced options
opened: which GPUs to expand and the motherboard-side BAR size.

![English BAR Settings with the advanced options open](10-bar-settings-en-1180x760.png)

### 11. Turn on for each game · English, 1180 × 760

The NVIDIA driver decides per game whether to use Resizable BAR. The page lists the games installed
on this PC first, including those the driver has no profile for. Elden Ring was switched on, so it
is listed under "Games changed on this PC"; the All games switch covers every game without its own
setting.

![English per-game page with Elden Ring switched on](11-games-en-1180x760.png)

### 12. BIOS를 고치지 않는 방식 · 한국어, 1180 × 760

PC를 켤 때 작은 EFI 프로그램을 Windows보다 먼저 실행해 GPU의 BAR 크기를 늘리고, BIOS
파일은 그대로 둡니다. USB에서 시험해 보거나 이 PC의 EFI 시스템 파티션에 설치할 수 있습니다.

![한국어 'BIOS 수정 없이' 화면](12-external-ko-1180x760.png)

## The home screens in the other language

The repository's two README files show the first screen and the home screen in their own language.
These are the two that the series above has only in the other one.

### 13. The first screen · English, 1180 × 760

![English first screen: 256 MiB now, 8 GiB when on, with the steps and what you need](13-home-start-en-1180x760.png)

### 14. Resizable BAR 켜짐 · 한국어, 1180 × 760

![한국어 홈 화면: Resizable BAR가 켜져 있고 GPU가 8 GiB인 화면](14-home-on-ko-1180x760.png)

## The Linux app

The Linux app has neither the per-game switches nor the route that leaves the BIOS alone, so its
home screen has two rows where the Windows app has four. The other screens are the same.

### 15. Resizable BAR is on · Linux, English, 1180 × 760

![English home screen of the Linux app with Resizable BAR on at 8 GiB and two rows below](15-linux-home-on-en-1180x760.png)

### 16. Resizable BAR 켜짐 · Linux, 한국어, 1180 × 760

![Linux 앱의 한국어 홈 화면: Resizable BAR가 켜져 있고 아래 항목이 둘인 화면](16-linux-home-on-ko-1180x760.png)

## Earlier captures

Captures of earlier interfaces were removed when this gallery was replaced. They remain in the
repository history: [the gallery as of v1.1.2](https://github.com/115dkk/NvStrapsReBar-Tauri/tree/v1.1.2/docs/frontend-gallery).

---

Captured from v1.1.7 in headless Chromium 151.0.7922.34 on Windows, at device scale 2 with reduced
motion. The screens of the Linux app were captured from v1.1.16 on the `ubuntu-latest` runner of
GitHub Actions, in the Chromium that `@playwright/test` installs there.
