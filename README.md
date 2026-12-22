[Tiếng Việt](README.vi.md) | English

# CPU Fan Control 3D

A Windows program that shows the temperatures of your computer and can change the speed of the CPU cooler fan. It has two parts:

- **fand.exe**: a background helper. It must run as administrator. It reads temperatures (CPU, graphics card, motherboard, memory) and sets the speed of the CPU fan on chips it knows.
- **fanui.exe**: the window. It shows a 3D picture of the motherboard, the temperatures, the fan modes and a custom fan curve. It does not change any hardware itself. It starts and stops fand.exe.

The window is in Vietnamese for now. A translation of its buttons and modes is in the section "Words in the window" below.

![Main window of CPU Fan Control 3D, overview tab](docs/images/main-window.png)

*A real screenshot of the program, taken on the tested computer.*

## WARNING

This program changes the speed of a fan inside your computer. You use it at your own risk. A wrong fan setting can let the CPU or other parts get too hot, and the computer can slow down, shut down or be damaged. Watch the temperatures after you change a setting. The software comes with no warranty (see LICENSE).

## What it does

- Shows CPU, graphics card, motherboard and memory temperatures, and the fan speeds that the chips report.
- Sets the CPU fan speed by one of six modes: Automatic, Quiet, Standard, Cool, Maximum and Custom.
- Lets you draw your own fan curve (fan speed for each temperature) in the window.
- When fan control is stopped, the fan goes back to the BIOS (the control built into the motherboard).

## The 3D picture adapts to your computer

The 3D picture in the window is drawn for your own computer:

- **The tested board** (MSI MPG B650I EDGE WIFI) has its own picture, as in the screenshot above.
- **Another desktop board with at most 2 RAM slots, 2 M.2 slots and 1 PCIe slot** shows the same picture, marked as an illustration. It is not a picture of your board.
- **A desktop board with more slots** shows a simple drawn board with the right number of slots.
- **RAM sticks and SSDs that are plugged in** are shown on the picture. Their temperatures are shown where the hardware reports them.
- **A laptop** shows a 3D laptop that you can turn, and whose lid opens and closes. Its screen shows the CPU temperature and CPU usage.

![Laptop view of CPU Fan Control 3D](docs/images/laptop-view.png)

*A preview made with sample data. It is not a photo of a tested laptop.*

## Requirements

- Windows 10 or Windows 11, 64-bit.
- The **PawnIO** driver. Install it first from https://pawnio.eu. The program reads sensors and sets fan speeds through this driver. Without it, the program says PawnIO is missing and does not start fan control.
- Administrator rights when you start fan control. Windows asks for permission (User Account Control). If you say no, the fan stays under BIOS control.

## How to start

1. Install PawnIO from https://pawnio.eu first.
2. Unzip `cpu-fan-control-3d-windows-x64.zip` into a **new, empty folder**, not directly into Downloads. `fand.exe` runs as administrator, so no other files should be beside it. Keep `fand.exe` and `fanui.exe` in the same folder.
3. Start `fanui.exe`. If the window says PawnIO is missing, install it and start again.
4. Press the button to turn fan control on ("Bật chỉnh quạt" in the window). Accept the Windows administrator question.
5. On every board except the tested one (MSI MPG B650I EDGE WIFI), the program asks you to choose the port of the CPU fan first. Press "Chọn quạt CPU" ("Pick CPU fan") and follow section "Pick the CPU fan port".

## Pick the CPU fan port

The button opens a list of the fan ports that the program can change, each with its speed. MSI boards show names such as CPU_FAN, PUMP_FAN and SYS_FAN. On most other boards the ports only have numbers ("Quạt 1" is "Fan 1", and so on). Then find the CPU fan by its speed, or with the manual of the motherboard. If you are not sure, choose "Không chỉnh, để BIOS lo" ("Do not change it, leave it to the BIOS").

- **Do not choose a pump port.** The pump of a water cooler is not a fan. Running it at a lower speed can stop the cooling. The program cannot know what is plugged in, so it does not protect you from a wrong choice.
- Before the program uses the port you chose, it runs a **trial of about 20 seconds**. The fan runs at full speed, then slows down. If the port reports a speed and the speed does not follow the command, the program gives the fan back to the BIOS and does not use that port.
- **A port that reports no speed cannot be checked.** The program accepts it and never goes below 60%. Choose it only if you are sure.
- **On the tested board only,** the program uses the CPU_FAN port at once, with no question and no trial. If you have this board and a pump is plugged into CPU_FAN, press "Chọn quạt CPU" and choose "Không chỉnh, để BIOS lo".
- The trial result is saved with the other files of the program (see "Where files are kept").

## Safety rules

These rules are built into the program. They do not replace your own checks.

- **CPU at 88 °C or more for 3 seconds: the fan runs at 100%.** Every fan curve also reaches 100% by 88 °C.
- **The app stops, crashes or freezes: the fan goes back to the BIOS.** The helper watches its worker process. If the worker dies or stops responding, the helper gives the fan back to the BIOS. If the helper cannot give it back, the fan is kept at 100%.
- **Both processes are killed at the same moment** (for example in Task Manager): nobody is left to give the fan back, and it keeps its last speed. Restart the computer, or turn fan control on and then off again.
- **Fan with no speed signal (no RPM reading): the lowest speed is 60%.**
- **Fan with a speed signal: the lowest speed can be 30%.** The program uses this only after the speed readings are steady for 10 seconds.
- **Fan with a speed signal that stops turning for 3 seconds:** it runs at 100% until it turns again, and it does not go below 60% after that.
- **CPU temperature sensor lost:** the fan runs at 100% for safety.

