param(
    [switch]$Uninstall,
    [string]$GuiExePath = ""
)

$ErrorActionPreference = 'Stop'

$extSpecs = [ordered]@{
    '.zip'  = 'ZIP 压缩包'
    '.7z'   = '7Z 压缩包'
    '.rar'  = 'RAR 压缩包'
    '.oxz'  = 'OXZ 压缩包'
    '.tar'  = 'TAR 归档包'
    '.gz'   = 'GZIP 压缩包'
    '.tgz'  = 'TGZ 压缩包'
    '.zst'  = 'Zstandard 压缩包'
    '.tzst' = 'TZST 压缩包'
    '.xz'   = 'XZ 压缩包'
    '.txz'  = 'TXZ 压缩包'
    '.bz2'  = 'BZIP2 压缩包'
    '.tbz2' = 'TBZ2 压缩包'
    '.cbz'  = 'CBZ 漫画包'
    '.whl'  = 'Python Wheel 包'
    '.jar'  = 'JAR 归档包'
    '.001'  = '分卷压缩包'
}

$legacyProgId = 'OxideZip.Archive'
$appKey = 'HKCU:\Software\Classes\Applications\oxidezip-gui.exe'
$appPathsKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\App Paths\oxidezip-gui.exe'
$capKey = 'HKCU:\Software\OxideZip\Capabilities'
$regAppsKey = 'HKCU:\Software\RegisteredApplications'
$ctxDirKey = 'HKCU:\Software\Classes\Directory\shell\OxideZipCompress'
$ctxDirQuickKey = 'HKCU:\Software\Classes\Directory\shell\OxideZipQuickZip'

function Notify-ShellChanged {
    Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class OxideShellNotify {
    [DllImport("shell32.dll")]
    public static extern void SHChangeNotify(int wEventId, uint uFlags, IntPtr dwItem1, IntPtr dwItem2);
}
"@ -ErrorAction SilentlyContinue
    [OxideShellNotify]::SHChangeNotify(0x08000000, 0x3000, [IntPtr]::Zero, [IntPtr]::Zero)
}

function Ensure-RegKey {
    param([string]$LiteralKey)
    if (-not (Test-Path -LiteralPath $LiteralKey)) {
        New-Item -Path $LiteralKey -Force | Out-Null
    }
}

if ($Uninstall) {
    foreach ($k in @($appKey, $appPathsKey, "HKCU:\Software\Classes\$legacyProgId", 'HKCU:\Software\OxideZip', $ctxDirKey, $ctxDirQuickKey)) {
        if (Test-Path -LiteralPath $k) {
            Remove-Item -LiteralPath $k -Recurse -Force
        }
    }
    reg.exe delete 'HKCU\Software\Classes\*\shell\OxideZipOpen' /f 2>$null | Out-Null
    reg.exe delete 'HKCU\Software\Classes\*\shell\OxideZipQuickZip' /f 2>$null | Out-Null
    if (Test-Path -LiteralPath $regAppsKey) {
        Remove-ItemProperty -LiteralPath $regAppsKey -Name 'OxideZip' -ErrorAction SilentlyContinue
    }
    foreach ($ext in $extSpecs.Keys) {
        $pidName = 'OxideZip.' + $ext.TrimStart('.')
        if (Test-Path -LiteralPath "HKCU:\Software\Classes\$pidName") {
            Remove-Item -LiteralPath "HKCU:\Software\Classes\$pidName" -Recurse -Force
        }
        $extKey = "HKCU:\Software\Classes\$ext"
        if (Test-Path -LiteralPath $extKey) {
            $curDef = (Get-ItemProperty -LiteralPath $extKey -Name '(Default)' -ErrorAction SilentlyContinue).'(Default)'
            if ($curDef -and $curDef.StartsWith('OxideZip.', [StringComparison]::OrdinalIgnoreCase)) {
                Remove-ItemProperty -LiteralPath $extKey -Name '(Default)' -ErrorAction SilentlyContinue
            }
        }
        $owp = "$extKey\OpenWithProgids"
        if (Test-Path -LiteralPath $owp) {
            Remove-ItemProperty -LiteralPath $owp -Name $pidName -ErrorAction SilentlyContinue
            Remove-ItemProperty -LiteralPath $owp -Name $legacyProgId -ErrorAction SilentlyContinue
        }
        $sfa = "HKCU:\Software\Classes\SystemFileAssociations\$ext\shell\OxideZipSmartExtract"
        if (Test-Path -LiteralPath $sfa) {
            Remove-Item -LiteralPath $sfa -Recurse -Force
        }
    }
    Notify-ShellChanged
    Write-Host "OxideZip Open-With & Explorer integration removed."
    exit 0
}

