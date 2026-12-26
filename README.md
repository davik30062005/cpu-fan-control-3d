[Tiếng Việt](README.vi.md) | English

# CPU Fan Control 3D

A Windows program that shows the temperatures of your computer and can change the speed of the CPU cooler fan and, from version 0.4.0, the fan of a graphics card. It has two parts:


- **fand.exe**: a background helper. It must run as administrator. It reads temperatures (CPU, graphics card, motherboard, memory) and sets the speed of the CPU fan on chips it knows. From version 0.4.0 it can also set the fan of a graphics card in a mode other than the default (see "Graphics card fan" below).
- **fanui.exe**: the window. It shows a 3D picture of the motherboard, the temperatures, the fan modes and a custom fan curve. It does not change any hardware itself. It starts and stops fand.exe.

The window is in Vietnamese for now. A translation of its buttons and modes is in the section "Words in the window" below.

![Main window of CPU Fan Control 3D, overview tab](docs/images/main-window.png)

*A real screenshot of the program, taken on the tested computer.*

## WARNING

This program changes the speed of a fan inside your computer. You use it at your own risk. A wrong fan setting can let the CPU or other parts get too hot, and the computer can slow down, shut down or be damaged. Watch the temperatures after you change a setting. The software comes with no warranty (see LICENSE).

## What it does

- Shows CPU, graphics card, motherboard and memory temperatures, and the fan speeds that the chips report.
- Sets the CPU fan speed by one of six modes: Automatic, Quiet, Standard, Cool, Maximum and Custom.
- From version 0.4.0: sets the graphics card fan by one of six modes: Driver (the default, the program does not touch the fan), Quiet, Standard, Cool, Maximum and Custom.
- Lets you draw your own fan curve (fan speed for each temperature) in the window. The graphics card has its own curve.
- When fan control is stopped, the CPU fan goes back to the BIOS (the control built into the motherboard). The graphics card fan goes back to its driver.

## The 3D picture adapts to your computer

The 3D picture in the window is drawn for your own computer:

- **The tested board** (MSI MPG B650I EDGE WIFI) has its own picture, as in the screenshot above.
- **Another desktop board with at most 2 RAM slots, 2 M.2 slots and 1 PCIe slot** shows the same picture, marked as an illustration. It is not a picture of your board.
- **A desktop board with more slots** shows a simple drawn board with the right number of slots.
- **RAM sticks and SSDs that are plugged in** are shown on the picture. Their temperatures are shown where the hardware reports them.
- **A laptop** shows a 3D laptop that you can turn, and whose lid opens and closes. Its screen shows the CPU temperature and CPU usage. The **MSI Cyborg 14** has its own drawing based on the real machine: keyboard, ports, logos and underside.

![Laptop view of CPU Fan Control 3D](docs/images/laptop-view.png)

*A preview made with sample data. It is not a photo of a tested laptop.*

## Requirements

- Windows 10 or Windows 11, 64-bit.
- The **PawnIO** driver. Install it first from https://pawnio.eu. The program reads sensors and sets fan speeds through this driver. Without it, the program says PawnIO is missing and does not start fan control. This is for the CPU fan. The graphics card fan uses the card's own driver instead (see "Graphics card fan").
- Administrator rights when you start fan control. Windows asks for permission (User Account Control). If you say no, the fan stays under BIOS control.

## How to start

1. Install PawnIO from https://pawnio.eu first.
2. Run `TemperatureTools-Setup-1.1.1.exe` from the Releases page (recommended since 0.7.0). For an older zip release: unzip `cpu-fan-control-3d-windows-x64.zip` into a **new, empty folder**, not directly into Downloads. `fand.exe` runs as administrator, so no other files should be beside it. Keep `fand.exe` and `fanui.exe` in the same folder.
3. Start `fanui.exe`. If the window says PawnIO is missing, install it and start again.
4. Press the button to turn fan control on ("Bật chỉnh quạt" in the window). Accept the Windows administrator question.
5. On every board except the tested one (MSI MPG B650I EDGE WIFI), the program asks you to choose the port of the CPU fan first. Press "Chọn quạt CPU" ("Pick CPU fan") and follow section "Pick the CPU fan port".

