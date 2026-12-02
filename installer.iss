; =============================================================================
; اسکریپت کامل Inno Setup برای ساخت فایل نصبی حرفه‌ای بازی (Windows Installer)
; نام فایل را هنگام استفاده به installer.iss تغییر دهید و در ریشه پروژه (کنار Cargo.toml اصلی) قرار دهید.
; =============================================================================

#define MyAppName "Simorgh"
#define MyAppFolderName "SimorghMoba"
#define MyAppVersion "0.1.0"
#define MyAppPublisher "Simorgh Studio"
#define MyAppExeName "moba_client.exe"

[Setup]
; شناسه یکتای برنامه (این GUID را پس از انتشار اولیه هرگز تغییر ندهید تا نسخه‌های بعدی روی قبلی آپدیت شوند)
AppId={{8F4E2C9A-7B1D-4E6A-9C3B-5A2F8E1D0C4B}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher={#MyAppPublisher}

; نصب در %LOCALAPPDATA% بدون نیاز به دسترسی Admin (UAC)
; دلیل: سیستم آپدیت خودکار (updater_client.rs) بتواند فایل‌های exe و assets را بدون خطای Permission جایگزین کند
PrivilegesRequired=lowest
DefaultDirName={localappdata}\{#MyAppFolderName}
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=yes

; ظاهر مدرن و حرفه‌ای نصاب
WizardStyle=modern
SetupIconFile=moba_client\assets\icon.ico
UninstallDisplayIcon={app}\{#MyAppExeName}
UninstallDisplayName={#MyAppName}

; (اختیاری برای ظاهر کاملاً اختصاصی) تصویر عمودی سمت چپ نصاب (164x314 BMP) و لوگوی کوچک بالا (55x58 BMP)
; پس از آماده کردن این دو فایل در moba_client\assets\ علامت ; ابتدای دو خط زیر را بردارید:
WizardImageFile=moba_client\assets\installer_banner.bmp
WizardSmallImageFile=moba_client\assets\installer_small.bmp

; فشرده‌سازی حداکثری برای کوچک‌ترین حجم فایل Setup.exe
Compression=lzma2/ultra64
SolidCompression=yes
LZMAUseSeparateProcess=yes

; بستن خودکار بازی در صورت باز بودن هنگام نصب مجدد یا حذف
CloseApplications=yes
RestartApplications=no

; مسیر و نام فایل خروجی Setup.exe
OutputDir=dist_installer
OutputBaseFilename=JungleSkirmish_Setup_v{#MyAppVersion}
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Create a &desktop shortcut"; GroupDescription: "Additional shortcuts:"; Flags: checkedonce

[Files]
; ۱. فایل اجرایی نهایی بازی (Release)
Source: "target\release\{#MyAppExeName}"; DestDir: "{app}"; Flags: ignoreversion

; ۲. تمام دارایی‌های بازی (مدل‌ها، شیدرها، صداها، آیکون‌ها) به صورت بازگشتی
Source: "moba_client\assets\*"; DestDir: "{app}\assets"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
; شورتکات Start Menu (تنظیم WorkingDir روی {app} حیاتی است تا پوشه assets دقیق پیدا شود)
Name: "{autoprograms}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; WorkingDir: "{app}"; IconFilename: "{app}\assets\icon.ico"
; شورتکات دسکتاپ
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; WorkingDir: "{app}"; IconFilename: "{app}\assets\icon.ico"; Tasks: desktopicon

[Run]
; گزینه اجرای مستقیم بازی پس از پایان نصب
Filename: "{app}\{#MyAppExeName}"; WorkingDir: "{app}"; Description: "Launch {#MyAppName}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
; پاک‌سازی کامل فایل‌های موقت آپدیتر خودکار (updater_client.rs) هنگام Uninstall
Type: files; Name: "{app}\moba_client.exe.old"
Type: files; Name: "{app}\client_build.json"
Type: filesandordirs; Name: "{app}\.update_staging"

[Code]
function NextButtonClick(CurPageID: Integer): Boolean;
var
  DirLower: String;
begin
  Result := True;
  if CurPageID = wpSelectDir then
  begin
    DirLower := LowerCase(WizardDirValue);
    if (Pos(LowerCase(ExpandConstant('{commonpf}')), DirLower) = 1) or
       (Pos(LowerCase(ExpandConstant('{commonpf32}')), DirLower) = 1) or
       (Pos(LowerCase(ExpandConstant('{win}')), DirLower) = 1) then
    begin
      MsgBox(
        'Please do not install inside Program Files or Windows folders so the built-in auto-updater can work without Administrator privileges.' + #13#10 +
        'Choose the default folder or a custom drive (e.g. D:\Games\SimorghMoba).',
        mbError, MB_OK
      );
      Result := False;
    end;
  end;
end;