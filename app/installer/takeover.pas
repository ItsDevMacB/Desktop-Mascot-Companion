{ Making way: sending away the pet that runs, moving aside the program that is there and putting it back if
  anything fails. And, at the end, leaving no trace. }

const
  { The title of the window by which one that runs is found. }
  MainWindow = 'Desk Buddy senses';
  { How many times it looks, and how long it waits between one look and the next, in milliseconds. }
  Looks = 100;
  Pause = 100;

var
  { The program that was there is aside, a pet was running, and the new one is in its place. }
  IsMoved, WasRunning, IsDone: Boolean;

function HasWord(Name: String): Boolean;
var
  I: Integer;
begin
  Result := False;
  for I := 1 to ParamCount do
    if CompareText(ParamStr(I), Name) = 0 then
      Result := True;
end;

{ The program is updating itself. }
function IsUpdate: Boolean;
begin
  Result := HasWord('/UPDATE');
end;

function Installed: String;
begin
  Result := ExpandConstant('{app}\desk-buddy.exe');
end;

function Aside: String;
begin
  Result := ExpandConstant('{app}\desk-buddy.old.exe');
end;

{ Asks the one that runs to leave, whatever its version, and gives it time to. }
procedure SendAway(Program_: String);
var
  Code, I: Integer;
begin
  if not Exec(Program_, 'quit', '', SW_HIDE, ewWaitUntilTerminated, Code) then
    Log('the pet could not be asked to leave: ' + SysErrorMessage(Code));
  I := 0;
  while (FindWindowByWindowName(MainWindow) <> 0) and (I < Looks) do begin
    Sleep(Pause);
    I := I + 1;
  end;
end;

{ A program that has just left may still be held for a moment. }
procedure Discard(Path: String);
var
  I: Integer;
begin
  I := 0;
  while FileExists(Path) and not DeleteFile(Path) and (I < Looks) do begin
    Sleep(Pause);
    I := I + 1;
  end;
end;

{ Installed by hand, the pet leaves first. Updating, it stays on screen: the program it runs from is only
  moved aside, which Windows allows. }
function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  if not IsUpdate then begin
    WasRunning := FindWindowByWindowName(MainWindow) <> 0;
    ExtractTemporaryFile('desk-buddy.exe');
    SendAway(ExpandConstant('{tmp}\desk-buddy.exe'));
  end;
  if FileExists(Installed) then begin
    DeleteFile(Aside);
    IsMoved := RenameFile(Installed, Aside);
    if not IsMoved then
      Result := CustomMessage('in_use');
  end;
end;

{ What Windows starts with the session is the installed one from now on, also if it was the copy that the
  first versions made of themselves. That copy goes. }
procedure TakeOver;
var
  Folder: String;
begin
  if RegValueExists(HKEY_CURRENT_USER, RunKey, RunName) then
    RegWriteStringValue(HKEY_CURRENT_USER, RunKey, RunName, '"' + Installed + '" start');
  Folder := ExpandConstant('{localappdata}\DeskBuddy');
  if CompareText(Folder, ExpandConstant('{app}')) <> 0 then
    Discard(Folder + '\desk-buddy.exe');
end;

procedure Configure;
var
  Code: Integer;
  Said: String;
begin
  Said := ChangedWords;
  if Said = '' then
    exit;
  if not Exec(Installed, 'configure' + Said, '', SW_HIDE, ewWaitUntilTerminated, Code) or (Code <> 0) then
    Log('it could not be left as chosen: ' + IntToStr(Code));
end;

{ Updating, the new one throws the old one away once it has taken its place, and nobody is asked anything. }
procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep <> ssPostInstall then
    exit;
  IsDone := True;
  TakeOver;
  if IsUpdate then
    exit;
  Discard(Aside);
  if not WizardSilent then
    Configure;
end;

{ Anything that failed leaves everything as it was. }
procedure DeinitializeSetup;
var
  Code: Integer;
begin
  if IsDone then
    exit;
  if IsMoved then begin
    DeleteFile(Installed);
    if not RenameFile(Aside, Installed) then
      Log('the program that was there could not be put back');
  end;
  if WasRunning and FileExists(Installed) then
    Exec(Installed, 'start', '', SW_SHOWNORMAL, ewNoWait, Code);
end;

procedure RemovePet;
begin
  if FileExists(Installed) then begin
    SendAway(Installed);
    Discard(Installed);
  end;
  RegDeleteValue(HKEY_CURRENT_USER, RunKey, RunName);
  RegDeleteValue(HKEY_CURRENT_USER, ApprovedKey, RunName);
end;

{ They are yours: they stay unless you say otherwise. Without questions, they stay. }
procedure MindSettings;
var
  Folder: String;
  IsUnwanted: Boolean;
begin
  Folder := ExpandConstant('{userappdata}\DeskBuddy');
  if not DirExists(Folder) then
    exit;
  IsUnwanted := HasWord('/DELETESETTINGS');
  if not IsUnwanted and not UninstallSilent then
    IsUnwanted := MsgBox(CustomMessage('keep_settings'), mbConfirmation, MB_YESNO) = IDNO;
  if IsUnwanted then
    DelTree(Folder, True, True, True);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
    RemovePet;
  if CurUninstallStep = usPostUninstall then
    MindSettings;
end;
