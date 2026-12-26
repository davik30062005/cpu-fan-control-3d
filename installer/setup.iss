; Bộ cài đặt chung cho Temperature Widget và CPU Fan Control 3D (chỉnh quạt).
; Để mã nguồn TemperatureWidget cạnh thư mục của repo này (hoặc dùng /DWidgetSrc=...).
; Cần Inno Setup 7 (bản 6 báo lỗi "Unknown type NativeUInt"). Build hai app trước, rồi:  ISCC.exe setup.iss
; File này phải giữ mã UTF-8 có BOM.

#define AppName "Temperature Widget + Chỉnh quạt"
#define AppVersion "1.1.1"
#define AppPublisher "davik30062005"
#define AppGuid "A6C97593-5CD5-418D-A439-7D1C844216AD"

; Thư mục mã nguồn và file đã build (đổi được bằng ISCC /DWidgetBin=...)
#ifndef WidgetSrc
  #define WidgetSrc "..\..\TemperatureWidget"
#endif
#ifndef FanSrc
  #define FanSrc ".."
#endif
#ifndef WidgetBin
  #define WidgetBin WidgetSrc + "\target\release"
#endif
#ifndef FandBin
  #define FandBin FanSrc + "\fancore\target\release"
#endif
#ifndef FanUiBin
  #define FanUiBin FanSrc + "\fanui\target\release"
#endif

