[Setup]
AppId=org.cuedeck.windows
AppName=CueDeck
AppVersion=0.2.1
AppPublisher=mizzz-ivr
AppPublisherURL=https://github.com/mizzz-ivr/cuedeck
DefaultDirName={localappdata}\Programs\CueDeck
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
WizardStyle=modern
OutputDir=dist
OutputBaseFilename=CueDeck-Setup-0.2.1-x64
UninstallDisplayIcon={app}\cuedeck.exe
Compression=lzma2
SolidCompression=yes
[Languages]
Name: "ja"; MessagesFile: "compiler:Languages\Japanese.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"
[Files]
Source: "dist\win\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs
[Icons]
Name: "{userprograms}\CueDeck\CueDeck"; Filename: "{app}\cuedeck.exe"
Name: "{userprograms}\CueDeck\CueDeck - 録画フォルダーを変更"; Filename: "{app}\cuedeck.exe"; Parameters: "--folder"
Name: "{userprograms}\CueDeck\CueDeck - Stream Deck Plugin"; Filename: "{app}\CueDeck.streamDeckPlugin"
Name: "{userprograms}\CueDeck\CueDeck - README"; Filename: "{app}\README.md"
