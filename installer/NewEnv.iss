; NewEnv installer (Inno Setup 6)
; Build with scripts\package.ps1, which passes RepoRoot and AppVersion.

#ifndef RepoRoot
  #define RepoRoot ".."
#endif
#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif

[Setup]
AppId={{7F3A2C91-5D84-4B6E-9E21-8C4F6A1D2B73}
AppName=NewEnv
AppVersion={#AppVersion}
AppVerName=NewEnv {#AppVersion}
AppPublisher=Apursuit
AppPublisherURL=https://github.com/Apursuit/NewEnv
DefaultDirName={localappdata}\NewEnv
DefaultGroupName=NewEnv
DisableDirPage=no
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
SourceDir={#RepoRoot}
OutputDir={#RepoRoot}\dist
OutputBaseFilename=NewEnv_x64_setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
SetupIconFile={#RepoRoot}\assets\newenv.ico
LicenseFile={#RepoRoot}\LICENSE
UninstallDisplayName=NewEnv
UninstallDisplayIcon={app}\newenv.ico
UsePreviousAppDir=yes
CloseApplications=no
RestartApplications=no

[Languages]
Name: "chinesesimplified"; MessagesFile: "installer\ChineseSimplified.isl"

[Tasks]
Name: "addpath"; Description: "将 NewEnv 加入用户 PATH（首次启动后生效）"; GroupDescription: "环境："
Name: "desktopicon"; Description: "创建桌面快捷方式"; GroupDescription: "附加快捷方式："

[Files]
Source: "target\release\newenv-app.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "target\release\newenv.exe"; DestDir: "{app}"; Flags: ignoreversion

Source: "LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "THIRD-PARTY-NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "assets\newenv.ico"; DestDir: "{app}"; Flags: ignoreversion

Source: "licenses\*"; DestDir: "{app}\licenses"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{group}\NewEnv"; Filename: "{app}\newenv-app.exe"; IconFilename: "{app}\newenv.ico"; IconIndex: 0
Name: "{group}\Uninstall NewEnv"; Filename: "{uninstallexe}"
Name: "{autodesktop}\NewEnv"; Filename: "{app}\newenv-app.exe"; IconFilename: "{app}\newenv.ico"; IconIndex: 0; Tasks: desktopicon

[Run]
Filename: "{app}\newenv-app.exe"; Description: "启动 NewEnv"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
Type: filesandordirs; Name: "{app}\bin"
Type: filesandordirs; Name: "{app}\versions"
Type: filesandordirs; Name: "{app}\cache"
Type: filesandordirs; Name: "{app}\config"
Type: filesandordirs; Name: "{app}\logs"
Type: filesandordirs; Name: "{app}\data"
Type: files; Name: "{app}\bootstrap.json"
Type: files; Name: "{app}\bootstrap.json.bak"
Type: files; Name: "{app}\bootstrap.json.lock"
Type: files; Name: "{app}\theme.txt"
Type: files; Name: "{app}\installer-init.ini"

[Code]
const
  DRIVE_FIXED = 3;

function GetDriveTypeW(lpRootPathName: string): UINT;
  external 'GetDriveTypeW@kernel32.dll stdcall';

procedure SHChangeNotify(EventId: Longint; Flags: UINT; Item1, Item2: Longint);
  external 'SHChangeNotify@shell32.dll stdcall';

function DirHasEntries(Dir: String): Boolean;
var
  FindRec: TFindRec;
begin
  Result := False;
  if FindFirst(AddBackslash(Dir) + '*', FindRec) then
  begin
    repeat
      if (FindRec.Name <> '.') and (FindRec.Name <> '..') then
        Result := True;
    until Result or (not FindNext(FindRec));
    FindClose(FindRec);
  end;
end;

function IsExistingNewEnvDir(Dir: String): Boolean;
begin
  Result :=
    FileExists(AddBackslash(Dir) + 'config\state.json') or
    FileExists(AddBackslash(Dir) + 'newenv-app.exe') or
    FileExists(AddBackslash(Dir) + 'newenv.exe');
end;

function IsProtectedDir(Dir: String): Boolean;
var
  LowerDir: String;
begin
  LowerDir := Lowercase(Dir);
  Result :=
    (Pos('\windows', LowerDir) > 0) or
    (Pos('\program files', LowerDir) > 0) or
    (Pos('\system32', LowerDir) > 0);
end;

function CanWriteDir(Dir: String): Boolean;
var
  TestFile: String;
begin
  TestFile := AddBackslash(Dir) + '.newenv-write-test.tmp';
  Result := SaveStringToFile(TestFile, 'test', False);
  if Result then
    DeleteFile(TestFile);
end;

procedure RemoveCreatedDirs(StartDir, StopAt: String);
var
  Cur: String;
begin
  Cur := StartDir;
  while (Length(Cur) > Length(StopAt)) and DirExists(Cur) do
  begin
    if not RemoveDir(Cur) then
      Break;
    Cur := ExtractFileDir(Cur);
  end;
end;

function ValidateInstallDir(Dir: String): String;
var
  Root: String;
  Parent: String;
begin
  Result := '';
  if Dir = '' then
  begin
    Result := '请选择安装目录。';
    Exit;
  end;
  if Copy(Dir, 1, 2) = '\\' then
  begin
    Result := '不支持 UNC 或网络路径。';
    Exit;
  end;
  if (Length(Dir) < 3) or (Dir[2] <> ':') or (Dir[3] <> '\') then
  begin
    Result := '请使用带盘符的绝对路径。';
    Exit;
  end;
  if Length(Dir) <= 3 then
  begin
    Result := '不能使用盘符根目录，请选择其下的子目录。';
    Exit;
  end;
  Root := Copy(Dir, 1, 3);
  if GetDriveTypeW(Root) <> DRIVE_FIXED then
  begin
    Result := '请选择本地固定磁盘上的目录。';
    Exit;
  end;
  if IsProtectedDir(Dir) then
  begin
    Result := '不能使用受保护的系统目录或 Program Files 目录。';
    Exit;
  end;
  if FileExists(Dir) then
  begin
    Result := '所选路径是一个已存在的文件。';
    Exit;
  end;
  if DirExists(Dir) then
  begin
    if DirHasEntries(Dir) and (not IsExistingNewEnvDir(Dir)) then
    begin
      Result := '所选目录非空，请选择空目录。';
      Exit;
    end;
    if not CanWriteDir(Dir) then
    begin
      Result := '当前用户无法写入所选目录。';
      Exit;
    end;
  end
  else
  begin
    Parent := ExtractFileDir(Dir);
    while (Parent <> '') and (not DirExists(Parent)) do
      Parent := ExtractFileDir(Parent);
    if (Parent = '') or (not DirExists(Parent)) then
    begin
      Result := '无法创建所选目录。';
      Exit;
    end;
    // Check directory-creation permission instead of write-file permission on
    // the parent: on C:\ standard users may create folders but not files.
    if not ForceDirectories(Dir) then
    begin
      Result := '当前用户无法创建所选目录。';
      Exit;
    end;
    if not CanWriteDir(Dir) then
    begin
      RemoveCreatedDirs(Dir, Parent);
      Result := '当前用户无法写入所选目录。';
      Exit;
    end;
    // Let the installer create {app} later so it owns the directory and can
    // remove it cleanly during uninstall.
    RemoveCreatedDirs(Dir, Parent);
  end;
  if Length(Dir) > 120 then
  begin
    if MsgBox('安装路径超过 120 个字符，部分工具可能无法正确处理长路径。是否继续？',
      mbConfirmation, MB_YESNO) = IDNO then
    begin
      Result := '请选择更短的安装路径。';
      Exit;
    end;
  end;
end;

function NextButtonClick(CurPageID: Integer): Boolean;
var
  Err: String;
begin
  Result := True;
  if CurPageID = wpSelectDir then
  begin
    Err := ValidateInstallDir(WizardDirValue);
    if Err <> '' then
    begin
      MsgBox(Err, mbError, MB_OK);
      Result := False;
    end;
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  CheckExitCode: Integer;
begin
  Result := ValidateInstallDir(ExpandConstant('{app}'));
  if Result <> '' then Exit;
  ExtractTemporaryFile('newenv.exe');
  if not Exec(ExpandConstant('{tmp}\newenv.exe'),
    'installer-check "' + ExpandConstant('{app}') + '"',
    '', SW_HIDE, ewWaitUntilTerminated, CheckExitCode) then
    Result := '无法检查运行中的程序'
  else if CheckExitCode <> 0 then
    Result := '请先停止所有运行时并正常退出 NewEnv，然后重试';
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  Marker: String;
  SyncCode: Integer;
begin
  if CurStep = ssPostInstall then
  begin
    if not Exec(ExpandConstant('{app}\newenv.exe'), 'installer-sync',
      '', SW_HIDE, ewWaitUntilTerminated, SyncCode) then
      RaiseException('无法更新命令入口');
    if SyncCode <> 0 then
      RaiseException('无法更新命令入口，请关闭正在运行的工具后重新安装');
    Marker := ExpandConstant('{app}\installer-init.ini');
    if FileExists(ExpandConstant('{app}\bootstrap.json')) then
      Exit;
    if WizardIsTaskSelected('addpath') then
      SaveStringToFile(Marker, 'path=add'#13#10, False)
    else
      DeleteFile(Marker);
    SHChangeNotify($08000000, 0, 0, 0);
  end;
end;

function InitializeUninstall(): Boolean;
var
  ResultCode: Integer;
  Cli: String;
begin
  Result := False;
  if UninstallSilent then Exit;
  if MsgBox('卸载将永久删除此目录中的数据库数据、运行时、配置和日志，无法恢复。是否继续？',
    mbConfirmation, MB_YESNO or MB_DEFBUTTON2) <> IDYES then Exit;
  Cli := ExpandConstant('{app}\newenv.exe');
  if not FileExists(Cli) then
  begin
    MsgBox('缺少清理程序，已取消卸载', mbError, MB_OK);
    Exit;
  end;
  if not Exec(Cli, 'uninstall-cleanup', '', SW_HIDE, ewWaitUntilTerminated, ResultCode) then
  begin
    MsgBox('无法执行环境清理，已取消卸载', mbError, MB_OK);
    Exit;
  end;
  if ResultCode <> 0 then
  begin
    MsgBox('请先停止运行时并正常退出 NewEnv，确认配置完整后重试', mbError, MB_OK);
    Exit;
  end;
  Result := True;
end;
