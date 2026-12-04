; Inno Setup script for the Graphit installer.
; Built by packaging/windows/bundle.sh after dist/Graphit exists:
;   ISCC /DAppVersion=0.2.0 packaging/windows/graphit.iss
; Installs per user without admin rights, like install.sh on Linux.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif

[Setup]
AppId={{BDB1A515-CC22-440A-BB2E-441AB115EDDF}
AppName=Graphit
AppVersion={#AppVersion}
AppVerName=Graphit {#AppVersion}
AppPublisher=Graphit
AppPublisherURL=https://github.com/LaserFocus007/graphit
AppSupportURL=https://github.com/LaserFocus007/graphit/issues
AppUpdatesURL=https://github.com/LaserFocus007/graphit/releases
DefaultDirName={autopf}\Graphit
DisableProgramGroupPage=yes
DisableDirPage=auto
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputDir=..\..\dist
OutputBaseFilename=Graphit-Setup-{#AppVersion}
SetupIconFile=graphit.ico
UninstallDisplayIcon={app}\bin\graphit.exe
UninstallDisplayName=Graphit
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ChangesAssociations=yes
CloseApplications=yes
ShowLanguageDialog=auto

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "de"; MessagesFile: "compiler:Languages\German.isl"

[CustomMessages]
en.AssocXopp=Open Xournal++ notebooks (.xopp) with Graphit
de.AssocXopp=Xournal++-Notizbücher (.xopp) mit Graphit öffnen
en.XoppName=Xournal++ notebook
de.XoppName=Xournal++-Notizbuch
en.Companion=Study companion (optional, you can add it later in Graphit):
de.Companion=Lernbegleiter (optional, lässt sich auch später in Graphit einrichten):
en.TaskClaude=Install Claude Code (sign in with your Claude account afterwards in Graphit)
de.TaskClaude=Claude Code installieren (Anmeldung mit deinem Claude-Konto danach in Graphit)
en.TaskFormulas=Typeset formulas: install MiKTeX and pandoc (about 250 MB download)
de.TaskFormulas=Formeln setzen: MiKTeX und pandoc installieren (etwa 250 MB Download)
en.InstallingClaude=Installing Claude Code ...
de.InstallingClaude=Claude Code wird installiert ...
en.InstallingFormulas=Installing MiKTeX and pandoc, this takes a few minutes ...
de.InstallingFormulas=MiKTeX und pandoc werden installiert, das dauert einige Minuten ...

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "assocxopp"; Description: "{cm:AssocXopp}"
Name: "claudecode"; Description: "{cm:TaskClaude}"; GroupDescription: "{cm:Companion}"
Name: "formulas"; Description: "{cm:TaskFormulas}"; GroupDescription: "{cm:Companion}"

[InstallDelete]
; Leftovers of an older version (DLLs, loaders) must not mix with the new runtime
Type: filesandordirs; Name: "{app}\bin"
Type: filesandordirs; Name: "{app}\lib"
Type: filesandordirs; Name: "{app}\share"
Type: filesandordirs; Name: "{app}\etc"

[Files]
Source: "..\..\dist\Graphit\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\Graphit"; Filename: "{app}\bin\graphit.exe"; WorkingDir: "{userdocs}"
Name: "{autodesktop}\Graphit"; Filename: "{app}\bin\graphit.exe"; WorkingDir: "{userdocs}"; Tasks: desktopicon

[Registry]
; .xopp belongs to Graphit (if chosen); for PDFs Graphit only appears under "Open with"
Root: HKA; Subkey: "Software\Classes\.xopp"; ValueType: string; ValueName: ""; ValueData: "Graphit.xopp"; Flags: uninsdeletevalue; Tasks: assocxopp
Root: HKA; Subkey: "Software\Classes\.xopp\OpenWithProgids"; ValueType: string; ValueName: "Graphit.xopp"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\.pdf\OpenWithProgids"; ValueType: string; ValueName: "Graphit.pdf"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\Graphit.xopp"; ValueType: string; ValueName: ""; ValueData: "{cm:XoppName}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Graphit.xopp\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\bin\graphit.exe,0"
Root: HKA; Subkey: "Software\Classes\Graphit.xopp\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\bin\graphit.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\Graphit.pdf"; ValueType: string; ValueName: ""; ValueData: "PDF"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Graphit.pdf\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\bin\graphit.exe,0"
Root: HKA; Subkey: "Software\Classes\Graphit.pdf\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\bin\graphit.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\Applications\graphit.exe"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "Graphit"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Applications\graphit.exe\SupportedTypes"; ValueType: string; ValueName: ".xopp"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\graphit.exe\SupportedTypes"; ValueType: string; ValueName: ".pdf"; ValueData: ""

[Run]
; Optional helpers through Graphit itself (same code as its install buttons), as the user
; who started the setup, so they land in that user's profile. Failures are not fatal:
; Graphit offers the install again on its welcome page.
Filename: "{app}\bin\graphit.exe"; Parameters: "--install-helper claude"; StatusMsg: "{cm:InstallingClaude}"; Flags: runhidden waituntilterminated runasoriginaluser; Tasks: claudecode
Filename: "{app}\bin\graphit.exe"; Parameters: "--install-helper formulas"; StatusMsg: "{cm:InstallingFormulas}"; Flags: runhidden waituntilterminated runasoriginaluser; Tasks: formulas
Filename: "{app}\bin\graphit.exe"; Description: "{cm:LaunchProgram,Graphit}"; Flags: nowait postinstall skipifsilent