## Installed version and start with Windows

From version 0.7.0 the program can also be installed with the setup program (together with Temperature Widget). It installs into Program Files. The option to start with Windows (on by default) does two things:

- `fanui.exe --tray` starts as a tray icon when you sign in.
- A scheduled task "CpuFanControl3D" runs `fand.exe boot` with administrator rights. It starts fan control **only if you had turned it on** in the window and had not pressed "Dừng chỉnh quạt" afterwards. Otherwise it does nothing and the BIOS controls the fan.

If fand stopped by itself (an error, or an upgrade), the tray menu and the window's title bar menu offer "Không tự bật chỉnh quạt khi mở máy" to turn the automatic start off. If `fand.exe` is force-killed, the graphics card fan stays at the last percentage set until fan control is started again or the computer restarts.

`fand stop` turns fan control off and forgets that it was on. `fand quit` stops it (the fans go back to the BIOS and the driver) but keeps the setting; the setup program uses this when upgrading and uninstalling.

## Pick the CPU fan port

The button opens a list of the fan ports that the program can change, each with its speed. MSI boards show names such as CPU_FAN, PUMP_FAN and SYS_FAN. On most other boards the ports only have numbers ("Quạt 1" is "Fan 1", and so on). Then find the CPU fan by its speed, or with the manual of the motherboard. If you are not sure, choose "Không chỉnh, để BIOS lo" ("Do not change it, leave it to the BIOS").

- **Do not choose a pump port.** The pump of a water cooler is not a fan. Running it at a lower speed can stop the cooling. The program cannot know what is plugged in, so it does not protect you from a wrong choice.
- Before the program uses the port you chose, it runs a **trial of about 20 seconds**. The fan runs at full speed, then slows down. If the port reports a speed and the speed does not follow the command, the program gives the fan back to the BIOS and does not use that port.
- **A port that reports no speed cannot be checked.** The program accepts it and never goes below 60%. Choose it only if you are sure.
- **On the tested board only,** the program uses the CPU_FAN port at once, with no question and no trial. If you have this board and a pump is plugged into CPU_FAN, press "Chọn quạt CPU" and choose "Không chỉnh, để BIOS lo".
- The trial result is saved with the other files of the program (see "Where files are kept").

## Graphics card fan

**Status: tested on one card only, an AMD Radeon RX 580.** New in version 0.4.0.

The graphics card has its own fan mode. Choose it in the "Quạt VGA" (graphics card fan) tab of the window.

- **Driver (mode "card", the default).** The program writes nothing to the graphics card. The driver of the card controls the fan, as before. A new install, an empty or missing mode, and a mode name the program does not know all mean this mode.
- **Quiet, Standard, Cool.** The program sets the fan from a built-in curve (temperature to fan speed). The points are below.
- **Maximum.** The fan runs at 100%.
- **Custom.** The fan follows a curve that you draw in the window. You can place the points between 40 °C and 83 °C. The curve always ends at 85 °C with 100%.

Points of the built-in curves, as temperature (°C) : fan speed (%). The speed is never below the lowest speed given in the next paragraph.

| Mode | Points |
|---|---|
| Quiet | 60 : 40, 70 : 50, 78 : 65, 83 : 85, 85 : 100 |
| Standard | 50 : 45, 60 : 55, 70 : 68, 78 : 85, 85 : 100 |
| Cool | 45 : 55, 55 : 65, 65 : 80, 75 : 95, 80 : 100 |
| Maximum | 100 at every temperature |

**Safety rules for the graphics card.** These rules are built into the program. They are separate from the CPU rules below.

