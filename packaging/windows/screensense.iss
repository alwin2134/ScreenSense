#ifndef MyAppVersion
  #define MyAppVersion "0.2.0"
#endif

[Setup]
AppId={{8F64D438-B62F-4E91-9A2E-9F6795C5C1D2}
AppName=ScreenSense
AppVersion={#MyAppVersion}
AppPublisher=Alwin Mathew
AppPublisherURL=https://github.com/alwin2134/ScreenSense
AppSupportURL=https://github.com/alwin2134/ScreenSense/issues
DefaultDirName={localappdata}\Programs\ScreenSense
DefaultGroupName=ScreenSense
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir=..\..\dist
OutputBaseFilename=ScreenSense-v{#MyAppVersion}-windows-x64-setup
SetupIconFile=..\..\assets\brand\screensense.ico
UninstallDisplayIcon={app}\screensense.exe
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "autostart"; Description: "Start ScreenSense automatically when Windows starts"; Flags: unchecked

[Files]
Source: "..\..\target\release\screensense.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\PRIVACY.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\ScreenSense"; Filename: "{app}\screensense.exe"

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "ScreenSense"; ValueData: """{app}\screensense.exe"""; Flags: uninsdeletevalue; Tasks: autostart

[Run]
Filename: "{app}\screensense.exe"; Description: "Launch ScreenSense"; Flags: nowait postinstall skipifsilent
