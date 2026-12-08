; lumen installer (Inno Setup 6)
;
; Build: run build-installer.bat in the lumen folder (or: ISCC.exe installer\lumen.iss)
; Output: installer\Output\lumen-setup-<version>.exe
;
; Installs lumen for the current user (no admin needed) and can optionally
; install OpenRGB and PawnIO through winget.

#define AppName "lumen"
#define AppVersion "0.1.0"
#define AppPublisher "mikey.wav"
#define AppExe "lumen.exe"
#define Bin "..\target\release"

[Setup]
AppId={{6F1C2B7A-4E5D-4B8A-9C3F-1A2B3C4D5E6F}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher={#AppPublisher}
AppPublisherURL=https://github.com/mikeywav/lumen
AppSupportURL=https://github.com/mikeywav/lumen/issues
VersionInfoVersion={#AppVersion}
VersionInfoDescription=lumen RGB Setup
; per-user install, lumen writes its settings next to the exe
DefaultDirName={localappdata}\Programs\lumen
DisableDirPage=yes
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
OutputDir=Output
OutputBaseFilename=lumen-setup-{#AppVersion}
SetupIconFile=..\assets\lumen.ico
UninstallDisplayIcon={app}\{#AppExe}
UninstallDisplayName={#AppName}
WizardStyle=modern
WizardImageFile=wizard-large.bmp
WizardSmallImageFile=wizard-small.bmp
Compression=lzma2/ultra
SolidCompression=yes
CloseApplications=force
RestartApplications=no
ShowLanguageDialog=auto

[Languages]
Name: "de"; MessagesFile: "compiler:Languages\German.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "ja"; MessagesFile: "compiler:Languages\Japanese.isl"
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"
Name: "it"; MessagesFile: "compiler:Languages\Italian.isl"
Name: "pl"; MessagesFile: "compiler:Languages\Polish.isl"
Name: "ptbr"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"
Name: "ru"; MessagesFile: "compiler:Languages\Russian.isl"
Name: "uk"; MessagesFile: "compiler:Languages\Ukrainian.isl"
Name: "tr"; MessagesFile: "compiler:Languages\Turkish.isl"
Name: "nl"; MessagesFile: "compiler:Languages\Dutch.isl"

[CustomMessages]
; English is used for every language without its own translation
TaskGroupExtras=Additional components:
TaskOpenRGB=Install OpenRGB (support for ~1,000 more devices from ASUS, MSI, Corsair, Razer …)
TaskPawnIO=Install PawnIO (required for memory RGB, e.g. Corsair Vengeance)
TaskAutostart=Start lumen automatically when Windows starts
InstallingOpenRGB=Installing OpenRGB – this may take a moment …
InstallingPawnIO=Installing PawnIO …
NoWinget=Note: Windows Package Manager (winget) was not found. OpenRGB and PawnIO can be installed later from openrgb.org and pawnio.eu.
LaunchLumen=Launch lumen now

de.TaskGroupExtras=Zusätzliche Komponenten:
de.TaskOpenRGB=OpenRGB installieren (Unterstützung für rund 1.000 weitere Geräte von ASUS, MSI, Corsair, Razer …)
de.TaskPawnIO=PawnIO installieren (nötig für RGB-Arbeitsspeicher, z. B. Corsair Vengeance)
de.TaskAutostart=lumen beim Windows-Start automatisch starten
de.InstallingOpenRGB=OpenRGB wird installiert – das kann einen Moment dauern …
de.InstallingPawnIO=PawnIO wird installiert …
de.NoWinget=Hinweis: Die Windows-Paketverwaltung (winget) wurde nicht gefunden. OpenRGB und PawnIO lassen sich später über openrgb.org und pawnio.eu installieren.
de.LaunchLumen=lumen jetzt starten

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"
Name: "autostart"; Description: "{cm:TaskAutostart}"
Name: "openrgb"; Description: "{cm:TaskOpenRGB}"; GroupDescription: "{cm:TaskGroupExtras}"; Check: WingetAvailable
Name: "pawnio"; Description: "{cm:TaskPawnIO}"; GroupDescription: "{cm:TaskGroupExtras}"; Flags: unchecked; Check: WingetAvailable

[Files]
Source: "{#Bin}\{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion
#if FileExists(AddBackslash(SourcePath) + Bin + "\lumen-scan.exe")
Source: "{#Bin}\lumen-scan.exe"; DestDir: "{app}"; Flags: ignoreversion
#endif
#if FileExists(AddBackslash(SourcePath) + Bin + "\SmbusPIIX4.bin")
; SMBus module for RGB RAM on AMD boards (from PawnIO.Modules)
Source: "{#Bin}\SmbusPIIX4.bin"; DestDir: "{app}"; Flags: ignoreversion
#endif
#if FileExists(AddBackslash(SourcePath) + Bin + "\SmbusI801.bin")
; SMBus module for Intel boards (from PawnIO.Modules)
Source: "{#Bin}\SmbusI801.bin"; DestDir: "{app}"; Flags: ignoreversion
#endif

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon

[Registry]
; same autostart entry lumen creates itself
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; \
  ValueName: "lumen"; ValueData: """{app}\{#AppExe}"" --background"; \
  Flags: uninsdeletevalue; Tasks: autostart

[Run]
Filename: "{cmd}"; \
  Parameters: "/C winget install --id OpenRGB.OpenRGB -e --silent --accept-package-agreements --accept-source-agreements"; \
  StatusMsg: "{cm:InstallingOpenRGB}"; Tasks: openrgb; Flags: runhidden waituntilterminated
Filename: "{cmd}"; \
  Parameters: "/C winget install --id namazso.PawnIO -e --silent --accept-package-agreements --accept-source-agreements"; \
  StatusMsg: "{cm:InstallingPawnIO}"; Tasks: pawnio; Flags: runhidden waituntilterminated
Filename: "{app}\{#AppExe}"; Description: "{cm:LaunchLumen}"; Flags: nowait postinstall skipifsilent

[UninstallRun]
; stop lumen and the OpenRGB instance it started
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM lumen.exe"; Flags: runhidden; RunOnceId: "KillLumen"
; remove the scheduled task if lumen created one as admin
Filename: "{sys}\schtasks.exe"; Parameters: "/Delete /TN lumen /F"; Flags: runhidden; RunOnceId: "DelTask"

[UninstallDelete]
Type: files; Name: "{app}\lumen.toml"
Type: files; Name: "{app}\lumen-ui.toml"
Type: files; Name: "{app}\lumen-creations.toml"
Type: files; Name: "{app}\lumen.log"
Type: files; Name: "{app}\lumen-status.txt"
Type: files; Name: "{app}\scan-report.txt"
Type: dirifempty; Name: "{app}"

[Code]
var
  WingetChecked: Boolean;
  WingetFound: Boolean;

function WingetAvailable: Boolean;
var
  Code: Integer;
begin
  if not WingetChecked then
  begin
    WingetFound := Exec(ExpandConstant('{cmd}'), '/C winget --version', '', SW_HIDE,
      ewWaitUntilTerminated, Code) and (Code = 0);
    WingetChecked := True;
  end;
  Result := WingetFound;
end;

// if lumen is still running (e.g. during an update), stop it before copying
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Code: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM lumen.exe', '', SW_HIDE,
    ewWaitUntilTerminated, Code);
  Sleep(500);
  Result := '';
end;

procedure CurPageChanged(CurPageID: Integer);
begin
  if (CurPageID = wpSelectTasks) and not WingetAvailable then
    MsgBox(CustomMessage('NoWinget'), mbInformation, MB_OK);
end;