- **Lowest speed: 40%**, or the lowest speed that the card's driver allows if that is higher. The speed is never above 100%.
- **Graphics card at 85 °C or more for 3 seconds, or its temperature cannot be read for 3 seconds: the fan runs at 100%.**
- **Self-check.** After each change the program reads the speed back. If the speed differs from the request by more than 5 points for 8 seconds, the program sends the change again. If this fails three times in a row, or three changes in a row do not take effect, the program gives the fan back to the driver and shows the state "bad". It does not try again until you save a mode again.
- **Hand-back to the driver** happens when you choose Driver, when fan control stops, when Windows signs out or shuts down, and when the helper finds that its worker has crashed or stopped answering. A sign-out was tested only by simulating the Windows message.
- **Marker file.** Before the first change to the card, the program writes a file named `gpu.txt` in `C:\Program Files\CPU Fan Control 3D`, the same admin-only folder as the BIOS settings. It removes the file after a verified hand-back. If the file is still there when the helper starts (for example after both processes were killed), the helper gives the fan back to the driver first.
- **Driver reset or sleep and resume** can return the fan to automatic without any message. The self-check finds this and sends the change again.
- **The CPU fan comes first.** A problem with the graphics card must not delay or stop the CPU fan control.
- The graphics card is controlled through AMD's own driver interface (ADL Overdrive5), not through PawnIO.
- From version 0.7.0 the program loads `atiadlxx.dll` from the folder of the running driver (in the Windows DriverStore) and uses the copy in System32 only if that fails. A copy in System32 left over from another driver can be listed but answers every reading with an error, so the fan could not be set.

**Which cards.**

- Tested: AMD Radeon RX 580. It is the only card the author has.
- May work, not tested: other AMD cards of the same age (RX 400, RX 500, Vega), if their driver allows it.
- Reading only for now: AMD RX 5000 and newer, NVIDIA and Intel cards. The mode buttons are disabled for them.
- Laptops: the graphics card fan of a laptop is not set here. See "MSI laptop fan (experimental)".

Try the program in Driver mode first and watch the temperatures. Then choose one other mode for a short time, and watch the temperatures and the speed again. Choose Driver again when you are done.

## MSI laptop fan (experimental)

**Status: one Cyborg 14 owner reports that the fan follows the app. Details and a log are still missing.** All other tests used simulated hardware. New in version 0.5.0.

On a supported MSI laptop the first tab is "Quạt laptop" (laptop fan). It switches between modes that are already built into the laptop. You cannot set a percentage or draw a curve.

| Mode | What it does |
|---|---|
| Theo máy (the default) | The laptop controls its fan. The program writes nothing. |
| Êm (quiet) | The silent mode of MSI. The laptop can be warmer and slower. |
| Tối đa (maximum) | Cooler Boost: the fan runs as fast as it can. Very loud. |

- **Which laptops:** only MSI laptops whose firmware name starts with `14P1IMS1.1` (Cyborg 14) or `14P1IWS1.1` (Creator M14). On any other laptop the program does not change the laptop fan.
- **MSI Center must have been installed on the laptop.** The program uses an interface that MSI Center adds to Windows. Close MSI Center while you use this program, because both change the same setting. PawnIO is not needed for the laptop fan.
- **The program asks you once** before the first change.
- **Quiet and hot:** if the CPU stays at 90 °C or more for about 4 seconds, or its temperature cannot be read, the laptop goes back to automatic until it is cool again.
- **Hand-back:** the program saves the original mode in `laptop.txt` in `C:\Program Files\CPU Fan Control 3D` before the first change. It puts the mode back when you choose "Theo máy", when fan control stops, and after a crash or freeze of its worker.
- **If the laptop does not follow, or other software keeps changing the mode,** the program gives up after three tries and restores the original mode.
- **If something looks wrong:** press "Dừng chỉnh quạt" and restart the laptop.

Please report your result, good or bad, in an issue, with the last lines of `quat.log`.

## Lenovo IdeaPad Gaming 3 fan (experimental)