$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
if ([string]::IsNullOrWhiteSpace($GuiExePath)) {
    $candidates = @(
        (Join-Path $scriptDir '..\oxidezip-gui.exe'),
        (Join-Path $scriptDir '..\target\release\oxidezip-gui.exe')
    )
    foreach ($c in $candidates) {
        if (Test-Path -LiteralPath $c) {
            $GuiExePath = (Resolve-Path -LiteralPath $c).Path
            break
        }
    }
}

if (-not (Test-Path -LiteralPath $GuiExePath)) {
    throw "Could not find oxidezip-gui.exe. Pass -GuiExePath <full path>."
}

$exeDir = Split-Path -Parent $GuiExePath
$icoPath = Join-Path $exeDir 'oxidezip.ico'
$iconSpec = if (Test-Path -LiteralPath $icoPath) { "`"$icoPath`",0" } else { "`"$GuiExePath`",0" }
$openCmd = "`"$GuiExePath`" `"%1`""
$smartExtCmd = "`"$GuiExePath`" --smart-extract `"%1`""
$quickZipCmd = "`"$GuiExePath`" --quick-zip `"%1`""

# 1. Applications\oxidezip-gui.exe & App Paths
Ensure-RegKey "$appKey\DefaultIcon"
Ensure-RegKey "$appKey\shell\open\command"
Ensure-RegKey "$appKey\SupportedTypes"
Set-ItemProperty -LiteralPath $appKey -Name 'FriendlyAppName' -Value 'OxideZip'
Set-ItemProperty -LiteralPath "$appKey\DefaultIcon" -Name '(Default)' -Value $iconSpec
Set-ItemProperty -LiteralPath "$appKey\shell\open" -Name 'FriendlyAppName' -Value 'OxideZip'
Set-ItemProperty -LiteralPath "$appKey\shell\open\command" -Name '(Default)' -Value $openCmd

Ensure-RegKey $appPathsKey
Set-ItemProperty -LiteralPath $appPathsKey -Name '(Default)' -Value $GuiExePath
Set-ItemProperty -LiteralPath $appPathsKey -Name 'Path' -Value $exeDir

# 2. Capabilities + dedicated per-extension ProgIDs
Ensure-RegKey "$capKey\FileAssociations"
Set-ItemProperty -LiteralPath $capKey -Name 'ApplicationName' -Value 'OxideZip'
Set-ItemProperty -LiteralPath $capKey -Name 'ApplicationDescription' -Value '极速多核 Rust 压缩与解压客户端（支持 ZIP、7Z、RAR、OXZ、TAR.ZST 等 13 种格式）'
Set-ItemProperty -LiteralPath $capKey -Name 'ApplicationIcon' -Value $iconSpec

foreach ($kv in $extSpecs.GetEnumerator()) {
    $ext = $kv.Key
    $desc = $kv.Value
    $pidName = 'OxideZip.' + $ext.TrimStart('.')
    $pidKey = "HKCU:\Software\Classes\$pidName"
    Ensure-RegKey "$pidKey\DefaultIcon"
    Ensure-RegKey "$pidKey\shell\open\command"
    Set-ItemProperty -LiteralPath $pidKey -Name '(Default)' -Value $desc
    Set-ItemProperty -LiteralPath "$pidKey\DefaultIcon" -Name '(Default)' -Value $iconSpec
    Set-ItemProperty -LiteralPath "$pidKey\shell\open\command" -Name '(Default)' -Value $openCmd

    Set-ItemProperty -LiteralPath "$appKey\SupportedTypes" -Name $ext -Value '' -Type String

    $extKey = "HKCU:\Software\Classes\$ext"
    Ensure-RegKey $extKey
    Set-ItemProperty -LiteralPath $extKey -Name '(Default)' -Value $pidName -Type String

    $owp = "$extKey\OpenWithProgids"
    Ensure-RegKey $owp
    Remove-ItemProperty -LiteralPath $owp -Name $legacyProgId -ErrorAction SilentlyContinue
    Set-ItemProperty -LiteralPath $owp -Name $pidName -Value '' -Type String
    Set-ItemProperty -LiteralPath "$capKey\FileAssociations" -Name $ext -Value $pidName -Type String

    $sfa = "HKCU:\Software\Classes\SystemFileAssociations\$ext\shell\OxideZipSmartExtract"
    Ensure-RegKey "$sfa\command"
    Set-ItemProperty -LiteralPath $sfa -Name '(Default)' -Value 'OxideZip 智能解压到此处'
    Set-ItemProperty -LiteralPath $sfa -Name 'Icon' -Value $iconSpec
    Set-ItemProperty -LiteralPath "$sfa\command" -Name '(Default)' -Value $smartExtCmd
}

if (Test-Path -LiteralPath "HKCU:\Software\Classes\$legacyProgId") {
    Remove-Item -LiteralPath "HKCU:\Software\Classes\$legacyProgId" -Recurse -Force
}

Ensure-RegKey $regAppsKey
Set-ItemProperty -LiteralPath $regAppsKey -Name 'OxideZip' -Value 'Software\OxideZip\Capabilities' -Type String

# 3. Explorer right-click menu via reg.exe
$regIcon = "\`"$icoPath\`",0"
if (-not (Test-Path -LiteralPath $icoPath)) { $regIcon = "\`"$GuiExePath\`",0" }
$regOpenCmd = "\`"$GuiExePath\`" \`"%1\`""
$regQuickZipCmd = "\`"$GuiExePath\`" --quick-zip \`"%1\`""

reg.exe add 'HKCU\Software\Classes\*\shell\OxideZipOpen' /ve /d '使用 OxideZip 打开' /f | Out-Null
reg.exe add 'HKCU\Software\Classes\*\shell\OxideZipOpen' /v 'Icon' /d $regIcon /f | Out-Null
reg.exe add 'HKCU\Software\Classes\*\shell\OxideZipOpen\command' /ve /d $regOpenCmd /f | Out-Null

reg.exe add 'HKCU\Software\Classes\*\shell\OxideZipQuickZip' /ve /d 'OxideZip 快速压缩为 .zip' /f | Out-Null
reg.exe add 'HKCU\Software\Classes\*\shell\OxideZipQuickZip' /v 'Icon' /d $regIcon /f | Out-Null
reg.exe add 'HKCU\Software\Classes\*\shell\OxideZipQuickZip\command' /ve /d $regQuickZipCmd /f | Out-Null

Ensure-RegKey "$ctxDirKey\command"
Set-ItemProperty -LiteralPath $ctxDirKey -Name '(Default)' -Value '使用 OxideZip 压缩...'
Set-ItemProperty -LiteralPath $ctxDirKey -Name 'Icon' -Value $iconSpec
Set-ItemProperty -LiteralPath "$ctxDirKey\command" -Name '(Default)' -Value $openCmd

Ensure-RegKey "$ctxDirQuickKey\command"
Set-ItemProperty -LiteralPath $ctxDirQuickKey -Name '(Default)' -Value 'OxideZip 快速压缩为 .zip'
Set-ItemProperty -LiteralPath $ctxDirQuickKey -Name 'Icon' -Value $iconSpec
Set-ItemProperty -LiteralPath "$ctxDirQuickKey\command" -Name '(Default)' -Value $quickZipCmd

Notify-ShellChanged
Write-Host "Registered OxideZip v1.3.0 per-extension ProgIDs, Default Apps, and Explorer integration."
Write-Host "  EXE : $GuiExePath"
Write-Host "  ICON: $iconSpec"
