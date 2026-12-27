{ The two pages of its own: how the pet looks and what it does. They start from the settings that are
  there, if any, and leave them with `desk-buddy.exe configure`. }

const
  RunKey = 'Software\Microsoft\Windows\CurrentVersion\Run';
  ApprovedKey = 'Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run';
  RunName = 'DeskBuddy';
  { The pixels that the pet takes across, and the ones that the preview may, at 100 %. }
  PetUnits = 36;
  PreviewWidth = 110;

var
  LookPage, HabitsPage: TWizardPage;
  Coats, Sizes, Paces, Notices: TArrayOfString;
  CoatButtons: array of TNewRadioButton;
  SizeList, PaceList: TNewComboBox;
  NoticeBoxes: array of TNewCheckBox;
  StartupBox: TNewCheckBox;
  Preview: TBitmapImage;
  { What settings.json said, and what the pages said before anybody touched them. }
  SavedText, WordsAtFirst: String;

function Split(Text: String): TArrayOfString;
var
  Count, At: Integer;
begin
  Count := 0;
  repeat
    At := Pos(',', Text);
    if At = 0 then
      At := Length(Text) + 1;
    SetArrayLength(Result, Count + 1);
    Result[Count] := Copy(Text, 1, At - 1);
    Delete(Text, 1, At);
    Count := Count + 1;
  until Text = '';
end;

function SettingsFile: String;
begin
  Result := ExpandConstant('{userappdata}\DeskBuddy\settings.json');
end;

{ The value of a setting as the program writes it, "key": value, without quotes. Or what it comes with. }
function Saved(Key, Otherwise: String): String;
var
  At: Integer;
  Rest: String;
begin
  Result := Otherwise;
  At := Pos('"' + Key + '"', SavedText);
  if At = 0 then
    exit;
  Rest := Trim(Copy(SavedText, At + Length(Key) + 2, 64));
  if Copy(Rest, 1, 1) <> ':' then
    exit;
  Rest := Trim(Copy(Rest, 2, 64));
  if Copy(Rest, 1, 1) = '"' then begin
    Delete(Rest, 1, 1);
    At := Pos('"', Rest);
  end else begin
    At := 1;
    while (At <= Length(Rest)) and (Pos(Rest[At], 'truefals') > 0) do
      At := At + 1;
  end;
  if At > 1 then
    Result := Copy(Rest, 1, At - 1);
end;

{ Whether Windows starts it: it has asked for it, and you have not turned it off outside of it. The first
  time, it is what is offered. }
function StartsUp: Boolean;
var
  Mark: AnsiString;
begin
  if not FileExists(SettingsFile) then
    Result := True
  else
    Result := RegValueExists(HKEY_CURRENT_USER, RunKey, RunName) and
      not (RegQueryBinaryValue(HKEY_CURRENT_USER, ApprovedKey, RunName, Mark) and
        (Length(Mark) > 0) and (Ord(Mark[1]) mod 2 = 1));
end;

function AddText(Page: TWizardPage; Caption: String; Left, Top, Width: Integer): TNewStaticText;
begin
  Result := TNewStaticText.Create(Page);
  Result.Parent := Page.Surface;
  Result.AutoSize := False;
  Result.WordWrap := True;
  Result.SetBounds(Left, Top, Width, ScaleY(17));
  Result.Caption := Caption;
  Result.AdjustHeight;
end;

{ A list of choices, with the one that is saved. }
function AddList(Page: TWizardPage; Key: String; Values: TArrayOfString; Left, Top: Integer): TNewComboBox;
var
  I: Integer;
begin
  Result := TNewComboBox.Create(Page);
  Result.Parent := Page.Surface;
  Result.Style := csDropDownList;
  Result.SetBounds(Left, Top, ScaleX(180), Result.Height);
  for I := 0 to GetArrayLength(Values) - 1 do begin
    Result.Items.Add(CustomMessage('settings_' + Key + '_' + Values[I]));
    if Values[I] = Saved(Key, 'medium') then
      Result.ItemIndex := I;
  end;
  if Result.ItemIndex < 0 then
    Result.ItemIndex := 1;
end;

