[Setup]
AppId={{BB7A5D63-302D-4263-BC93-6A1576D1A492}
AppName=Soneca Terminal
AppVersion={#Version}
AppPublisher=Soneca Terminal contributors
AppPublisherURL=https://github.com/astrals2/soneca-terminal
DefaultDirName={localappdata}\Programs\Soneca Terminal
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64os
ArchitecturesInstallIn64BitMode=x64os
MinVersion=10.0.17763
SetupIconFile=..\assets\soneca.ico
UninstallDisplayIcon={app}\Soneca.exe
Compression=lzma2
SolidCompression=yes

[Files]
Source: "{#Payload}\*"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Soneca Terminal"; Filename: "{app}\Soneca.exe"