**Status: never run on a real Lenovo laptop. Tested only with simulated hardware.** New in version 0.6.0.

On an IdeaPad Gaming 3 the "Quạt laptop" tab switches between the same modes as the Fn+Q keys. You cannot set a percentage or draw a curve.

| Mode | What it does |
|---|---|
| Theo máy (the default) | The laptop controls its fan. The program writes nothing. |
| Êm (quiet) | The battery saving mode of Lenovo. Less noise, and a slower laptop. |
| Hiệu năng (performance) | The performance mode of Lenovo. The fan, and also the processor, work harder. This is not a "fan only" maximum. On battery the program keeps the balanced mode. |

- **Which laptops:** only laptops whose name contains "IdeaPad Gaming 3" and that report support for changing the mode. The mode numbers are documented for the 15ACH6. Other generations may differ.
- **Close Lenovo Vantage, and do not press Fn+Q, while a mode is chosen here.** They change the same setting. After three such changes the program gives up and restores the original mode.
- **Quiet and hot:** if the CPU stays at 90 °C or more for about 4 seconds, the laptop goes to balanced until it is cool again. If the laptop does not report its temperature, this check does not work.
- The first question, the hand-back and the file `laptop.txt` work as described for MSI laptops. PawnIO is not needed for the laptop fan.

Please report your result, good or bad, in an issue, with the last lines of `quat.log`.

## Lenovo ThinkPad P1 Gen 2 fan (experimental)

**Status: one owner reports that both fans follow the app. Hot, crash and sleep behaviour is not tested on a real laptop.** New in version 0.8.0.

On a ThinkPad P1 Gen 2 (and the X1 Extreme Gen 2, which has the same BIOS family) the "Quạt CPU" and "Quạt VGA" tabs each have six modes. The program sets a level from 1 to 7 for each fan. Both fans use the hotter of the CPU and the graphics card, because they cool both.

| Mode | What it does |
|---|---|
| Theo máy (CPU fan, the default) | The laptop controls this fan. With "Như CPU" for the other fan, the program writes nothing. |
| Như CPU (graphics card fan, the default) | Does the same as the CPU fan. |
| Êm, Chuẩn, Mát (quiet, standard, cool) | Built-in curves, from quiet to cool. |
| Tối đa (maximum) | Always level 7. Very loud. |
| Tùy chỉnh (custom) | A curve that you draw. 30% is level 1 and 100% is level 7. |

- **Which laptops:** only a ThinkPad whose BIOS version starts with `N2O`.
- **PawnIO is needed.** Close other fan programs such as TPFanControl first.
- **The fans are never turned off by the program.** Level 0 is not used. To let the fans stop when the laptop is cool, choose "Theo máy". The unlimited full-speed mode of the chip is not used either.
- **Hot:** at 88 °C or more for 3 seconds, or when the CPU temperature cannot be read, every fan that the program controls goes to level 7.
- **Hand-back:** the fans go back to the automatic control of the laptop when you choose "Theo máy", when fan control stops, and after a crash or freeze of the worker. If both processes are force-killed, the fans keep their last level: start fan control again or restart the laptop.
- **If the laptop does not follow,** the program gives up after three tries and gives the fans back.
- Windows talks to the same chip at the same time and cannot be made to wait. The program reads every setting back and repeats failed steps, but it cannot rule out a disturbed read or write.

Please report your result, good or bad, in an issue, with the last lines of `quat.log`.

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
| AMD Radeon RX 580 graphics card | Tested on real hardware, reading and fan control |
| Windows 11 | Tested |
| Other fan chips (ITE IT87xx, other Nuvoton NCT67xx and NCT668x chips) | Not tested |
| Intel processors | Not tested |
| Other AMD processors | Not tested |
| NVIDIA and other graphics cards | Not tested. Reading only, no fan control |
| Other motherboards | Not tested |
| DDR5 memory temperature | Tested (reading), on the same computer |
| DDR4 memory temperature | Not tested |
| MSI Cyborg 14 and Creator M14 laptop fan | Experimental. One Cyborg 14 owner reports that it works. Not checked by the author |
| Lenovo IdeaPad Gaming 3 laptop fan | Experimental. Not tested on a real laptop |
| Lenovo ThinkPad P1 Gen 2 laptop fans | Experimental. One owner reports that both fans work |
| Other laptops | Not tested. No fan control |
| Windows 10 | Not tested |

