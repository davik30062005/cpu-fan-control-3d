# Third-party notices

This file lists the code, binaries and data that come from other projects, with their licences and sources. The full texts of the licences are in the `licenses` folder, and they are appended to `THIRD-PARTY.md` in the zip file.

The project itself is licensed under the Mozilla Public License 2.0 (MPL-2.0). The full text is in `LICENSE`.

## 1. LibreHardwareMonitor 0.9.6 (MPL-2.0)

- Project: https://github.com/LibreHardwareMonitor/LibreHardwareMonitor
- Licence: Mozilla Public License 2.0. The `LICENSE` file of that project was checked against the official MPL-2.0 text (https://www.mozilla.org/MPL/2.0/). The only difference is the address in the notice at the end, which is the same licence.
- Use in this project: register addresses, chip detection steps and the GPU sensor layout are taken from LibreHardwareMonitor 0.9.6 and written again in Rust. No LibreHardwareMonitor source file is copied as a whole.

These source files say that they follow LibreHardwareMonitor 0.9.6 (MPL-2.0) in their first lines:

- `fancore/src/cpu.rs` (AMD and Intel CPU temperature registers)
- `fancore/src/gpu.rs` (graphics card sensors)
- `fancore/src/hw.rs` (loading the PawnIO modules and register access)
- `fancore/src/superio.rs` (Nuvoton and ITE fan chips)

The MPL-2.0 file-level terms apply to any part of these files that is a copy or change of LibreHardwareMonitor code. The project is licensed under MPL-2.0 as a whole.

## 2. PawnIO.Modules binaries (LGPL-2.1)

Six compiled modules are in `fancore/pawnio/`. The program loads them through the PawnIO driver:

| File | SHA-256 |
|---|---|
| `AMDFamily17.bin` | 099dc01d6db97ea997fec4a461e191cc64b9d7ce47c9d2153c451c56c2adcf50 |
| `IntelMSR.bin` | ed41a0d0de082f4668a9caccb9681ebbad97a8ed3452c41918dda1eb454b77a9 |
| `LpcACPIEC.bin` | c38fd116e7aff4d1fdb0a494e296be0a6708e5a22fc72f14587442fb7f8f7906 |
| `LpcIO.bin` | 3dcf8b2bc80ff642d97c4608511a818642b5bf315ff53df3df393d043e71d101 |
| `SmbusI801.bin` | 76b082a144027244fe7bbf3ca0e987e7dfa279aa87e0ccc2a6a918e10e2038e1 |
| `SmbusPIIX4.bin` | 3f8b44c93eb030d59fb68c6fdc6857c61313eab2b6aa0ed64595396d71bf3ea3 |

- Project and source: https://github.com/namazso/PawnIO.Modules (release 0.1.6: https://github.com/namazso/PawnIO.Modules/releases/tag/0.1.6). The source of each module is the `.p` file with the same name in that repository.
- Licence: GNU Lesser General Public License, version 2.1 (LGPL-2.1). The GitHub licence field of that repository says `LGPL-2.1`, and the repository has a `COPYING` file with the LGPL-2.1 text. The full text is in `licenses/LGPL-2.1.txt` (from https://www.gnu.org/licenses/old-licenses/lgpl-2.1.txt).
- `fancore/pawnio/README.txt` says the modules are unchanged from the LibreHardwareMonitorLib 0.9.6 package, which includes them. All six were checked and are byte-identical to the copies in that package. They have **not** been checked against the 0.1.6 release. See "Not verified" below.
- The LGPL-2.1 applies to these modules. They are not changed in this project. The source of the modules is the link above.

The PawnIO driver itself (`PawnIOLib.dll`, installed in `C:\Program Files\PawnIO`) is **not** in this project. Install it from https://pawnio.eu. Its licence is that of its own project.

## 3. Rust crates used by the program

Both `Cargo.lock` files list the same third-party crates. All of them are dual-licensed under MIT OR Apache-2.0, as shown in their own `Cargo.toml` files (`license = "MIT OR Apache-2.0"`), which were read from the crate packages on crates.io:

| Crate | Version | Licence | Source |
|---|---|---|---|
| windows-sys | 0.59.0 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows-targets | 0.52.6 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows_aarch64_gnullvm | 0.52.6 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows_aarch64_msvc | 0.52.6 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows_i686_gnu | 0.52.6 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows_i686_gnullvm | 0.52.6 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows_i686_msvc | 0.52.6 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows_x86_64_gnu | 0.52.6 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows_x86_64_gnullvm | 0.52.6 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |
| windows_x86_64_msvc | 0.52.6 | MIT OR Apache-2.0 | https://github.com/microsoft/windows-rs |

- MIT licence text (from the windows-sys crate, copyright Microsoft Corporation): `licenses/MIT-windows-rs.txt`.
- Apache License 2.0 text (from https://www.apache.org/licenses/LICENSE-2.0.txt): `licenses/Apache-2.0.txt`.

The `fancore` and `fanui` crates are this project. They have no other dependencies.

## 4. Vendor libraries loaded at run time (not included)

The program loads these files from the computer if they are present. They are not in this project:

- NVIDIA NVML (`nvml.dll`, comes with the NVIDIA driver).
- AMD ADL (`atiadlxx.dll` and related files, come with the AMD driver). The layouts of its structures follow the AMD ADL SDK. No SDK file is included here, so the terms of that SDK do not apply to this project's files.
- Windows D3DKMT (part of Windows).

## 5. Linux kernel driver references

- `fancore/src/smbus.rs` says its register layout and chip table follow the Linux kernel drivers `drivers/hwmon/spd5118.c` and `drivers/hwmon/jc42.c`. The Linux kernel source is under the GPL-2.0 licence. The program does not copy the source code; it uses register numbers and a table of chip IDs. This is stated here so that users know where the facts come from.
- `fancore/src/thinkpad.rs` uses the ThinkPad fan register numbers, their meaning and the write order documented in `drivers/platform/x86/lenovo/thinkpad_acpi.c` (GPL-2.0-or-later), and the BIOS family of the supported model. No source code is copied.

## 6. Board pictures and product names

- The files in `fanui/assets/` (`main.raw`, `back.raw`, `io.raw`, `plate.raw`, `fan.raw`, `ram.raw`) are made from photographs of an MSI product. MSI names, logos and product pictures belong to MSI. They are **not** covered by the MPL-2.0 licence of this project.
- This project is not connected with, endorsed by or sponsored by MSI.
- The application icon `fanui/assets/app.ico` is original work made for this project. It is not taken from MSI or any other project. The files `app.rc`, `app.o` and `app.res` in the same folder are made from it.
- Product names that appear in the window as text (for example MSI board names, Delta fan model names and PawnIO) are the names of their owners.

## Not verified

- Whether the six PawnIO `.bin` files are byte-identical to the files in the PawnIO.Modules 0.1.6 release.
- Whether the Linux-derived facts in section 5 need a licence statement beyond this notice. This is open for the project owner to decide.
- The licence of the PawnIO driver (`PawnIOLib.dll`), which is not included.
