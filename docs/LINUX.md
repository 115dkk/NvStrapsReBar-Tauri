# Linux support

The app runs on Linux x86-64, and its packages are part of every release (the work is recorded in
issue #63). The goal is everything the Windows app does except the per-game Resizable BAR
switches, which go through NVIDIA's Windows driver API and have no Linux counterpart. Until 1.1.9
the Linux build went out as a preview, in pre-releases of its own.

One user has reported a complete run of the 1.1.5 preview on a physical PC (issue #63: Ubuntu
26.10, MSI Z390-A PRO, RTX 2080 Ti), from making the BIOS file to Resizable BAR at 16 GiB. The
maintainers have not run it on a physical Linux machine themselves. What is listed as working
below is proven by tests against fixture trees, by QEMU with OVMF and a real kernel, and by the
packages installed in WSL, as stated for each item.

## Where it stands

| Part | State |
| --- | --- |
| The UEFI driver and the BIOS patching code | Never depended on the operating system |
| Reading the PC: GPUs, board and BIOS, the NvStrapsReBar variables, boot time, `nvidia-smi` | Works in the backend |
| Saving the configuration | Works in the backend, through the root helper below |
| Restarting, also into BIOS setup | Works in the backend, through systemd |
| The screens | Worded for Linux; Games, the external EFI route and the vendor Windows utility are not offered there |
| Packages | `.deb` and a signed `.rpm`, attached to every release beside the Windows files and offered as updates by an apt and a dnf repository. No AppImage, Snap or Flatpak |
| Turning it on without changing the BIOS (external EFI route) | Supported on Windows only for now. It has worked on one physical board; the Linux port waits until more boards show it is stable |
| Per-game settings | Not planned: they need NVAPI |

The client learns the host from `snapshot.platform.operatingSystem`. A message in
`src/i18n-catalog.ts` may carry a `linux` text for both languages, used on Linux in place of the
shared one; the browser preview shows the Linux screens with `?os=linux`.

## Where the facts come from

| Fact | Source |
| --- | --- |
| NVIDIA GPUs, their parent bridge and BAR ranges | `/sys/bus/pci/devices/*/{vendor,device,subsystem_vendor,subsystem_device,class,resource}`; the bridge is the parent directory of the device |
| GPU name | `/proc/driver/nvidia/gpus/<address>/information` (NVIDIA's driver), else the system's `pci.ids`, else the PCI IDs |
| Board and BIOS identity | `/sys/class/dmi/id/` (`board_*`, falling back to `sys_vendor` and `product_*`; `bios_*`) |
| UEFI or legacy boot | `/sys/firmware/efi` |
| `NvStrapsReBar` and `NvStrapsReBarStatus` | efivarfs, `/sys/firmware/efi/efivars/<name>-e3ee4a27-e2a2-4435-bba3-184ccad935a8` |
| Boot time | `btime` in `/proc/stat` |
| BAR1 size as the driver sees it | `nvidia-smi -q -x`, taken only from `/usr/bin`, `/usr/local/bin` or `/run/current-system/sw/bin`, and only if the file belongs to root, nobody else can write it, and nobody else can replace it in any directory on the way to it; `PATH` is not searched |

Only PCI domain `0000` is read: the configuration format names a GPU by bus, device and function.
A GPU that `nvidia-smi` reports in another domain is left out of the comparison as well.
A GPU that sits directly on the root bus, with no bridge above it, is an inventory error, as it is
on Windows.

## Privilege: the app stays a normal user

An efivarfs file starts with a four-byte attribute word and then holds the variable's data.
Anybody can read it; only root can write it. So on Linux the desktop application never runs as
root. The existing "administrator" step starts a small helper instead. The screens still treat
reading and saving as one permission, so the app shows the saved configuration only once the
helper is running, as it does with administrator rights on Windows.

```
NvStrapsReBar (your user, GTK and WebKit)
   │  pkexec → the polkit dialog asks for the password once
   ▼
nvstraps-rebar-helper (root, no GUI libraries)
   │  JSON lines on stdin/stdout
   ▼
/sys/firmware/efi/efivars/NvStrapsReBar-e3ee4a27-…
```

The helper (`crates/nvstraps-linux-helper`) lives as long as the application and ends when its
input closes; the application, which cannot signal a root process, never waits for it. It accepts two requests, write the configuration and delete it. No request can name
a variable. It checks every write itself, whatever the application already checked: the bytes must
decode as a configuration and must be exactly what the encoder emits for it.

Two efivarfs rules shape the write, both seen on Linux 6.8 under OVMF:

- A variable outside efivarfs' own allow list is created **immutable**. A second write, or a
  delete, fails with `EPERM` until the flag is cleared (`FS_IOC_SETFLAGS`), so the helper clears
  it first.
- Each `write` call is one `SetVariable`. The helper passes the attribute word and the data in a
  single call and reads the file back.

Without polkit's `pkexec` the step reports that it is missing. Starting the application itself as
root also works (the helper is then started directly), but a graphical application running as
root is not the supported way.

## Packages

`npm run build:linux-packages` writes `nvstraps-rebar_<version>_amd64.deb` and
`nvstraps-rebar-<version>-1.x86_64.rpm` under `target/release/bundle/`
(`src-tauri/tauri.linux.conf.json`). Both install the same files:

| Path | What |
| --- | --- |
| `/usr/bin/nvstraps-rebar` | the application |
| `/usr/lib/nvstraps-rebar/nvstraps-rebar-helper` | the root helper, the static build that the QEMU proof boots |
| `/usr/lib/nvstraps-rebar/` | the UEFI driver and the other bundled files |
| `/usr/share/polkit-1/actions/io.github.nvstrapsrebar.helper.policy` | lets `pkexec` start that one helper path after an administrator's password |
| `/usr/share/applications/nvstraps-rebar.desktop` | the menu entry |

The `.deb` depends on `pkexec` (or `policykit-1` on older releases) and the `.rpm` on `polkit`.
An installed application takes the helper from that system path, and only if it passes the same
ownership check as any other system program; a build from source takes the one beside it.

`npm run check:linux-packages` checks the two packages: their names and contents, their
dependencies, that the packaged helper is static and answers, and that the policy names the path
the helper is installed to. The Tauri workflow's Linux job runs it with `--install`, which also
installs the `.deb` on the runner, starts the installed helper as root with no input, and keeps
the installed application running under a virtual display.

On Fedora, install the `.rpm` with `sudo dnf install ./nvstraps-rebar-<version>-1.x86_64.rpm`.
`dnf` installs a local file without checking its signature. Removing the package also removes
`/usr/lib/nvstraps-rebar`: the `.rpm` carries a post-remove script for that, because it does not
own the `external` directory inside.

### The apt repository

On Debian and Ubuntu the app can also come from the project's apt repository, and `apt` then
offers each new version with the system's other updates:

```
sudo install -d -m 755 /etc/apt/keyrings
curl -fsSL https://115dkk.github.io/NvStrapsReBar-Tauri/apt/nvstraps-rebar.asc | sudo tee /etc/apt/keyrings/nvstraps-rebar.asc >/dev/null
echo "deb [arch=amd64 signed-by=/etc/apt/keyrings/nvstraps-rebar.asc] https://115dkk.github.io/NvStrapsReBar-Tauri/apt preview main" | sudo tee /etc/apt/sources.list.d/nvstraps-rebar.list
sudo apt update
sudo apt install nvstraps-rebar
```

The suite is called `preview` because the repository was first published while the Linux build
was one. The name stays: `apt` stops updating from a repository it already knows when the suite
or the label changes, until the user accepts the change by hand. The repository holds the `.deb`
of every published version and is signed with the key described under "The rpm signature" below;
`signed-by` makes that key valid for this repository only.

GitHub Pages serves it. The `Linux repository` workflow (`LinuxRepository.yml`) builds it from
nothing each time: it downloads the `.deb` of every published release that carries one, which
includes the `linux-preview-*` pre-releases up to 1.1.9
(`scripts/build-apt-repository.sh`), signs the `Release` file in the one step that sees the key
(`scripts/sign-apt-repository.sh`) and runs `apt-get update` against the result with only that
key trusted (`scripts/check-apt-repository.sh`) before it publishes. The Release workflow
runs it after each new release, and a maintainer can start it by hand from `master`. Pull request
builds run `scripts/test-apt-repository.sh`, which does the same with a key made for the run and
also checks that an unsigned repository, a repository signed by another key and a package list
changed after signing are refused.

### The dnf repository

On Fedora the app can come from the project's dnf repository in the same way:

```
sudo curl -fsSL -o /etc/yum.repos.d/nvstraps-rebar.repo https://115dkk.github.io/NvStrapsReBar-Tauri/rpm/nvstraps-rebar.repo
sudo dnf install nvstraps-rebar
```

The first time, `dnf` shows the key it is about to trust and asks. It is the key described under
"The rpm signature" below, so compare the fingerprint. The `.repo` file asks for both checks,
`gpgcheck` for the packages and `repo_gpgcheck` for the repository's metadata, so a package from
the repository is installed only with a valid signature, unlike a local file.

The repository holds the `.rpm` of every published version that is signed with that key. The
1.1.5 preview is not in it, because its `.rpm` was published before packages were signed.

The same workflow builds it beside the apt repository. `scripts/build-dnf-repository.sh` takes
the `.rpm` of every release that carries one, leaves out a package without a signature, stops at
one signed with another key, and writes the metadata with `createrepo_c`.
`scripts/sign-dnf-repository.sh` signs `repomd.xml` in the step that sees the key, and
`scripts/check-dnf-repository.sh` asks `dnf` which version it would install, in an install root
made for the run and with only that key trusted. Pull request builds run
`scripts/test-dnf-repository.sh` with keys made for the run; it also checks that an unsigned
repository, a repository signed by another key, metadata changed after signing and a package
signed with another key are refused.

### The rpm signature

Every version after 1.1.5 carries a signed `.rpm`. The Release workflow signs it with the
project's OpenPGP key and publishes the public key,
[`RPM-GPG-KEY-nvstraps-rebar`](RPM-GPG-KEY-nvstraps-rebar), beside the packages.

- RSA-4096, signing only, made 2026-11-11, no expiry
- Fingerprint: `F71DB90B8FF84EC454D42763FBA1244710950726`

rpm on Fedora 45 (RPM 6) refuses a package that has no signature, and one whose key it has not
imported. With the key imported, `rpm --checksig` reports the package as OK and `rpm -i` installs
it:

```
sudo rpm --import https://github.com/115dkk/NvStrapsReBar-Tauri/releases/download/v<version>/RPM-GPG-KEY-nvstraps-rebar
rpm --checksig nvstraps-rebar-<version>-1.x86_64.rpm
```

The key comes from the same place as the package, so compare the fingerprint above when importing
it for the first time: `rpmkeys --list` (RPM 6) or `gpg --show-keys` on the file prints it.

The private key is not in this repository; it exists only as the GitHub Actions secret
`NVSTRAPS_RPM_SIGNING_KEY`. The Release workflow's Linux job gives it to one step,
`scripts/sign-linux-rpm.sh`, which signs only if the secret is the key above, and
`tools/publish-release.mjs` publishes an `.rpm` only if it verifies against the public key
(`scripts/check-rpm-signature.sh`). Pull request builds are not given the key; they run
`scripts/test-rpm-signing.sh`, which proves the same scripts with keys made for that run. If the
secret is ever lost, a new key replaces this one here and users import it once more.

The `.deb` itself is not signed: `apt` checks the signatures of repositories, not of a local
file. The apt and dnf repositories above are signed with this key.

There is no AppImage: root cannot read files inside an AppImage's mount, so `pkexec` could not
start a helper from there.

There is no Snap or Flatpak either. Saving the configuration needs a root-owned helper at a fixed
path and a polkit policy in `/usr/share/polkit-1/actions`, and both formats exist to keep an
application from installing such files on the system. Either would need the helper rebuilt as a
system service with its own review by the store, and a Flatpak would still need that service
installed from a `.deb` or `.rpm`.

## The desktop

- **Rendering beside NVIDIA's driver.** WebKitGTK, which shows the app's window, has known
  faults beside NVIDIA's own driver: a blank or flickering window under X11, and under Wayland
  desktops that insist on explicit sync (KDE Plasma, Hyprland) the app loses its connection at
  the first frame (`Error 71 (Protocol error) dispatching to Wayland display`). An environment
  variable avoids each fault, and none is right for every session, so the app sets one at
  startup according to the session. The table is the one the
  [`webkit2gtk-nvidia-quirk`](https://crates.io/crates/webkit2gtk-nvidia-quirk) crate keeps
  current with the reports:

  | Session | Variable the app sets |
  | --- | --- |
  | X11 | `WEBKIT_DISABLE_DMABUF_RENDERER=1` |
  | Wayland, Hyprland | `WEBKIT_DISABLE_DMABUF_RENDERER=1` |
  | Wayland, KDE Plasma | `__NV_DISABLE_EXPLICIT_SYNC=1` |
  | Wayland, another desktop, with NVIDIA's newer Wayland library (`egl-wayland2`, driver 560 or later) | none |
  | Wayland, another desktop, without it | `__NV_DISABLE_EXPLICIT_SYNC=1` |

  Nothing is set when the boot GPU does not run NVIDIA's driver (nouveau included). Nothing is
  set either when `WEBKIT_DISABLE_DMABUF_RENDERER`, `__NV_DISABLE_EXPLICIT_SYNC`,
  `WEBKIT_DISABLE_COMPOSITING_MODE` or `WEBKIT_DMABUF_RENDERER_FORCE_SHM` is set already, so
  starting the app with one of them is how to choose yourself:
  `WEBKIT_DISABLE_COMPOSITING_MODE=1 nvstraps-rebar` turns accelerated drawing off altogether.
  `WEBKIT2GTK_NVIDIA_QUIRK_VERBOSE=debug nvstraps-rebar` prints what was found and chosen.
  Tauri's guide lists the variables
  ([Linux Graphics Issues](https://v2.tauri.app/develop/debug/linux-graphics/)). Its example
  sets the first one for every session; the app does not, because that leaves a transparent
  window under KDE Plasma on an RTX 2060 SUPER
  ([WebKit bug 280210](https://bugs.webkit.org/show_bug.cgi?id=280210), comment 14).
- **File chooser.** GTK shows the desktop's own file chooser (the file manager's on GNOME and
  KDE) only when it goes through xdg-desktop-portal, which it does outside a sandbox only if
  `GTK_USE_PORTAL=1` is set. With the variable set and no portal behind it, choosing a file shows
  nothing. So the app asks the portal for its file chooser first (version 3 or later, which GTK
  needs for folders) and, if it answers, starts itself again with the variable set. Without a
  portal the GTK dialog stays. The app opens the chooser itself (`choose_path`), as a modal child
  of its window: the desktop keeps it on top of the app and gives it no minimize or maximize
  button. The dialog plugin, which Windows uses, gives the chooser no parent window on Linux. The
  chooser gets no file type filter. On the Ubuntu 26.10 desktop of issue #63 it listed no file at
  all under a pattern filter, "*.*" included, and the cause was not found; BIOS files also have
  no fixed extension (MSI names them after the version, such as `E7B98IMS.1F0`).
- **Title bar.** On a Wayland desktop that leaves the title bar to the window, as GNOME does, GTK
  draws it in the desktop theme's colour. The app gives it the colour of the app bar below: the
  main window carries a style class of its own, and the colour rules apply to any header bar
  inside that window, so a dialog keeps the desktop's colours. Where the desktop draws the title
  bar (X11), nothing changes. Up to 1.1.9 the window library (tao) built the header bar on
  Wayland and the rules named its place in the window. tao 0.37, which came with Tauri 2.12 in
  1.1.10, builds none and GTK adds its own, so the rules matched nothing and 1.1.10 showed the
  theme's title bar ([#85](https://github.com/115dkk/NvStrapsReBar-Tauri/issues/85)).
- **Window background.** The main window's own background is the app's background colour
  (`backgroundColor` in `src-tauri/tauri.conf.json`, the same value as `--bg` in
  `src/styles.css`; a test keeps the two equal). Tauri gives it to the GTK window and to WebKit.
  Up to 1.1.12 it was the desktop theme's. On the GNOME desktop of
  [#89](https://github.com/115dkk/NvStrapsReBar-Tauri/issues/89) the window showed Adwaita Dark's
  grey below the title bar for a moment before the page was drawn, so the title bar stood apart
  from the page. In the same report a strip stayed under the title bar buttons after the pointer
  passed over them; its colour in the reporter's video matches that grey, but it was not
  reproduced (see below).
- **Drop-down choices.** WebKitGTK hands the list of a `<select>` to GTK, which draws it in the
  desktop theme, unlike the rest of the app
  ([#91](https://github.com/115dkk/NvStrapsReBar-Tauri/issues/91)). The app draws its own lists
  (`src/guided/select.tsx`), on Windows as well, with the keys a select has. A list opens
  downwards unless fewer than five rows fit below its control, has the control's edges, shows its
  scroll bar only under the pointer, and does not scroll itself when the pointer rests on an
  option cut by its edge: 1.1.13 did all four differently, which the reporter of #89 saw on GNOME.
  On Fedora 45 in WSL, in WebKit2 4.1, the size list opened below its control at 1180x760 with
  the control's left edge and width, and the pointer resting on the option cut by its lower edge
  left the list's scroll position at 0.
- **Mouse buttons.** Page changes go into the webview's history, so the mouse's back and forward
  buttons move between pages. On Linux wry turns those buttons into `history.back()` and
  `history.forward()`; WebView2 does the same by itself.
- **Window size.** The window opens with the size, position and maximized state it was closed
  with. Wayland does not let a program place its own window, so there only the size and the
  maximized state come back. On Windows `tauri-plugin-window-state` keeps all three. On Linux it
  keeps the position, and `src-tauri/src/linux/window_size.rs` keeps the size and the maximized
  state in `window-size.json`: with the plugin, a window that started maximized and was then
  un-maximized did not return to its earlier size, and the next run opened it as large as the
  screen. The module gives such a window its last normal size back. GNOME's window manager
  reports a maximized window as tiled as well, so the module looks at the maximized state first;
  1.1.8 skipped every tiled window and so never saved the maximized state on GNOME. A window
  tiled to one side of the screen opens the next time at its last normal size.

The Linux packages go out with the Windows files, in one release. The Release workflow's Linux
job builds them on Ubuntu 22.04, the oldest supported release, signs the `.rpm` and runs the same
check with `--install`; the publish job creates the release only when that job and the Windows
job both succeeded, and lists the checksums of all four downloads in `SHA256SUMS.txt`. Up to
1.1.9 the packages were published by hand, as pre-releases tagged `linux-preview-<version>`.

## Restart

Restarts go to systemd as the signed-in user: `systemctl reboot`, and
`systemctl reboot --firmware-setup` for BIOS setup, which is offered only when the firmware
advertises it (`OsIndicationsSupported`, bit 0). The helper is never used for this, and no
`--force` or inhibitor override is passed: logind applies its own rules about other signed-in
users and shutdown inhibitors to the person at the keyboard, and may ask for a password. On a
system without systemd the app says so; restart by hand.

## Proof, and what it does not show

- **Fixture trees.** Every reader takes its filesystem roots as a parameter; `cargo test` builds
  small `/sys` and `/proc` trees for them. The Tauri workflow's Linux job runs these, Clippy and
  the release build on Ubuntu.
- **OVMF and a real kernel.** `npm run test:qemu:linux-helper` boots a stock Ubuntu kernel on OVMF
  with the driver injected, three times, with the production static helper as the only writer of
  the variable. Boot 1: the driver reports Unconfigured, the helper writes a configuration, a
  normal user reads it and can neither change nor delete it. Boot 2: the driver reports that it
  acted on that configuration; the helper replaces the now-immutable variable with a longer and a
  shorter one, refuses invalid bytes, and deletes it. Boot 3: the driver reports Unconfigured
  again.
- **The packages in WSL.** The published 1.1.5 packages were installed on Debian 13 (`apt`) and
  Fedora 45 (`dnf`, on a fresh image, so every dependency came from Fedora's repositories). On
  both: the installed files match the package, the helper is owned by root and answers as root,
  polkit lists the action with the helper's path, and the app starts under WebKitGTK and shows
  its first screen. The helper in the `.rpm` is byte for byte the one in the `.deb`, which the
  QEMU run above was repeated with. WSL is not a UEFI boot and has no local desktop session, so
  the app stops at "UEFI startup is required" and `pkexec` refuses.
- **The desktop changes, on Fedora 45 in WSL**, with a build of the source after 1.1.5: the file
  chooser was seen going to the portal (`OpenFile` on `org.freedesktop.portal.FileChooser`) and
  staying with GTK when no portal answers, the title bar took the app bar's colour under a
  Wayland compositor, and a window closed at 1000x700 opened at 1000x700. The published 1.1.5
  never asked the portal on the same system.
- **The chooser and the window size, on Fedora 45 in WSL**, with a build of the source after
  1.1.7. Pressing the empty file box sent `OpenFile` to the portal with the app window as the
  parent (`x11:` and the window's id), `modal` true and an empty filter list. A window resized
  to 1000x700 opened at 1000x700; maximized, it opened maximized; un-maximized after that, it
  returned to 1000x700 under X11 (openbox) and under Wayland (weston), and opened at 1000x700
  again. Not shown: GNOME's own chooser and window manager. Nautilus as the chooser did not
  show a window in WSL, so the empty file list of issue #63 was not reproduced.
- **The maximized state under GNOME's window manager, on Fedora 45 in WSL**, with a build of the
  source after 1.1.8. mutter 51 ran headless as the Wayland compositor and took key presses
  through its remote desktop interface. It tells a GTK 3 window that the user maximized
  `MAXIMIZED` together with `TILED`. With a build of the 1.1.8 code, `window-size.json` stayed at
  `"maximized":false` after the window was maximized and closed. With the new build it became
  `true`, the next run opened maximized, and un-maximizing returned the window to 1000x700 and
  the file to `false`. A window tiled to the left half of the screen was saved as not maximized,
  at 1000x700. Not shown: GNOME Shell with its extensions (Ubuntu adds a tiling extension of its
  own), and GNOME on X11.
- **The title bar, in an Ubuntu 24.04 container** (GTK 3.24.41, WebKitGTK 2.52), with release
  builds of 1.1.10 and of the source after it, under weston 13 with the Yaru-dark and the Adwaita
  theme. 1.1.10 showed the theme's title bar above the app bar, as in the screenshot of issue
  #85. The new build showed one colour from the top edge of the window down: `#11161d` in the
  title bar and in the app bar, with no line between them. A plain GTK 3 window with the same
  class and rules took the colour while a dialog of the same program kept the theme's header
  bar. Under headless mutter 46, GNOME's window manager, a GTK 3 window gets the same header bar
  from GTK as under weston (`headerbar.titlebar.default-decoration`, directly inside the window).
  Not shown: GNOME Shell on the reporter's Ubuntu 26.10, the minimize and maximize buttons
  (weston offers only the close button), and a desktop that draws the title bar itself.
- **The window background, the drop-down lists and the mouse buttons, on Fedora 45 in WSL**
  (GTK 3.24.52, WebKitGTK 2.54.2), with the release build of 1.1.12 and builds of the source
  after it. Under weston 15 (X11 back end, drawn in software) with Adwaita Dark, the screen was
  photographed every tenth of a second while the app started: 1.1.12 showed `#353535` below its
  title bar in four photographs, the new build `#11161d` from the first photograph that showed
  the window. The browser preview, opened in a GTK 3 window with WebKit2 4.1 at 1180x760 and
  900x620, drew both lists itself in `#181f28`; the 35-option list opened above its control and
  stayed inside the window. A first version cut the longest option of the size list short:
  WebKitGTK adds the list's scroll bar after the list is measured. A simulated-machine build on
  Xvfb, driven through WebKitWebDriver, went from the first page to the install page; X button 8
  (xdotool) went back one page, button 9 forward one, button 8 back again. Not shown: the strip
  under the title bar buttons, which neither build showed in weston's software drawing; GNOME
  Shell and NVIDIA's driver, under which the reporter saw it, were not available.
- **The rendering variables, in an Ubuntu 24.04 container** (WebKitGTK 2.52, no GPU), with a
  build of the source after 1.1.11. `scripts/test-linux-rendering.sh` gives the app a stand-in
  GPU tree in a private mount namespace (a boot GPU with NVIDIA's vendor id, bound to a driver
  named `nvidia`) and reads the environment of WebKit's web process. Eight sessions gave the
  variable of the table above, including none on another GPU and none added to a variable the
  user had set; the same script reports five failures on a build without the change. The Tauri
  workflow's Linux job runs it on the installed package. With a file chooser portal answering,
  the app started itself again and had both `GTK_USE_PORTAL=1` and the rendering variable in its
  own environment and in the web process's. With each of the two variables the app showed its
  first screen, under Xvfb and under weston 13, drawn in software. Not shown: an NVIDIA GPU or
  NVIDIA's driver. That a variable cures a fault on a real PC rests on the reports the table was
  made from; no such fault has been reported with this app.
- **The rpm signature, on Fedora 45 in WSL.** The published 1.1.7 preview: `rpm -i` refused the
  `.rpm` until the key was imported from the same release (`rpm --import` with the release's
  address, and the imported key had the fingerprint above). After that `rpm --checksig` reported
  the package as OK, `rpm -i` installed it, `rpm -V` found nothing wrong and the app started.
  Before the preview, with a copy signed by `scripts/sign-linux-rpm.sh` with a key made for the
  test: `dnf install` of the local file installed it with and without the key, and `rpm -i`
  refused an unsigned package on the same system.
- **The apt repository, on Debian 13 in WSL.** With the commands above, `apt` took the key (the
  fingerprint above), offered the newest preview and upgraded an installed 1.1.5 to 1.1.8, and
  later 1.1.8 to 1.1.9; `dpkg --verify` found nothing wrong after either.
- **The dnf repository.** Before it was first published, `scripts/test-dnf-repository.sh` passed
  with dnf 4.23 and RPM 4.20 on Debian 13 in WSL, with dnf 5.4 and RPM 6.1 on Fedora 45 in WSL,
  and with dnf 4.5 and RPM 4.17 on the Ubuntu 22.04 runner that builds the repository. The
  published repository, on Fedora 45 in WSL with neither the package nor the key present: with
  the two commands above, `dnf` imported the key (the fingerprint above) from the repository,
  listed 1.1.7, 1.1.8 and 1.1.9, installed 1.1.7 and upgraded it to 1.1.9; `rpm -V` found
  nothing wrong.
- **A physical PC, reported by a user.** See the top of this page. The report does not include
  the sysfs GPU inventory or the state of efivarfs on that board.
- **Not shown.** QEMU has no NVIDIA GPU. The maintainers have not run a physical board. Nothing
  has run with SELinux enforcing (WSL has none), on a Fedora Atomic desktop, or from an installed
  `.rpm` on a real Fedora PC.

## Trying it on a real PC

Nothing below writes to the firmware or restarts the PC. On Ubuntu 24.04, with Rust and Node.js 24
installed:

```bash
sudo apt-get install --yes libwebkit2gtk-4.1-dev libjavascriptcoregtk-4.1-dev libgtk-3-dev \
  libsoup-3.0-dev librsvg2-dev libayatana-appindicator3-dev libxdo-dev libssl-dev build-essential
npm ci
npm run prepare:desktop

# What the app reads on this PC: GPUs, board identity, firmware access, how it judges board and
# GPU support, and the driver's current state. The BAR1 inspection among them needs NVIDIA's driver.
cargo test -p nvstraps-rebar current_machine -- --ignored --nocapture
# Needs NVIDIA's driver: checks that nvidia-smi's XML has what the app expects.
cargo test -p nvstraps-rebar installed_nvidia_smi -- --ignored --nocapture
```

The output of these two commands is the most useful thing to attach to a report.
