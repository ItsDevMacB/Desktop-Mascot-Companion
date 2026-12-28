; The installer of Desk Buddy, DeskBuddy-Setup.exe: for the user alone, without administrator, with its own
; pages to leave the pet as you like it before the first time. It is also how the program updates itself:
; with /UPDATE it takes the place of the running one without closing it.
; Compiled by build.ps1: ISCC /DVersion=1.2.3 /DExe=path\desk-buddy.exe desk-buddy.iss

#ifndef Version
  #error Give the version: /DVersion=1.2.3
#endif
#ifndef Exe
  #error Give the program: /DExe=path\desk-buddy.exe
#endif

#define Name "Desk Buddy"
#define Publisher "ItsDevMacB"
#define ExeName "desk-buddy.exe"
#define Page "https://github.com/ItsDevMacB/Desktop-Mascot-Companion"
; How Windows knows its notices, and who gets the click on one.
#define ModelId "ItsDevMacB.DeskBuddy"
#define ActivatorId "2F7C1E64-5A0B-4E3C-9D7B-C8A1F6B0D452"

#include "texts.iss"

[Setup]
AppId={{6D8B4F0E-93C1-4B7A-A2F5-0D35C6E1B7A9}
AppName={#Name}
AppVersion={#Version}
AppVerName={#Name} {#Version}
AppPublisher={#Publisher}
AppPublisherURL={#Page}
AppSupportURL={#Page}/issues
AppUpdatesURL={#Page}/releases
AppCopyright=Copyright (c) 2026 {#Publisher}. MIT License. Unofficial fan project.
VersionInfoVersion={#Version}
VersionInfoProductVersion={#Version}
VersionInfoCompany={#Publisher}
VersionInfoProductName={#Name}
VersionInfoDescription={#Name} Setup
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\{#Name}
DisableWelcomePage=no
DisableDirPage=auto
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
; The pet stays on screen while it updates itself: it is moved aside, never closed.
CloseApplications=no
RestartApplications=no
ShowLanguageDialog=auto
OutputBaseFilename=DeskBuddy-Setup
Compression=lzma2/max
SolidCompression=yes
SetupIconFile=..\assets\desk-buddy.ico
UninstallDisplayIcon={app}\{#ExeName}
UninstallDisplayName={#Name}
WizardStyle=modern dynamic windows11
WizardImageFile=pictures\side-light-202.png,pictures\side-light-269.png,pictures\side-light-336.png,pictures\side-light-403.png,pictures\side-light-430.png,pictures\side-light-498.png,pictures\side-light-534.png
WizardImageFileDynamicDark=pictures\side-dark-202.png,pictures\side-dark-269.png,pictures\side-dark-336.png,pictures\side-dark-403.png,pictures\side-dark-430.png,pictures\side-dark-498.png,pictures\side-dark-534.png
WizardSmallImageFile=pictures\small-*.png
WizardSmallImageFileDynamicDark=pictures\small-*.png
WizardSmallImageBackColor=none
WizardSmallImageBackColorDynamicDark=none

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "spanish"; MessagesFile: "compiler:Languages\Spanish.isl"

[Messages]
english.WelcomeLabel2=This will install [name/ver] for you alone: a pixel pet loose on your screen.%n%nIt is unofficial and free, made by a fan. No administrator needed.
spanish.WelcomeLabel2=Se instalará [name/ver] solo para ti: una mascota de píxeles suelta en tu pantalla.%n%nEs gratis y no oficial, hecha por un fan. No pide permisos de administrador.

[CustomMessages]
english.in_use=The program that is there could not be moved aside. Close Desk Buddy and try again.
spanish.in_use=No se pudo apartar el programa que ya estaba. Cierra Desk Buddy e inténtalo otra vez.
english.look_about=How it looks. You can change it later from its menu.
spanish.look_about=Cómo se ve. Puedes cambiarlo después desde su menú.
english.habits_about=What it does and what it notices. You can change it later from its menu.
spanish.habits_about=Qué hace y qué nota. Puedes cambiarlo después desde su menú.
english.keep_settings=Keep your settings (its colour, size and habits) for the next time?
spanish.keep_settings=¿Conservar tus ajustes (su color, tamaño y hábitos) para la próxima vez?

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
; First: if anything after it fails, the one that was there comes back.
Source: "{#Exe}"; DestDir: "{app}"; DestName: "{#ExeName}"; Flags: ignoreversion
Source: "..\assets\desk-buddy.png"; DestDir: "{app}"; Flags: ignoreversion
Source: "pictures\coat-*.png"; Flags: dontcopy

[Icons]
Name: "{userprograms}\{#Name}"; Filename: "{app}\{#ExeName}"; AppUserModelID: "{#ModelId}"; AppUserModelToastActivatorCLSID: "{{{#ActivatorId}}"; Check: not IsUpdate
Name: "{userdesktop}\{#Name}"; Filename: "{app}\{#ExeName}"; AppUserModelID: "{#ModelId}"; Tasks: desktopicon; Check: not IsUpdate

[Registry]
Root: HKCU; Subkey: "Software\Classes\AppUserModelId\{#ModelId}"; ValueType: expandsz; ValueName: "DisplayName"; ValueData: "{#Name}"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\AppUserModelId\{#ModelId}"; ValueType: expandsz; ValueName: "IconUri"; ValueData: "{app}\desk-buddy.png"
Root: HKCU; Subkey: "Software\Classes\AppUserModelId\{#ModelId}"; ValueType: string; ValueName: "CustomActivator"; ValueData: "{{{#ActivatorId}}"
Root: HKCU; Subkey: "Software\Classes\deskbuddy"; ValueType: string; ValueData: "URL:{#Name}"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\deskbuddy"; ValueType: string; ValueName: "URL Protocol"; ValueData: ""
Root: HKCU; Subkey: "Software\Classes\deskbuddy\shell\open\command"; ValueType: string; ValueData: """{app}\{#ExeName}"" ""%1"""

[Run]
; The new one sends the old one away and takes its place.
Filename: "{app}\{#ExeName}"; Parameters: "start"; Flags: nowait; Check: IsUpdate
Filename: "{app}\{#ExeName}"; Parameters: "show"; Description: "{cm:LaunchProgram,{#Name}}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
Type: files; Name: "{app}\desk-buddy.old.exe"
Type: files; Name: "{app}\desk-buddy.failed.exe"
; What it downloads, and the copy that the first versions made of themselves.
Type: filesandordirs; Name: "{localappdata}\DeskBuddy"
Type: dirifempty; Name: "{app}"

[Code]
#include "pages.pas"
#include "takeover.pas"
