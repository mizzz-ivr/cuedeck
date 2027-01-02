[Setup]
AppId=org.cuedeck.windows
AppName=CueDeck
AppVersion=0.5.0
AppPublisher=mizzz-ivr
AppPublisherURL=https://github.com/mizzz-ivr/cuedeck
DefaultDirName={localappdata}\Programs\CueDeck
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
WizardStyle=modern
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableWelcomePage=yes
DisableReadyPage=yes
ShowLanguageDialog=no
CloseApplications=no
OutputDir=dist
OutputBaseFilename=CueDeck-Setup-0.5.0-x64
UninstallDisplayIcon={app}\cuedeck.exe
Compression=lzma2
SolidCompression=yes
[Languages]
Name: "ja"; MessagesFile: "compiler:Languages\Japanese.isl"

[Files]
Source: "dist\win\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs
[Icons]
Name: "{userdesktop}\CueDeck"; Filename: "{app}\cuedeck.exe"; Check: MakeShortcut
Name: "{userprograms}\CueDeck\CueDeck"; Filename: "{app}\cuedeck.exe"
Name: "{userprograms}\CueDeck\CueDeck - 録画フォルダーを変更"; Filename: "{app}\cuedeck.exe"; Parameters: "--folder"
Name: "{userprograms}\CueDeck\CueDeck - Stream Deck Plugin"; Filename: "{app}\CueDeck.streamDeckPlugin"
Name: "{userprograms}\CueDeck\CueDeck - README"; Filename: "{app}\README.md"

[Run]
Filename: "{app}\CueDeck.streamDeckPlugin"; Flags: shellexec nowait skipifsilent; Check: OpenDeck
Filename: "{app}\cuedeck.exe"; Description: "CueDeck で録画一覧を開く"; Flags: postinstall nowait skipifsilent

[Code]
var
  Page: TInputDirWizardPage;
  Audio, Deck, Shortcut: TNewCheckBox;
  Existing, HasFF, CanGet: Boolean;
  WinGetPath: String;

function Choice(Y: Integer; Caption: String): TNewCheckBox;
begin
  Result := TNewCheckBox.Create(Page);
  Result.Parent := Page.Surface;
  Result.SetBounds(0, Y, Page.SurfaceWidth, ScaleY(23));
  Result.Caption := Caption;
end;

function MakeShortcut: Boolean; begin Result := Shortcut.Checked and not WizardSilent; end;
function OpenDeck: Boolean;
begin
  Result := Deck.Checked and not WizardSilent;
end;

procedure InitializeWizard;
var
  Videos, Prompt, AudioTitle: String; Help: TNewStaticText;
  Y: Integer;