function ChosenCoat: String;
var
  I: Integer;
begin
  Result := '';
  for I := 0 to GetArrayLength(Coats) - 1 do
    if CoatButtons[I].Checked then
      Result := Coats[I];
end;

{ A colour of one's own has no picture. }
procedure ShowPreview(Sender: TObject);
var
  Coat, Name: String;
  Units: Integer;
begin
  Coat := ChosenCoat;
  Preview.Visible := Coat <> '';
  if Coat = '' then
    exit;
  Units := ScaleX(PreviewWidth) div PetUnits;
  if Units < 2 then
    Units := 2;
  if Units > 7 then
    Units := 7;
  Name := 'coat-' + Copy(Coat, 2, 6) + '-' + IntToStr(Units) + '.png';
  if not FileExists(ExpandConstant('{tmp}\') + Name) then
    ExtractTemporaryFile(Name);
  Preview.PngImage.LoadFromFile(ExpandConstant('{tmp}\') + Name);
end;

{ A square of that colour, "#rrggbb": Windows wants it the other way around. }
procedure AddSwatch(Page: TWizardPage; Coat: String; Left, Top: Integer);
var
  Swatch: TBitmapImage;
  Color: Integer;
begin
  Color := StrToInt('$' + Copy(Coat, 6, 2) + Copy(Coat, 4, 2) + Copy(Coat, 2, 2));
  Swatch := TBitmapImage.Create(Page);
  Swatch.Parent := Page.Surface;
  Swatch.SetBounds(Left, Top, ScaleX(14), ScaleY(14));
  Swatch.Bitmap.Width := Swatch.Width;
  Swatch.Bitmap.Height := Swatch.Height;
  Swatch.Bitmap.Canvas.Brush.Color := Color;
  Swatch.Bitmap.Canvas.Pen.Color := Color;
  Swatch.Bitmap.Canvas.Rectangle(0, 0, Swatch.Width, Swatch.Height);
end;

{ The colours of the menu, in two columns, each with its name. One of your own stays as it is. }
procedure AddCoats(Page: TWizardPage; Top: Integer);
var
  I, Count, Left, Row: Integer;
  Coat: String;
  IsOwn: Boolean;
begin
  Coat := Lowercase(Saved('coat', Coats[0]));
  IsOwn := True;
  for I := 0 to GetArrayLength(Coats) - 1 do
    if Coats[I] = Coat then
      IsOwn := False;
  Count := GetArrayLength(Coats);
  if IsOwn then
    Count := Count + 1;
  SetArrayLength(CoatButtons, Count);
  for I := 0 to Count - 1 do begin
    Left := (I div 4) * ScaleX(140);
    Row := Top + (I mod 4) * ScaleY(24);
    CoatButtons[I] := TNewRadioButton.Create(Page);
    CoatButtons[I].Parent := Page.Surface;
    CoatButtons[I].SetBounds(Left + ScaleX(22), Row, ScaleX(114), ScaleY(19));
    if I < GetArrayLength(Coats) then begin
      AddSwatch(Page, Coats[I], Left, Row + ScaleY(2));
      CoatButtons[I].Caption := CustomMessage('coat_' + Copy(Coats[I], 2, 6));
      CoatButtons[I].Checked := Coats[I] = Coat;
    end else begin
      CoatButtons[I].Caption := CustomMessage('panel_custom');
      CoatButtons[I].Checked := True;
    end;
    CoatButtons[I].OnClick := @ShowPreview;
  end;
end;

procedure AddLookPage(AfterID: Integer);
begin
  LookPage := CreateCustomPage(AfterID, CustomMessage('panel_look'), CustomMessage('look_about'));
  AddText(LookPage, CustomMessage('settings_coat_label'), 0, 0, LookPage.SurfaceWidth);
  AddCoats(LookPage, ScaleY(24));
  Preview := TBitmapImage.Create(LookPage);
  Preview.Parent := LookPage.Surface;
  Preview.Center := True;
  Preview.BackColor := clNone;
  Preview.SetBounds(LookPage.SurfaceWidth - ScaleX(PreviewWidth), ScaleY(20), ScaleX(PreviewWidth), ScaleY(96));
  ShowPreview(nil);
  AddText(LookPage, CustomMessage('settings_size_label'), 0, ScaleY(136), LookPage.SurfaceWidth);
  SizeList := AddList(LookPage, 'size', Sizes, 0, ScaleY(156));
end;

procedure AddNotice(Index: Integer; Top: Integer);
var
  Key: String;
  About: TNewStaticText;
begin
  Key := 'settings_' + Notices[Index];
  NoticeBoxes[Index] := TNewCheckBox.Create(HabitsPage);
  NoticeBoxes[Index].Parent := HabitsPage.Surface;
  NoticeBoxes[Index].SetBounds(0, Top, HabitsPage.SurfaceWidth, ScaleY(17));
  NoticeBoxes[Index].Caption := CustomMessage(Key + '_label');
  NoticeBoxes[Index].Checked := Saved(Notices[Index], 'true') = 'true';
  About := AddText(HabitsPage, CustomMessage(Key + '_description'), ScaleX(17), Top + ScaleY(18),
    HabitsPage.SurfaceWidth - ScaleX(17));
  About.Enabled := False;
end;

procedure AddHabitsPage(AfterID: Integer);
var
  I: Integer;
begin
  HabitsPage := CreateCustomPage(AfterID, CustomMessage('panel_habits'), CustomMessage('habits_about'));
  AddText(HabitsPage, CustomMessage('settings_pace_label'), 0, ScaleY(4), ScaleX(200));
  PaceList := AddList(HabitsPage, 'pace', Paces, ScaleX(210), 0);
  SetArrayLength(NoticeBoxes, GetArrayLength(Notices));
  for I := 0 to GetArrayLength(Notices) - 1 do
    AddNotice(I, ScaleY(32) + I * ScaleY(37));
  StartupBox := TNewCheckBox.Create(HabitsPage);
  StartupBox.Parent := HabitsPage.Surface;
  StartupBox.SetBounds(0, ScaleY(38) + GetArrayLength(Notices) * ScaleY(37),
    HabitsPage.SurfaceWidth, ScaleY(17));
  StartupBox.Caption := CustomMessage('win_startup');
  StartupBox.Checked := StartsUp;
end;

function OnOff(IsOn: Boolean): String;
begin
  if IsOn then
    Result := 'on'
  else
    Result := 'off';
end;

{ What the pages say, as words for `configure`, each between spaces. }
function Words: String;
var
  I: Integer;
begin
  Result := ' size=' + Sizes[SizeList.ItemIndex] + ' pace=' + Paces[PaceList.ItemIndex] + ' ';
  if ChosenCoat <> '' then
    Result := Result + 'coat=' + ChosenCoat + ' ';
  for I := 0 to GetArrayLength(Notices) - 1 do
    Result := Result + Notices[I] + '=' + OnOff(NoticeBoxes[I].Checked) + ' ';
  Result := Result + 'startup=' + OnOff(StartupBox.Checked) + ' ';
end;

{ Everything the first time. After that, only what you have changed here: starting up may have been turned
  off in the Task Manager, and it stays that way. }
function ChangedWords: String;
var
  Rest, Word: String;
  At: Integer;
begin
  Result := '';
  Rest := Trim(Words) + ' ';
  while Rest <> '' do begin
    At := Pos(' ', Rest);
    Word := Copy(Rest, 1, At - 1);
    Delete(Rest, 1, At);
    if (WordsAtFirst = '') or (Pos(' ' + Word + ' ', WordsAtFirst) = 0) then
      Result := Result + ' ' + Word;
  end;
end;

procedure InitializeWizard;
var
  Text: AnsiString;
begin
  Coats := Split('{#Coats}');
  Sizes := Split('small,medium,large,huge');
  Paces := Split('minimal,low,medium,high');
  Notices := Split('watch_typing,follow_claude,follow_chat,captions');
  if LoadStringFromFile(SettingsFile, Text) then
    SavedText := String(Text);
  AddLookPage(wpSelectDir);
  AddHabitsPage(LookPage.ID);
  if FileExists(SettingsFile) then
    WordsAtFirst := Words;
end;