## Tested on real hardware

The rows marked as tested were checked on a real computer. Everything else is written from public documentation and has **not** been tested.

| Item | Status |
|---|---|
| MSI MPG B650I EDGE WIFI motherboard with the Nuvoton NCT6687D fan chip | Tested on real hardware (reading and setting the CPU fan) |
| AMD Ryzen 7 7800X3D processor | Tested on real hardware |
| AMD Radeon RX 580 graphics card | Tested on real hardware, reading only (no fan control) |
| Windows 11 | Tested |
| Other fan chips (ITE IT87xx, other Nuvoton NCT67xx and NCT668x chips) | Not tested |
| Intel processors | Not tested |
| Other AMD processors | Not tested |
| NVIDIA and other graphics cards | Not tested |
| Other motherboards | Not tested |
| DDR5 memory temperature | Tested (reading), on the same computer |
| DDR4 memory temperature | Not tested |
| Laptops | Not tested. Most laptops do not let programs read or change their fans. |
| Windows 10 | Not tested |

Crash, freeze and stop: each one was tested on the real computer, and the fan went back to the BIOS every time. Sleep and resume, and a real Windows sign-out, were **not** tested.

If your computer is in the "not tested" group, the program may show wrong numbers or may not find the fan. Check the numbers against another program before you trust them.

## What it cannot do

- The graphics card fan is **only shown**. The program does not change it.
- Most laptops do not let programs read or change their fans. Laptops are not tested.
- USB sockets are not reported, because Windows does not say which socket a USB device is in.
- It changes only one port: the one used as the CPU fan. For the other ports it only shows the speed, where the chip reports it.

## Words in the window

The window is in Vietnamese for now. The main words are:

| In the window | English | Meaning |
|---|---|---|
| Bật chỉnh quạt | Turn on fan control | Starts fand.exe and fan control (asks for administrator rights) |
| Dừng chỉnh quạt | Stop fan control | Stops fan control; the fan goes back to the BIOS |
| Chọn quạt CPU | Pick CPU fan | Chooses the port of the CPU fan and runs the trial |
| Sửa đường quạt | Edit fan curve | Opens the custom curve editor |
| Xong | Done | Closes the curve editor and keeps the curve |
| Về mặc định | Reset to default | Puts the custom curve back to the default |
| Tự động | Automatic | Quiet when cool; speeds up slowly when the CPU or graphics card is hot |
| Êm | Quiet | Lower fan speed, less noise |
| Chuẩn | Standard | Balanced fan speed |
| Mát | Cool | Higher fan speed for lower temperatures |
| Tối đa | Maximum | Fan always at 100% (can be loud) |
| Tùy chỉnh | Custom | Uses your own fan curve |
| Góc nhìn | View angle | Front, tilted, back and rear ports views of the 3D board |
| Theo dõi hệ thống | System monitor | Temperatures, clocks, usage, fans and voltages |

## Where files are kept

- `%LOCALAPPDATA%\CpuFanControl3D`: the log (`quat.log`), the chosen fan port (`quat.log.fan`), the chosen mode (`quat.log.mode`), the trial result (`quat.log.tested`), the custom curve (`quat.log.curve`), and the old log after it is renamed (`quat.log.old`). You can delete these files. The program makes new ones when it needs them.
- `C:\Program Files\CPU Fan Control 3D`: the BIOS fan settings saved before the program first changes them. Only an administrator can write here. Do not delete it while fan control is in use.

## Build from source

You need the Rust toolchain for Windows (install it with rustup). The code was built and tested with the GNU toolchain (`x86_64-pc-windows-gnu`). The MSVC toolchain was not tested.

```bat
cd fancore
cargo build --release --bin fand
cd ..\fanui
cargo build --release --bin fanui
```

Copy `fancore\target\release\fand.exe` next to `fanui\target\release\fanui.exe`. Run the unit tests with `cargo test --release --lib` in each folder. The PawnIO files that the program needs are in `fancore\pawnio`.

The other small tools in `fancore\src\bin` (boardinfo, sensors, ramtemp, gpuinfo and replay) are not in the zip. They are for checking the hardware. `boardinfo` is used when you report a problem (see below).

## How to report a problem

Please include the output of `boardinfo`. Build it from source as described above, then open a PowerShell window as administrator in the `fancore` folder and run:

```bat
cargo run --release --bin boardinfo -- boardinfo.txt
```

The output is printed on screen and saved in `boardinfo.txt`. Before you post it, check the file. Remove any serial numbers, MAC or IP addresses, or user names. Then open an issue in this project and add:

- the Windows version;
- the motherboard and the processor;
- what you did, and what you expected to happen;
- the text of the last lines of `quat.log` (also checked for personal data).

## Licence and notices

- The project is licensed under the Mozilla Public License 2.0 (MPL-2.0). The full text is in `LICENSE`.
- Other licences, and the sources of the parts that come from other projects, are in `THIRD-PARTY.md`.
- This project is not connected with MSI. The board pictures are made from photographs of an MSI product. MSI names, logos and product pictures belong to MSI. They are not covered by the MPL licence.

## Windows warning about the program

The exe files are not digitally signed. Windows SmartScreen can show a warning when you start them. Only run files that you built yourself or took from this project's own release page.