[Setup]
AppId={{{#AppGuid}}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher={#AppPublisher}
VersionInfoVersion={#AppVersion}
DefaultDirName={autopf}\Temperature Tools
DefaultGroupName=Temperature Tools
; Không cho đổi thư mục: các task chạy quyền quản trị trỏ vào đây, nên chỉ admin được ghi (Program Files).
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableWelcomePage=no
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
OutputDir=out
; Build thử bằng exe cũ: ISCC /DTestBuild ... để tên file ghi rõ là bản thử.
#ifdef TestBuild
OutputBaseFilename=TemperatureTools-Setup-{#AppVersion}-TEST-khong-phat-hanh
#else
OutputBaseFilename=TemperatureTools-Setup-{#AppVersion}
#endif
SetupMutex=TemperatureToolsSetup
; Tự đóng app trong [Code]: Restart Manager có thể tắt ngang fand, khi đó không ai trả quạt.
CloseApplications=no
RestartApplications=no
UninstallDisplayName={#AppName}
UsedUserAreasWarning=no

[Messages]
SetupAppTitle=Cài đặt
SetupWindowTitle=Cài đặt %1
UninstallAppTitle=Gỡ cài đặt
ExitSetupTitle=Thoát cài đặt
ExitSetupMessage=Chưa cài đặt xong. Nếu thoát bây giờ, chương trình sẽ không được cài.%n%nBạn muốn thoát?
ButtonBack=< &Quay lại
ButtonNext=&Tiếp >
ButtonInstall=&Cài đặt
ButtonOK=Đồng ý
ButtonCancel=Hủy
ButtonYes=&Có
ButtonNo=&Không
ButtonFinish=&Hoàn tất
ClickNext=Bấm Tiếp để làm tiếp, hoặc Hủy để thoát.
WelcomeLabel1=Cài đặt [name]
WelcomeLabel2=Sẽ cài [name/ver] vào máy của bạn.%n%nApp đang chạy sẽ được đóng; quạt được trả về BIOS trong lúc cài.
WizardSelectComponents=Chọn thành phần
SelectComponentsDesc=Cài những app nào?
SelectComponentsLabel2=Đánh dấu app muốn cài, rồi bấm Tiếp.
WizardSelectTasks=Tùy chọn thêm
SelectTasksDesc=Bộ cài nên làm thêm việc gì?
SelectTasksLabel2=Đánh dấu các việc muốn làm, rồi bấm Tiếp.
WizardReady=Sẵn sàng cài đặt
ReadyLabel1=Đã sẵn sàng cài [name].
ReadyLabel2a=Bấm Cài đặt để bắt đầu, hoặc Quay lại để đổi lựa chọn.
ReadyLabel2b=Bấm Cài đặt để bắt đầu.
ReadyMemoDir=Thư mục cài:
ReadyMemoComponents=Thành phần:
ReadyMemoTasks=Tùy chọn thêm:
WizardPreparing=Đang chuẩn bị
PreparingDesc=Đang chuẩn bị cài [name].
WizardInstalling=Đang cài đặt
InstallingLabel=Vui lòng chờ trong khi cài [name].
StatusExtractFiles=Đang chép file...
StatusCreateIcons=Đang tạo lối tắt...
StatusRunProgram=Đang hoàn tất...
FinishedHeadingLabel=Đã cài xong [name]
FinishedLabel=[name] đã được cài vào máy. Có thể mở từ menu Start.
FinishedLabelNoIcons=[name] đã được cài vào máy.
ClickFinish=Bấm Hoàn tất để thoát.
ConfirmUninstall=Gỡ %1 và các thành phần của nó? Cài đặt của bạn được giữ lại.
StatusUninstalling=Đang gỡ %1...
UninstalledAll=Đã gỡ %1. Cài đặt của bạn vẫn được giữ lại.

[Types]
Name: "full"; Description: "Cả hai app"
Name: "custom"; Description: "Tự chọn"; Flags: iscustom

[Components]
Name: "widget"; Description: "Temperature Widget (nhiệt độ, công suất, tải)"; Types: full custom
Name: "fan"; Description: "Chỉnh quạt (CPU Fan Control 3D)"; Types: full custom

[Tasks]
Name: "widgetstartup"; Description: "Temperature Widget khởi động cùng Windows"; Components: widget
Name: "fanstartup"; Description: "Chỉnh quạt khởi động cùng Windows (chỉ chỉnh quạt nếu bạn đã bật trong app)"; Components: fan

[Files]
Source: "{#WidgetBin}\TemperatureWidget.exe"; DestDir: "{app}\Widget"; Components: widget; Flags: ignoreversion
Source: "{#WidgetSrc}\README.md"; DestDir: "{app}\Widget"; Components: widget; Flags: ignoreversion
Source: "{#WidgetSrc}\LICENSE"; DestDir: "{app}\Widget"; DestName: "LICENSE.txt"; Components: widget; Flags: ignoreversion
; Hai module PawnIO nhúng trong TemperatureWidget.exe dùng LGPL-2.1
Source: "{#FanSrc}\licenses\LGPL-2.1.txt"; DestDir: "{app}\Widget\licenses"; Components: widget; Flags: ignoreversion

Source: "{#FandBin}\fand.exe"; DestDir: "{app}\Fan"; Components: fan; Flags: ignoreversion
Source: "{#FanUiBin}\fanui.exe"; DestDir: "{app}\Fan"; Components: fan; Flags: ignoreversion
Source: "{#FanSrc}\README.md"; DestDir: "{app}\Fan"; Components: fan; Flags: ignoreversion
Source: "{#FanSrc}\README.vi.md"; DestDir: "{app}\Fan"; Components: fan; Flags: ignoreversion
Source: "{#FanSrc}\LICENSE"; DestDir: "{app}\Fan"; DestName: "LICENSE.txt"; Components: fan; Flags: ignoreversion
Source: "{#FanSrc}\THIRD-PARTY.md"; DestDir: "{app}\Fan"; Components: fan; Flags: ignoreversion
Source: "{#FanSrc}\licenses\*"; DestDir: "{app}\Fan\licenses"; Components: fan; Flags: ignoreversion

[Icons]
Name: "{group}\Temperature Widget"; Filename: "{app}\Widget\TemperatureWidget.exe"; Components: widget
Name: "{group}\Chỉnh quạt"; Filename: "{app}\Fan\fanui.exe"; Components: fan
Name: "{group}\Gỡ cài đặt"; Filename: "{uninstallexe}"

[Registry]
; Biểu tượng khay của app quạt (không cần quyền quản trị). Phần chỉnh quạt chạy bằng task, xem [Code].
Root: HKLM; Subkey: "SOFTWARE\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "CpuFanControl3D"; ValueData: """{app}\Fan\fanui.exe"" --tray"; Components: fan; Tasks: fanstartup; Flags: uninsdeletevalue

[Run]
; Cùng tài khoản: chạy luôn bằng quyền của bộ cài (không hỏi UAC lần nữa). Khác tài khoản: chạy bằng người đang đăng nhập.
Filename: "{app}\Widget\TemperatureWidget.exe"; Description: "Chạy Temperature Widget"; Components: widget; Flags: nowait postinstall skipifsilent runascurrentuser; Check: SameUser
Filename: "{app}\Widget\TemperatureWidget.exe"; Description: "Chạy Temperature Widget"; Components: widget; Flags: nowait postinstall skipifsilent shellexec; Check: not SameUser
Filename: "{app}\Fan\fanui.exe"; Description: "Mở Chỉnh quạt"; Components: fan; Flags: nowait postinstall skipifsilent

[Code]
const
  FanMutex = 'Global\FanCoreSingle';
  WidgetMutex = 'TemperatureWidget_SingleInstance';
  RunKey = 'SOFTWARE\Microsoft\Windows\CurrentVersion\Run';
  WM_DESTROY_MSG = 2;
  WM_COMMAND_MSG = $0111;
  // Lệnh "Đóng giao diện" trong menu khay của fanui (QUIT trong fanui/src/main.rs)
  FANUI_QUIT = 4;

var
  FanWasRunning: Boolean;
  WidgetWasRunning: Boolean;
  TasksAdjusted: Boolean;
  UninstallStarted: Boolean;
  StartupFailed: Boolean;

function WTSQuerySessionInformation(Server: NativeUInt; SessionId: DWORD; InfoClass: Integer; var Buffer: NativeUInt; var Bytes: DWORD): BOOL;
  external 'WTSQuerySessionInformationW@wtsapi32.dll stdcall';
procedure WTSFreeMemory(Buffer: NativeUInt);
  external 'WTSFreeMemory@wtsapi32.dll stdcall';
function CopyFromPointer(Dest: String; Source: NativeUInt; MaxLength: Integer): NativeUInt;
  external 'lstrcpynW@kernel32.dll stdcall';
function SetEnvironmentVariable(Name, Value: String): BOOL;
  external 'SetEnvironmentVariableW@kernel32.dll stdcall';

// Người đang đăng nhập ở phiên này (5 = tên, 7 = domain). Bộ cài chạy quyền quản trị có thể là tài khoản khác.
function SessionInfo(InfoClass: Integer): String;
var
  Buffer: NativeUInt;
  Bytes: DWORD;
begin
  Result := '';
  if not WTSQuerySessionInformation(0, $FFFFFFFF, InfoClass, Buffer, Bytes) then
    exit;
  SetLength(Result, 260);
  CopyFromPointer(Result, Buffer, 260);
  SetLength(Result, Pos(#0, Result) - 1);
  WTSFreeMemory(Buffer);
end;

function SameUser(): Boolean;
var
  Name: String;
begin
  Name := SessionInfo(5);
  Result := (Name = '') or (CompareText(Name, GetUserNameString) = 0);
end;

function WaitGone(const Mutex: String; Seconds: Integer): Boolean;
var
  I: Integer;
begin
  I := 0;
  while CheckForMutexes(Mutex) and (I < Seconds * 5) do
  begin
    Sleep(200);
    I := I + 1;
  end;
  Result := not CheckForMutexes(Mutex);
end;

// Widget không ghi gì xuống phần cứng và lưu cài đặt ngay khi đổi, nên tắt ngang được nếu cần.
procedure CloseWidget();
var
  Window: HWND;
  Code: Integer;
begin
  if not CheckForMutexes(WidgetMutex) then
    exit;
  Window := FindWindowByClassName('TemperatureWidgetWnd');
  if Window <> 0 then
    PostMessage(Window, WM_DESTROY_MSG, 0, 0);
  if not WaitGone(WidgetMutex, 5) then
  begin
    Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM TemperatureWidget.exe', '', SW_HIDE, ewWaitUntilTerminated, Code);
    WaitGone(WidgetMutex, 5);
  end;
end;

// Đóng cửa sổ, rồi bảo fand trả quạt và thoát. Không bao giờ tắt ngang fand.
function StopFan(const Fand: String): Boolean;
var
  Window: HWND;
  Code, I: Integer;
begin
  Window := FindWindowByClassName('FanUiWindow');
  if Window <> 0 then
  begin
    PostMessage(Window, WM_COMMAND_MSG, FANUI_QUIT, 0);
    I := 0;
    while (FindWindowByClassName('FanUiWindow') <> 0) and (I < 25) do
    begin
      Sleep(200);
      I := I + 1;
    end;
    Sleep(500);
  end;
  Result := True;
  if CheckForMutexes(FanMutex) then
  begin
    Exec(Fand, 'quit', '', SW_HIDE, ewWaitUntilTerminated, Code);
    Result := WaitGone(FanMutex, 45);
    Sleep(500);
  end;
end;

function TaskExists(const Name: String): Boolean;
var
  Code: Integer;
begin
  Result := Exec(ExpandConstant('{sys}\schtasks.exe'), '/Query /TN "' + Name + '"', '', SW_HIDE, ewWaitUntilTerminated, Code) and (Code = 0);
end;

procedure RunTask(const Name: String);
var
  Code: Integer;
begin
  Exec(ExpandConstant('{sys}\schtasks.exe'), '/Run /TN "' + Name + '"', '', SW_HIDE, ewWaitUntilTerminated, Code);
end;

// Tạo task khởi động cho người đang đăng nhập, bằng đúng lệnh của app.
// Hai app lấy tên người dùng từ USERDOMAIN và USERNAME, nên đặt hai biến này trước khi gọi.
procedure InstallStartup(const Exe, Args, AppLabel: String);
var
  Name: String;
  Code: Integer;
  Ok: Boolean;
begin
  Code := -1;
  Name := SessionInfo(5);
  Ok := Name <> '';
  if Ok then
  begin
    SetEnvironmentVariable('USERDOMAIN', SessionInfo(7));
    SetEnvironmentVariable('USERNAME', Name);
    Ok := Exec(Exe, Args, '', SW_HIDE, ewWaitUntilTerminated, Code) and (Code = 0);
  end;
  if Ok then
    Log('Da tao task khoi dong cho ' + Name + ': ' + Exe)
  else
  begin
    StartupFailed := True;
    Log('LOI: khong tao duoc task khoi dong (nguoi dung "' + Name + '", ma ' + IntToStr(Code) + '): ' + Exe);
    SuppressibleMsgBox('CHƯA đặt được ' + AppLabel + ' khởi động cùng Windows (mã lỗi ' + IntToStr(Code) + '). App vẫn được cài.', mbError, MB_OK, IDOK);
  end;
end;

// Cài im lặng không thấy hộp báo lỗi: trả mã thoát khác 0 khi không tạo được task.
function GetCustomSetupExitCode(): Integer;
begin
  Result := 0;
  if StartupFailed then
    Result := 20;
end;

// Lúc bắt đầu, người dùng đang bật chỉnh quạt: bật lại.
procedure RestartFan(const Fand: String);
var
  Code: Integer;
begin
  // "fand boot" chạy dưới đúng người đăng nhập, chỉ khi đã có file nhớ trạng thái bật (bản 0.7.0 trở lên).
  if TaskExists('CpuFanControl3D') and FileExists(ExpandConstant('{commonpf}\CPU Fan Control 3D\autostart.txt')) then
    RunTask('CpuFanControl3D')
  else if SameUser then
    Exec(Fand, 'run "' + ExpandConstant('{localappdata}\CpuFanControl3D\quat.log') + '"', '', SW_HIDE, ewNoWait, Code)
  else
    SuppressibleMsgBox('Chỉnh quạt đã được dừng để cài đặt. Hãy mở app và bấm "Bật chỉnh quạt".', mbInformation, MB_OK, IDOK);
end;

// Nâng cấp: giữ đúng lựa chọn khởi động cùng Windows người dùng đang có (task còn hay đã tắt).
procedure KeepStartupChoice(const Exe, TaskName, WizardTask: String);
begin
  if not FileExists(WizardDirValue + Exe) then
    exit;
  if TaskExists(TaskName) then
    WizardSelectTasks(WizardTask)
  else
    WizardSelectTasks('!' + WizardTask);
end;

procedure CurPageChanged(CurPageID: Integer);
begin
  if (CurPageID <> wpSelectTasks) or TasksAdjusted then
    exit;
  TasksAdjusted := True;
  // Ai đã ghi rõ /TASKS hoặc /MERGETASKS thì theo lệnh đó.
  if ExpandConstant('{param:TASKS|}') + ExpandConstant('{param:MERGETASKS|}') <> '' then
    exit;
  KeepStartupChoice('\Widget\TemperatureWidget.exe', 'TemperatureWidget', 'widgetstartup');
  KeepStartupChoice('\Fan\fand.exe', 'CpuFanControl3D', 'fanstartup');
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  // /DIR= có thể trỏ ra thư mục người thường ghi được, mà task quyền cao lại chạy file ở đó.
  if (Pos(Lowercase(AddBackslash(ExpandConstant('{commonpf}'))), Lowercase(AddBackslash(WizardDirValue))) <> 1) or (Pos('..', WizardDirValue) > 0) then
  begin
    Result := 'Chỉ cài được vào trong ' + ExpandConstant('{commonpf}') + '.';
    exit;
  end;
  if WizardIsComponentSelected('widget') then
  begin
    WidgetWasRunning := CheckForMutexes(WidgetMutex);
    CloseWidget();
  end;
  if WizardIsComponentSelected('fan') then
  begin
    FanWasRunning := CheckForMutexes(FanMutex);
    // Dùng fand mới: lệnh "quit" dừng được cả bản cũ đang chạy.
    ExtractTemporaryFile('fand.exe');
    if not StopFan(ExpandConstant('{tmp}\fand.exe')) then
      Result := 'Chưa dừng được app chỉnh quạt. Hãy mở app, bấm "Dừng chỉnh quạt" (hoặc khởi động lại máy) rồi chạy lại bộ cài.';
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  Code: Integer;
  Exe: String;
begin
  if CurStep <> ssPostInstall then
    exit;

  if WizardIsComponentSelected('widget') then
  begin
    Exe := ExpandConstant('{app}\Widget\TemperatureWidget.exe');
    // Cùng task với mục "Khởi động cùng Windows" trong app; thay luôn đường dẫn cũ.
    if WizardIsTaskSelected('widgetstartup') then
      InstallStartup(Exe, '--install-startup', 'Temperature Widget')
    else if TaskExists('TemperatureWidget') then
      Exec(Exe, '--remove-startup', '', SW_HIDE, ewWaitUntilTerminated, Code);
    // Cài im lặng không có ô "Chạy app": mở lại widget nếu lúc đầu nó đang chạy.
    if WidgetWasRunning and WizardSilent and TaskExists('TemperatureWidget') then
      RunTask('TemperatureWidget');
  end;

  if WizardIsComponentSelected('fan') then
  begin
    Exe := ExpandConstant('{app}\Fan\fand.exe');
    if WizardIsTaskSelected('fanstartup') then
      InstallStartup(Exe, 'install-startup', 'Chỉnh quạt')
    else
    begin
      if TaskExists('CpuFanControl3D') then
        Exec(Exe, 'remove-startup', '', SW_HIDE, ewWaitUntilTerminated, Code);
      RegDeleteValue(HKLM, RunKey, 'CpuFanControl3D');
    end;
    if FanWasRunning then
      RestartFan(Exe);
  end;

  if not FileExists(ExpandConstant('{commonpf64}\PawnIO\PawnIOLib.dll')) then
    SuppressibleMsgBox('Máy này chưa cài PawnIO, driver cần để đọc cảm biến CPU và chỉnh quạt.' + #13#10#13#10 +
      'Hãy tải và cài từ https://pawnio.eu rồi mở lại app.', mbInformation, MB_OK, IDOK);
end;

// Dừng quạt trước khi gỡ: ở đây còn hủy được việc gỡ nếu không dừng nổi.
function InitializeUninstall(): Boolean;
var
  Fand: String;
begin
  Result := True;
  Fand := ExpandConstant('{app}\Fan\fand.exe');
  if not FileExists(Fand) then
    exit;
  FanWasRunning := CheckForMutexes(FanMutex);
  Result := StopFan(Fand);
  if not Result then
    SuppressibleMsgBox('Chưa dừng được app chỉnh quạt nên chưa gỡ. Hãy dừng chỉnh quạt (hoặc khởi động lại máy) rồi gỡ lại.', mbError, MB_OK, IDOK);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Code: Integer;
  Widget, Fand: String;
begin
  if CurUninstallStep <> usUninstall then
    exit;
  UninstallStarted := True;
  Widget := ExpandConstant('{app}\Widget\TemperatureWidget.exe');
  Fand := ExpandConstant('{app}\Fan\fand.exe');
  if FileExists(Fand) then
  begin
    // Người dùng có thể đã bật lại trong lúc hộp xác nhận còn mở.
    StopFan(Fand);
    Exec(Fand, 'remove-startup', '', SW_HIDE, ewWaitUntilTerminated, Code);
    RegDeleteValue(HKLM, RunKey, 'CpuFanControl3D');
  end;
  if FileExists(Widget) then
  begin
    CloseWidget();
    Exec(Widget, '--remove-startup', '', SW_HIDE, ewWaitUntilTerminated, Code);
  end;
end;

// Bấm "Không" ở hộp xác nhận gỡ: bật lại chỉnh quạt đã dừng ở trên.
procedure DeinitializeUninstall();
begin
  if FanWasRunning and not UninstallStarted then
    RestartFan(ExpandConstant('{app}\Fan\fand.exe'));
end;
