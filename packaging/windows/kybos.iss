; Inno Setup script of the Kybos installer for Windows.
;
; Compile it with ISCC from Inno Setup 6.2 or newer, passing these definitions:
;   /DAppVersion=0.1.0                 version of the program
;   /DArch=x64 or /DArch=arm64         architecture of the executable
;   /DSourceExe=<path>\kybos.exe       the executable to install
;   /DIconFile=<path>\kybos.ico        icon of the installer and the shortcuts, written by `cargo run -p kybos-pack -- icons <dir>`
;   /DNoticesFile=<path>\THIRD-PARTY-NOTICES.md   optional: notices installed next to the program
;   /DOutputDir=<path>                 optional: folder for the installer, Output next to this script by default
;
; Kybos keeps its settings and Blender builds in the user's own folders and registers autostart and the .blend association under HKCU by itself. The installer therefore only copies the program and creates shortcuts. The uninstaller stops Kybos if it runs from the installation folder, removes the autostart entry and the .blend association when they point to that copy, and leaves settings and Blender builds in place.

#ifndef AppVersion
  #error Define AppVersion, for example /DAppVersion=0.1.0
#endif
#ifndef SourceExe
  #error Define SourceExe, the path of kybos.exe
#endif
#ifndef IconFile
  #error Define IconFile, the path of kybos.ico
#endif
#ifndef OutputDir
  #define OutputDir "Output"
#endif

#ifndef Arch
  #error Define Arch as x64 or arm64
#elif Arch == "x64"
  ; Inno Setup 6.3 renamed the identifier of x64-compatible systems, which also covers ARM64 Windows running x64 code.
  #if Ver >= EncodeVer(6, 3, 0)
    #define ArchId "x64compatible"
  #else
    #define ArchId "x64"
  #endif
  #define ArchName "x86_64"
#elif Arch == "arm64"
  #define ArchId "arm64"
  #define ArchName "aarch64"
#else
  #error Arch must be x64 or arm64
#endif

[Setup]
; The identifier ties upgrades and the uninstaller to one product; it must never change.
AppId={{BADE8302-0B7D-4EF7-B884-FF7843F231D6}
AppName=Kybos
AppVersion={#AppVersion}
AppPublisher=Ars-Mond
AppPublisherURL=https://github.com/Ars-Mond/Kybos
AppSupportURL=https://github.com/Ars-Mond/Kybos/issues
AppUpdatesURL=https://github.com/Ars-Mond/Kybos/releases
VersionInfoVersion={#AppVersion}
; Kybos needs no administrator rights, so it installs for the current user unless the user chooses all users.
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
DefaultDirName={autopf}\Kybos
DisableProgramGroupPage=yes
ArchitecturesAllowed={#ArchId}
ArchitecturesInstallIn64BitMode={#ArchId}
MinVersion=10.0
SetupIconFile={#IconFile}
UninstallDisplayIcon={app}\kybos.ico
UninstallDisplayName=Kybos
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
; Kybos stays in the tray when its window closes, so an upgrade closes the running copy through the Restart Manager instead of waiting for the user.
CloseApplications=force
; The uninstaller may remove the .blend association, so Explorer reloads file associations afterwards.
ChangesAssociations=yes
OutputDir={#OutputDir}
OutputBaseFilename=kybos-{#AppVersion}-windows-{#ArchName}-setup

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "ru"; MessagesFile: "compiler:Languages\Russian.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#SourceExe}"; DestDir: "{app}"; DestName: "kybos.exe"; Flags: ignoreversion
Source: "{#IconFile}"; DestDir: "{app}"; DestName: "kybos.ico"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
#ifdef NoticesFile
Source: "{#NoticesFile}"; DestDir: "{app}"; DestName: "THIRD-PARTY-NOTICES.md"; Flags: ignoreversion
#endif

[Icons]
Name: "{autoprograms}\Kybos"; Filename: "{app}\kybos.exe"; IconFilename: "{app}\kybos.ico"
Name: "{autodesktop}\Kybos"; Filename: "{app}\kybos.exe"; IconFilename: "{app}\kybos.ico"; Tasks: desktopicon

[Run]
Filename: "{app}\kybos.exe"; Description: "{cm:LaunchProgram,Kybos}"; Flags: nowait postinstall skipifsilent runasoriginaluser

[Code]
const
  RunKey = 'Software\Microsoft\Windows\CurrentVersion\Run';
  RunValue = 'Kybos';
  ClassesKey = 'Software\Classes';
  BlendProgId = 'Kybos.BlendFile';

{ The installed executable. }
function InstalledExe: String;
begin
  Result := ExpandConstant('{app}\kybos.exe');
end;

{ True if Command starts the installed executable: Kybos writes its autostart and open commands with the executable in quotes first. }
function StartsInstalledExe(const Command: String): Boolean;
var
  Prefix: String;
begin
  Prefix := '"' + InstalledExe + '"';
  Result := CompareText(Copy(Command, 1, Length(Prefix)), Prefix) = 0;
end;

{ Stops every Kybos process started from the installation folder. Kybos stays in the tray when its window closes, and its files are written atomically, so stopping it loses nothing. Copies of Kybos started from other folders keep running. }
procedure StopInstalledKybos;
var
  Locator, Service, Processes, Process: Variant;
  I: Integer;
  Stopped: Boolean;
begin
  Stopped := False;
  try
    Locator := CreateOleObject('WbemScripting.SWbemLocator');
    Service := Locator.ConnectServer('.', 'root\CIMV2');
    Processes := Service.ExecQuery('SELECT ProcessId, ExecutablePath FROM Win32_Process WHERE Name = ''kybos.exe''');
    for I := 0 to Processes.Count - 1 do
    begin
      Process := Processes.ItemIndex(I);
      if not VarIsNull(Process.ExecutablePath) then
        if CompareText(Process.ExecutablePath, InstalledExe) = 0 then
        begin
          Process.Terminate(0);
          Stopped := True;
        end;
    end;
  except
    Log('Cannot stop Kybos: ' + GetExceptionMessage);
  end;
  { Termination is asynchronous; the executable stays locked until the process is gone. }
  if Stopped then
    Sleep(1000);
end;

{ Removes the autostart entry if it starts the installed executable. }
procedure RemoveAutostart;
var
  Command: String;
begin
  if RegQueryStringValue(HKCU, RunKey, RunValue, Command) and StartsInstalledExe(Command) then
    RegDeleteValue(HKCU, RunKey, RunValue);
end;

{ Removes the .blend association the way Kybos does when it is turned off, if the association opens files with the installed executable. }
procedure RemoveBlendAssociation;
var
  Command, Default: String;
begin
  if not RegQueryStringValue(HKCU, ClassesKey + '\' + BlendProgId + '\shell\open\command', '', Command) then
    Exit;
  if not StartsInstalledExe(Command) then
    Exit;
  RegDeleteKeyIncludingSubkeys(HKCU, ClassesKey + '\' + BlendProgId);
  if RegQueryStringValue(HKCU, ClassesKey + '\.blend', '', Default) and (Default = BlendProgId) then
    RegDeleteValue(HKCU, ClassesKey + '\.blend', '');
  RegDeleteValue(HKCU, ClassesKey + '\.blend\OpenWithProgids', BlendProgId);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  { usUninstall comes after the user confirmed the removal and before any file is deleted. }
  if CurUninstallStep = usUninstall then
  begin
    StopInstalledKybos;
    RemoveAutostart;
    RemoveBlendAssociation;
  end;
end;
