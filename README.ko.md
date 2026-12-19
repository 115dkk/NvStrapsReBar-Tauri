# NvStrapsReBar

**ReBAR 지원 없이 나온 메인보드에서 NVIDIA Turing GPU(GTX 1600 / RTX 2000)의 Resizable BAR를
켜는 도구입니다.**

[English README → README.md](README.md)

Turing GPU는 하드웨어로는 Resizable BAR를 지원하지만 NVIDIA가 끝내 켜 주지 않았고, 오래된
메인보드에는 BIOS 설정에 ReBAR 항목 자체가 없습니다. NvStrapsReBar가 이 틈을 메웁니다. 부팅
때 Windows보다 먼저 실행되는 작은 UEFI 드라이버가 GPU의 BAR(CPU가 VRAM을 읽고 쓸 때
거치는 주소 영역)를 기본 256 MiB에서 VRAM 전체 크기까지 넓혀 줍니다. 이 저장소는 원본
C/C++ [NvStrapsReBar](https://github.com/terminatorul/NvStrapsReBar)를 안정판 Rust로 다시 만든
것으로, BIOS 이미지를 준비하고 드라이버 설정을 고치는 Rust/Tauri 앱까지 함께 들어 있습니다.
앱은 Windows와 Linux에서 씁니다.

![Resizable BAR가 꺼진 PC에서 앱을 열면 나오는 첫 화면: 지금 256 MiB, 켜면 8 GiB, 할 일과 준비물](docs/frontend-gallery/02-home-start-ko-1180x760.png)

*첫 화면입니다. 미리보기 빌드의 예시 데이터로 찍었고, 맨 위의 띠가 그 표시입니다.
[다른 화면 보기](docs/frontend-gallery/README.md)*

## 앱 받기

**Windows.** [최신 릴리스](https://github.com/115dkk/NvStrapsReBar-Tauri/releases/latest)에서
`NvStrapsReBar-windows-x64-setup.exe`를 받아 실행하세요. 설치하지 않고 쓰려면
`NvStrapsReBar-windows-x64.zip`을 받아 풀고 `NvStrapsReBar.exe`와 `NvStrapsReBar.ffs`를 같은
폴더에 두세요. 어느 쪽이든 WebView2가 있는 Windows x64가 필요합니다. Windows 11과 업데이트된
Windows 10에는 WebView2가 이미 들어 있습니다. 릴리스의 `SHA256SUMS.txt`에 모든 파일의 체크섬이
있습니다.

**Linux.** Linux 패키지도 같은 [최신 릴리스](https://github.com/115dkk/NvStrapsReBar-Tauri/releases/latest)에
들어 있습니다. 배포판에 맞는 패키지를 받아 Ubuntu
22.04 이상과 Debian 12 이상에서는 `sudo apt install ./nvstraps-rebar_<버전>_amd64.deb`로,
Fedora에서는 `sudo dnf install ./nvstraps-rebar-<버전>-1.x86_64.rpm`으로 설치하세요.
[apt 저장소나 dnf 저장소](https://115dkk.github.io/NvStrapsReBar-Tauri/)를 추가하면 새 버전을
시스템의 다른 업데이트와 함께 받습니다. 게임마다
켜기와 BIOS를 고치지 않는 방식을 뺀 나머지는 Windows 앱과 같습니다. 동작 방식, 지금까지 확인한
것, `.rpm` 서명을 확인하는 법은 [docs/LINUX.md](docs/LINUX.md)(영어)에 있습니다.

## 앱이 안내하는 순서

앱은 PC 상태에 맞는 화면으로 열리고, 화면마다 할 일 하나만 보여 줍니다. 설치는 네 단계로
진행하며, 중간에 앱을 닫아도 다음에 열면 같은 단계에서 이어집니다.

1. **준비**: 내 메인보드의 공식 BIOS 파일을 고르고 설치·복구 방법을 확인합니다. 앱에 등록된
   보드는 방법을 미리 채워 두고, 다른 보드는 설명서를 보고 질문 세 개에 답합니다. Above 4G만
   있는 오래된 보드는 분석기가 권하는 BIOS 패치도 확인합니다. 앱이 NvStrapsReBar DXE 드라이버를
   넣고 검사한 뒤, 새 BIOS 파일·손대지 않은 원본·체크섬·따라 하기 안내(영어·한국어)를 USB에
   저장합니다. 앱이 복구 파일 이름을 아는 보드(MSI PRO Z690-A DDR4의 `MSI.ROM`)에서는 원본
   사본을 그 이름으로 묶음 옆에도 저장합니다.
2. **설치**: 앱에서 BIOS 화면으로 다시 시작해 M-FLASH나 플래시백 버튼처럼 보드 제조사 도구로 새
   파일을 설치하고, 안내된 설정을 바꿉니다. Windows로 돌아오면 앱이 NvStrapsReBar 실행을 확인하고,
   BIOS 화면에서 한 일을 기록합니다.
3. **켜기**: 권장 크기를 저장하고(버튼이 확인 역할을 하며, 앱이 값을 다시 읽어 확인합니다) 다시
   시작합니다.
4. **마무리**: 앱이 NVIDIA 드라이버가 알려 주는 BAR 크기를 확인합니다. 게임마다 켜는 일은 그
   뒤에 마무리 화면과 홈에서 고를 수 있습니다.

설치가 끝나면 홈에 NVIDIA GPU마다 지금 BAR 크기가 나옵니다. **BAR 설정**에서는 Resizable BAR
확장을 켜고 끄고, GPU마다 크기를 정하거나 빼고, 필요한 보드에는 메인보드 쪽 BAR 크기 제한도
정합니다. 여기서 저장할 때는 확인 한 번이면 되고, 다음 재시작 때 적용됩니다. 이미 다른 도구로
원본 NvStrapsReBar를 설치해 뒀더라도, 앱이 넓어진 BAR를 알아보고 같은 UEFI 변수를 그대로
편집합니다.

![설치 뒤의 홈: Resizable BAR가 켜져 있고 GPU가 8 GiB이며, 아래에 BAR 설정, 게임마다 켜기, BIOS나 하드웨어를 바꿀 때 할 일이 있습니다](docs/frontend-gallery/14-home-on-ko-1180x760.png)

Linux 앱에서는 같은 화면에 항목이 둘 적습니다.

![설치 뒤 Linux 앱의 홈: Resizable BAR가 켜져 있고 GPU가 8 GiB이며, 아래에는 BAR 설정과 BIOS나 하드웨어를 바꿀 때 할 일만 있습니다](docs/frontend-gallery/16-linux-home-on-ko-1180x760.png)

Windows 앱에만 있는 것이 둘이고, 이유는 서로 다릅니다. 게임마다 켜기는 NVIDIA의 Windows 드라이버에
있는 게임별 프로필을 고치는데, Linux에는 그 프로필이 없어 넣을 수 없습니다. BIOS를 고치지 않는
방식은 실제 PC 한 대에서 작동을 확인했을 뿐이고, 여러 보드에서 안정적인지는 아직 확인하지 못했습니다.
그래서 Linux 지원은 미뤘습니다.

## 필요한 것

- NVIDIA Turing GPU: GTX 1600 또는 RTX 2000 시리즈
- UEFI 모드로 부팅하는 메인보드. BIOS 설정에서 **Above 4G Decoding**은 켜고 **CSM**은 꺼야
  합니다.
- 내 보드와 리비전에 맞는 공식 BIOS 이미지, 그리고 실제로 되는 플래시 방법과 복구
  방법(플래시백 버튼, 듀얼 BIOS, SPI 프로그래머 등)
- 관리자 권한을 쓸 수 있는 Windows 계정 (UEFI 변수를 읽고 쓰는 데 필요합니다). 필요해지면
  앱에 '관리자 권한으로 다시 열기' 버튼이 나옵니다. Linux에서는 '관리자 권한 승인'을 누르면
  시스템의 암호 창이 열리며, 관리자 암호가 필요합니다.

GTX 1000(Pascal) 이하는 지원하지 않습니다. BAR가 바뀌면 Windows용 NVIDIA 드라이버가 죽기
때문에, 앱에서도 아예 고를 수 없습니다.

## 지금 상태

드라이버를 실제 보드에 플래시해 돌린 보고가 네 건 있습니다. 세 건은 BAR1이 커졌고(Windows
두 건, Linux 한 건), 한 건은 보드의 플래시 도구가 고친 BIOS 파일을 받지 않았습니다.
[시험된 하드웨어](docs/TESTED_HARDWARE.md)(영어)에 보고마다 보드, BIOS 버전, GPU, 운영체제, 결과가 있고,
근거가 된 이슈로 가는 링크가 붙어 있습니다. 아직 아무도 보고하지 않은 항목도 거기에 있습니다. 직접
시험한 결과는
[하드웨어 보고](https://github.com/115dkk/NvStrapsReBar-Tauri/issues/new?template=1-hardware-report.yml)로
알려 주세요.

다른 보드는 여전히 각자의 첫 시도입니다. BIOS 플래시가 잘못되면 보드가 안 켜질 수 있으니, 복구
방법이 실제로 되는지 확인한 다음에만 진행하세요. MSI PRO Z690-A DDR4(MS-7D25)는 문서에 있는
M-FLASH 설치와 Flash BIOS Button 복구 방법을 앱이 미리 채워 주고, 다른 보드에서는 직접 고릅니다.

드라이버가 들어갈 부분에 제조사 서명이 걸려 있어 고친 BIOS 파일을 받지 않는 보드도 있습니다
([이슈 #54](https://github.com/115dkk/NvStrapsReBar-Tauri/issues/54)). 앱은 그런 파일을 만들기 전에
알려 줍니다. 이런 보드를 위해 BIOS를 건드리지 않는 방법도 있습니다. USB나, 별도 부팅 항목을
만든 EFI 시스템 파티션에서 작은 EFI 프로그램을 Windows보다 먼저 실행해 GPU의 BAR1을 옮깁니다.
릴리스 빌드는 서명되어 있어, BIOS 설정에서 프로젝트 인증서를 한 번 등록하면 Secure Boot를 켠 채
쓸 수 있습니다(방법은 앱이 안내합니다). 부팅 화면을 출력하는 GPU는 옮기지 못합니다. Windows 앱에서
지원하며, 지금까지 실제 보드 한 대에서 Secure Boot를 끄고 USB로 부팅해 작동을 확인했습니다. 다른 보드,
PC에 설치하는 방식, Secure Boot를 켠 실제 보드의 결과는 아직 없습니다([자세히](docs/EXTERNAL_EFI.md)).

앱은 Windows x64와 Linux x86-64에서 돕니다([docs/LINUX.md](docs/LINUX.md)). 게임마다
켜기는 NVIDIA의 Windows 드라이버 API를 쓰므로 Windows에만 있습니다. macOS에는 Turing GPU용 NVIDIA
드라이버 자체가 없습니다. UEFI 드라이버는 그 뒤에 어떤 운영체제가 부팅되든 상관하지 않습니다.

## 결과 확인

`nvidia-smi -q -d memory`를 돌려 보거나, 앱 첫 화면만 봐도 됩니다. 확장된 GPU는 새 BAR
크기가 초록색으로 나옵니다. NVIDIA 드라이버는 Resizable BAR를 게임마다 따로 적용합니다.
**게임마다 켜기** 화면에는 Steam, Epic Games, GOG로 이 PC에 설치한 게임이 먼저 나오고, 게임을
검색할 수도 있습니다. 드라이버 목록에 없는 게임은 켤 때 앱이 그 게임의 프로필을 만들고, 어느
목록에도 없는 게임은 실행 파일을 골라 추가할 수 있습니다. **모든 게임**을 켜면 따로 정한 값이
없는 게임에 한꺼번에 적용됩니다. 앱이 프로필을 처음 바꿀 때 그 프로필의 바꾸기 전 값을 기록하고,
같은 화면에서 그 값으로 되돌립니다. 다른 NVIDIA 설정은 건드리지 않으므로 드라이버를 업데이트한
뒤에도 되돌릴 수 있습니다. 바꾼 설정은 게임을 다시 실행하면 적용되고, 앱을
관리자 권한으로 실행해야 바꿀 수 있습니다. 설정 번호는
[NVIDIA Profile Inspector](https://github.com/Orbmu2k/nvidiaProfileInspector)에서 가져왔고,
드라이버와는 NVIDIA가 공개한 NVAPI로 주고받습니다.

## 하드웨어를 바꾸기 전에

먼저 BAR 설정에서 지금 설정을 파일로 저장해 두고, 확장을 끄고 저장한 다음, 컴퓨터를 끄고
나서 GPU를 바꾸거나 슬롯을 옮기세요. 교체가 끝나면 파일을 불러와 설정을 되돌립니다.
드라이버는 부팅 때 펌웨어가 정해 주는 주소로 GPU를 찾는데, 하드웨어가 바뀌면 이 주소도
바뀝니다. Windows 없이도 쓸 수 있는 안전장치가 두 가지 있습니다. BIOS 설정이 바뀌면
드라이버가 그 부팅에서는 스스로 쉬고(기본으로 켜져 있는 보호 기능), 시계 배터리를 빼거나
점퍼로 지우는 CMOS 리셋을 하면 꺼진 상태로 저장됩니다.

## 개발

필요한 것: Node.js 24+, `rustfmt`·`clippy`가 있는 안정판 Rust, `x86_64-unknown-uefi` 타깃.
패키지로 만든 앱을 쓰기만 할 때는 아무것도 필요 없습니다.

```powershell
npm ci
npm run check        # TypeScript, 단위 테스트, 린트
npm run check:rust   # fmt, clippy, 호스트·UEFI 타깃 테스트
npm run tauri dev
```

릴리스 빌드와 나머지 검사:

```powershell
npm run tauri:ci     # NvStrapsReBar.exe + NvStrapsReBar.ffs (앱에 함께 들어감)
npm run test:e2e     # Playwright 여정 테스트
npm run check:firmware
npm run check:riir   # C/C++ 소스와 지워진 EDK2 빌드 트리가 들어오면 거부
npm run check:miri   # 먼저: rustup toolchain install nightly --component miri --profile minimal
```

`npm run check:miri`는 호스트에서 돌릴 수 있는 계약 코드와 BAR1 MMIO 읽기·쓰기 코드를
해석합니다. Windows FFI와 UEFI 프로토콜 경계는 컴파일, Clippy, 네이티브 테스트, 그리고 QEMU와
OVMF가 있는 Linux에서 도는 `npm run test:qemu`가 맡습니다. 이 테스트는 변수 저장소를 분리한
OVMF 사본으로 부팅해 드라이버를 설정하고, 가상 머신을 ACPI S3 절전과 복귀까지 통과시킵니다.

설치 파일은 같은 두 파일을 Inno Setup 7로 감쌉니다. `npm run tauri:ci` 다음에
`ISCC.exe installer\NvStrapsReBar.iss`를 실행하면 `target\installer\NvStrapsReBar-windows-x64-setup.exe`가
나옵니다. 설치할 때 MIT 라이선스를 보여 주고 시작 메뉴 바로가기를 만들며, 바탕화면 바로가기는
설치하는 사람이 고릅니다. CI는 이 파일을 포터블 ZIP과 함께 올립니다.

릴리스는 자동입니다. 검사(Linux와 Windows의 빌드와 테스트, Rust UEFI 검증, Miri)는 풀 리퀘스트에서
돌고, `master`에서 다시 돌지 않습니다. 배포물에 들어가는 것(앱, UEFI 드라이버와 그 크레이트, 함께
묶이는 자산, 의존성, 설치 파일)을 바꾼 병합은, 그 풀 리퀘스트가 병합된 것과 똑같은 트리에서 검사를
통과했으면 정식 릴리스가 됩니다. 문서, CI, 테스트, 테스트 도구만 바꾼 병합은 아무것도 올리지
않습니다. 수준은 변경 자체에서 정합니다. UEFI 드라이버나 그 공용 계약이 바뀌면 사용자가 다시
플래시해야 하므로 minor, 그 밖의 프로그램 변경은 patch입니다. 커밋 제목의 `feat:`나 `minor:`
접두어는 minor로, `major:`, `breaking:`, `feat!:`는 major로 올립니다. Windows 작업이 새 버전을 모든
매니페스트에 써서 빌드하고, 그 버전 올림을 `github-actions[bot]`으로 `master`에 커밋한 뒤, 빌드
결과를 붙여 태그를 **Latest** 릴리스로 올립니다. `docs/releases/v<버전>.md`가 있으면 그 글을
노트로 쓰고, 없으면 자동 생성 노트를 씁니다. Actions 아티팩트 저장소는 거치지 않습니다.

더 깊은 문서(영어):

- [Rust UEFI 구현 상태](docs/RUST_UEFI_PORT.md)
- [Tauri 백엔드 계약](docs/TAURI_BACKEND.md)
- [Linux 지원 (진행 중)](docs/LINUX.md)
- [시험된 하드웨어](docs/TESTED_HARDWARE.md)
- [DSDT 패치와 Above 4G Decoding이 없는 보드](docs/DSDT_PATCHING.md)
- [RIIR와 원클릭 배포의 경계](docs/RIIR_AND_ONE_CLICK.md)
- [도메인 용어](CONTEXT.md)
- [앱 화면 모음(영어·한국어)](docs/frontend-gallery/README.md)

## 만든 바탕

이 작업은 @terminatorul의 원본 C/C++
[NvStrapsReBar](https://github.com/terminatorul/NvStrapsReBar), 그 뿌리인
[ReBarUEFI](https://github.com/xCuri0/ReBarUEFI) 프로젝트, 그리고
[envytools](https://github.com/envytools/envytools)와 @mupuf, @Xelafic의 연구 위에 서
있습니다. 미리 준비해 둔 레거시 패치 목록은 출처와 해시를 그대로 지킵니다. 이 저장소의 Rust와
Tauri 재작성은 @115dkk가 만들고 유지보수합니다.

이 프로젝트의 이미지를 처음으로 실제 보드에 플래시하고 설정한 뒤 16 GiB 결과를 해시와
스크린샷까지 붙여 알려 주신 @lucianocerantonio2 님께 특별히 감사드립니다
([이슈 #39](https://github.com/115dkk/NvStrapsReBar-Tauri/issues/39)).

Linux 프리뷰를 실제 PC에서 처음부터 끝까지 돌리고 단계마다 겪은 일을 적어 주신 @FasteryXD 님께도
감사드립니다. 1.1.6과 1.1.7은 그 보고에서 짚어 주신 곳을 고친 판입니다
([이슈 #63](https://github.com/115dkk/NvStrapsReBar-Tauri/issues/63)).

Windows 앱의 안내 단계를 Colorful의 AMD 보드에서 돌려, MSI가 아닌 제조사의 보드로는 처음으로
Windows와 macOS 모두에서 BAR1 8 GiB를 확인하고 해시와 macOS에 필요한 OpenCore 설정까지 알려
주신 @wwwljxw 님께도 감사드립니다
([이슈 #80](https://github.com/115dkk/NvStrapsReBar-Tauri/issues/80)).

## 라이선스

저장소가 직접 가진 소스 코드는 [MIT 라이선스](LICENSE)로 배포합니다. 함께 들어 있는
Pretendard Variable·Jetendard 글꼴은 SIL Open Font License 1.1을 그대로 따르며 MIT로 바뀌지
않습니다. 출처와 해시는 [서드파티 고지](THIRD_PARTY_NOTICES.md)에 있고, 저작권 고지와 OFL
전문은 앱의 **Licenses** 버튼에서 오프라인으로 읽을 수 있습니다.
