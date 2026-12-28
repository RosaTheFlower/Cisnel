; SPDX-License-Identifier: GPL-3.0-or-later
; Instalador do Cisnel, feito com o Inno Setup 7.
;   ISCC /DVersao=0.16.1 /DExe=C:\pasta\Cisnel.exe /DSaida=C:\pasta /DArte=C:\pasta cisnel.iss
; Exe é o mesmo Cisnel.exe portátil. Arte é a pasta com Cisnel.ico, instalador-marca.png e instalador-lado.png.
; Instala só para quem está usando, sem pedir administrador. Assim o programa também
; consegue se atualizar sozinho, porque a pasta é da própria pessoa.
#ifndef Versao
  #error Informe a versão com /DVersao=
#endif

[Setup]
AppId={{7C1E5B0A-93D4-4F6B-A2C8-5D0E9B6F31CA}
AppName=Cisnel
AppVersion={#Versao}
AppVerName=Cisnel {#Versao}
AppPublisher=Rosa (RosaTheFlower)
AppPublisherURL=https://github.com/RosaTheFlower/Cisnel
AppSupportURL=https://github.com/RosaTheFlower/Cisnel/issues
AppCopyright=Copyright (C) 2026 Rosa (RosaTheFlower). GPL-3.0-or-later
VersionInfoVersion={#Versao}
VersionInfoDescription=Instalador do Cisnel
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\Cisnel
DisableProgramGroupPage=yes
DisableReadyPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
WizardStyle=modern dynamic
SetupIconFile={#Arte}\Cisnel.ico
WizardImageFile={#Arte}\instalador-lado.png
WizardSmallImageFile={#Arte}\instalador-marca.png
UninstallDisplayName=Cisnel
UninstallDisplayIcon={app}\Cisnel.exe
ChangesAssociations=yes
CloseApplications=yes
RestartApplications=no
OutputDir={#Saida}
OutputBaseFilename=Cisnel-Instalador
; O programa já leva os componentes compactados. Só o que sobra encolhe.
Compression=lzma2/fast
SolidCompression=no

[Languages]
Name: "ptbr"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "{#Exe}"; DestDir: "{app}"; DestName: "Cisnel.exe"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Cisnel"; Filename: "{app}\Cisnel.exe"
Name: "{autodesktop}\Cisnel"; Filename: "{app}\Cisnel.exe"; Tasks: desktopicon

[Run]
; O próprio programa liga os arquivos .cisnel a ele, com o ícone de papel.
Filename: "{app}\Cisnel.exe"; Parameters: "--associar"; StatusMsg: "Preparando os arquivos .cisnel..."; Flags: runhidden
Filename: "{app}\Cisnel.exe"; Description: "{cm:LaunchProgram,Cisnel}"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "{app}\Cisnel.exe"; Parameters: "--desassociar"; Flags: runhidden; RunOnceId: "Desassociar"

[UninstallDelete]
; Sobras de uma atualização. Projetos, preferências e recuperações não são apagados.
Type: files; Name: "{app}\Cisnel.exe.antigo"
Type: files; Name: "{app}\Cisnel.exe.novo"
