; Installs Flick for the current user, without administrator rights.
; Built by .github/workflows/package.yml, which defines Version.

[Setup]
AppId={{6E0B7B0C-5D0B-4C0E-9B53-6C1C7C0F1C4E}
AppName=Flick
AppVersion={#Version}
AppPublisher=Flick contributors
AppPublisherURL=https://github.com/ademboukabes/flick
AppSupportURL=https://github.com/ademboukabes/flick/issues
VersionInfoVersion={#Version}
DefaultDirName={autopf}\Flick
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
MinVersion=10.0
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
SetupIconFile=..\assets\icon.ico
UninstallDisplayIcon={app}\flick.exe
OutputDir=..\target\package
OutputBaseFilename=Flick-Setup
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"

[CustomMessages]
en.FolderMenu=Add "Sort with Flick" to the menu of folders
fr.FolderMenu=Ajouter « Trier avec Flick » au menu des dossiers
en.SortWithFlick=Sort with Flick
fr.SortWithFlick=Trier avec Flick

[Tasks]
Name: "foldermenu"; Description: "{cm:FolderMenu}"
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "..\target\release\flick.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"
Source: "..\target\package\THIRD-PARTY-LICENSES.txt"; DestDir: "{app}"

[Icons]
Name: "{autoprograms}\Flick"; Filename: "{app}\flick.exe"
Name: "{autodesktop}\Flick"; Filename: "{app}\flick.exe"; Tasks: desktopicon

[Registry]
; On Windows 11, this entry is under "Show more options".
Root: HKA; Subkey: "Software\Classes\Directory\shell\Flick"; ValueType: string; ValueData: "{cm:SortWithFlick}"; Tasks: foldermenu; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Directory\shell\Flick"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\flick.exe"; Tasks: foldermenu
Root: HKA; Subkey: "Software\Classes\Directory\shell\Flick\command"; ValueType: string; ValueData: """{app}\flick.exe"" ""%1"""; Tasks: foldermenu
; Lists Flick in "Open with", without becoming the default app.
Root: HKA; Subkey: "Software\Classes\Applications\flick.exe"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Applications\flick.exe\shell\open\command"; ValueType: string; ValueData: """{app}\flick.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\Applications\flick.exe\SupportedTypes"; ValueType: string; ValueName: ".jpg"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\flick.exe\SupportedTypes"; ValueType: string; ValueName: ".jpeg"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\flick.exe\SupportedTypes"; ValueType: string; ValueName: ".png"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\flick.exe\SupportedTypes"; ValueType: string; ValueName: ".webp"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\flick.exe\SupportedTypes"; ValueType: string; ValueName: ".heic"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\flick.exe\SupportedTypes"; ValueType: string; ValueName: ".heif"; ValueData: ""

[Run]
Filename: "{app}\flick.exe"; Description: "{cm:LaunchProgram,Flick}"; Flags: nowait postinstall skipifsilent