begin
  Existing := FileExists(ExpandConstant('{localappdata}\CueDeck\folder.txt'));
  WinGetPath := ExpandConstant('{localappdata}\Microsoft\WindowsApps\winget.exe');
  CanGet := FileExists(WinGetPath);
  HasFF := (FileSearch('ffmpeg.exe', GetEnv('PATH')) <> '') or
    FileExists(ExpandConstant('{app}\ffmpeg.exe')) or
    FileExists(ExpandConstant('{localappdata}\Microsoft\WinGet\Links\ffmpeg.exe'));
  Videos := GetEnv('USERPROFILE') + '\Videos';
  if RegQueryStringValue(HKCU,'Software\Microsoft\Windows\CurrentVersion\Explorer\Shell Folders','My Video',Prompt) then
    if DirExists(Prompt) then Videos := Prompt;
  if not DirExists(Videos) then Videos := '';
  if Existing then Prompt := '現在の録画フォルダーと設定を引き継ぎます。録画ファイルは変更しません。'
  else Prompt := 'OBS や Streamlabs の録画先を選んでください。あとから変更できます。';
  Page := CreateInputDirPage(wpSelectDir, 'CueDeck のセットアップ',
    'この PC だけで録画を整理・再生できます。', Prompt, False, '');
  Page.Add('録画フォルダー');
  Page.Values[0] := Videos;
  if Existing then begin
    Page.Values[0] := ExpandConstant('{localappdata}'); Page.Edits[0].Visible := False;
    Page.PromptLabels[0].Visible := False;
    Page.Buttons[0].Visible := False;
    Y := Page.SubCaptionLabel.Top + Page.SubCaptionLabel.Height + ScaleY(16);
  end else Y := Page.Edits[0].Top + Page.Edits[0].Height + ScaleY(12);
  if HasFF then AudioTitle := 'FFmpeg 検出済み  /  音声ハイライト・切り出しに使用'
  else if CanGet then AudioTitle := 'FFmpeg を追加ダウンロードする（WinGet / Gyan Essentials）'
  else AudioTitle := 'FFmpeg 未検出  /  音声解析には別途インストールが必要です';
  Audio := Choice(Y, AudioTitle);
  Audio.Enabled := CanGet and not HasFF;
  Audio.Checked := HasFF;
  Shortcut := Choice(Y + ScaleY(28), 'デスクトップに CueDeck のショートカットを作成');
  Shortcut.Checked := not Existing;
  Deck := Choice(Y + ScaleY(56), 'Stream Deck プラグインを追加・更新（別画面で確認）');
  Help := TNewStaticText.Create(Page);
  Help.Parent := Page.Surface;
  Help.AutoSize := False;
  Help.WordWrap := True;
  Help.SetBounds(0, Deck.Top + Deck.Height + ScaleY(14), Page.SurfaceWidth, ScaleY(72));
  Help.Font.Color := clGrayText;
  Help.Caption := '録画の再生には CueDeck だけで十分です。音声の盛り上がり検出とクリップの書き出しには FFmpeg を使います。' + #13#10 + '録画を開始するには、別途 Streamlabs Desktop を起動してください。';
  Deck.Enabled := FileExists(ExpandConstant('{pf64}\Elgato\StreamDeck\StreamDeck.exe')) or
                  DirExists(ExpandConstant('{userappdata}\Elgato\StreamDeck'));
end;

function NextButtonClick(PageID: Integer): Boolean;
var P: String;
begin
  Result := True;
  if (PageID <> Page.ID) or Existing or WizardSilent then exit;
  P := Trim(Page.Values[0]);
  if (Copy(P,2,2) <> ':\') or not DirExists(P) then begin
    MsgBox('この PC にある録画フォルダーを選択してください。', mbError, MB_OK);
    Result := False;
  end;
end;

function RunCue(Params: String): Boolean;
var Code: Integer;
begin
  Result := Exec(ExpandConstant('{app}\cuedeck.exe'), Params, ExpandConstant('{app}'),
                 SW_HIDE, ewWaitUntilTerminated, Code) and (Code = 0);
end;

procedure CurStepChanged(Step: TSetupStep);
var Code: Integer; P: String;
begin
  if (Step <> ssPostInstall) or WizardSilent then exit;
  if not Existing then begin
    P := RemoveBackslashUnlessRoot(Trim(Page.Values[0]));
    if Copy(P,Length(P),1) = '\' then P := P + '.';
    if not RunCue('--setup-folder "' + P + '"') then
      MsgBox('初回起動時に録画フォルダーを選択してください。', mbInformation, MB_OK);
  end;
  if Audio.Enabled and Audio.Checked and not RunCue('--check-ffmpeg') then begin
    WizardForm.StatusLabel.Caption := 'FFmpeg を準備しています…';
    Exec(WinGetPath, 'install --id Gyan.FFmpeg.Essentials --exact --source winget --scope user --silent --disable-interactivity --no-upgrade',
         ExpandConstant('{app}'), SW_HIDE, ewWaitUntilTerminated, Code);
    if not RunCue('--check-ffmpeg') then
      MsgBox('FFmpeg を確認できませんでした。録画の再生は利用できます。音声解析には FFmpeg を導入してください。', mbInformation, MB_OK);
  end;
end;