Crash, freeze and stop: each one was tested on the real computer. The CPU fan went back to the BIOS and the graphics card fan went back to its driver every time. Sleep and resume, and a real Windows sign-out, were **not** tested.

If your computer is in the "not tested" group, the program may show wrong numbers or may not find the fan. Check the numbers against another program before you trust them.

## What it cannot do

- The graphics card fan is changed only in a mode other than Driver, and only on cards that the program can set. See "Graphics card fan".
- Laptop fans cannot be set, except the experimental modes for two MSI laptops, the Lenovo IdeaPad Gaming 3 and the ThinkPad P1 Gen 2. See the laptop sections above.
- USB sockets are not reported, because Windows does not say which socket a USB device is in.
- It changes only one motherboard port: the one used as the CPU fan. For the other ports it only shows the speed, where the chip reports it.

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
| Theo card | Driver | Graphics card fan: the driver controls it; the program writes nothing (default) |
| Quạt laptop | Laptop fan | Fan modes of a supported laptop |
| Hiệu năng | Performance | Lenovo laptop: the performance mode of the laptop |
| Theo máy | Laptop default | The laptop controls its own fan; the program writes nothing (default) |
| Quạt VGA | Graphics card fan | Quiet, Standard, Cool, Maximum and Custom, as above, for the graphics card fan |
| Góc nhìn | View angle | Front, tilted, back and rear ports views of the 3D board |
| Theo dõi hệ thống | System monitor | Temperatures, clocks, usage, fans and voltages |

## Where files are kept

- `%LOCALAPPDATA%\CpuFanControl3D`: the log (`quat.log`), the chosen fan port (`quat.log.fan`), the chosen mode (`quat.log.mode`), the trial result (`quat.log.tested`), the custom curve (`quat.log.curve`), and the old log after it is renamed (`quat.log.old`). From version 0.4.0 the folder also holds the graphics card mode (`quat.log.gmode`) and its curve (`quat.log.gcurve`). The log has four extra columns for the graphics card: mode, percent asked for, lowest speed and state. From version 0.5.0, on a laptop, it also holds the laptop fan mode (`quat.log.lmode`) and your answer to the first question (`quat.log.lok`). You can delete these files. The program makes new ones when it needs them.
- `C:\Program Files\CPU Fan Control 3D`: the BIOS fan settings saved before the program first changes them. Only an administrator can write here. Do not delete it while fan control is in use. From version 0.4.0 it can also hold the marker file `gpu.txt`, which exists only while the graphics card fan is under program control. Do not delete it while fan control is in use.

## Build from source

You need the Rust toolchain for Windows (install it with rustup). The code was built and tested with the GNU toolchain (`x86_64-pc-windows-gnu`). From version 0.8.0 the release is built with the MSVC toolchain (`x86_64-pc-windows-msvc`, with `-Ctarget-feature=+crt-static`); that build passes the automatic tests but has not been run on real hardware yet.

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

For a graphics card problem, also write the card name and the driver version.

## Licence and notices

- The project is licensed under the Mozilla Public License 2.0 (MPL-2.0). The full text is in `LICENSE`.
- Other licences, and the sources of the parts that come from other projects, are in `THIRD-PARTY.md`.
- This project is not connected with MSI. The board pictures are made from photographs of an MSI product. MSI names, logos and product pictures belong to MSI. They are not covered by the MPL licence.

## Windows warning about the program

The exe files are not digitally signed. Windows SmartScreen can show a warning when you start them. Only run files that you built yourself or took from this project's own release page.
