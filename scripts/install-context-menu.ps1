param(
    [switch]$Uninstall,
    [string]$GuiExePath = ""
)

$ErrorActionPreference = 'Stop'

$extensions = @(
    '.zip', '.7z', '.oxz', '.tar', '.gz', '.tgz', '.zst', '.tzst',
    '.xz', '.txz', '.bz2', '.tbz2', '.cbz', '.whl', '.jar', '.001'
)

$progId = 'OxideZip.Archive'
$appKey = 'HKCU:\Software\Classes\Applications\oxidezip-gui.exe'
$progIdKey = "HKCU:\Software\Classes\$progId"
$capKey = 'HKCU:\Software\OxideZip\Capabilities'
$regAppsKey = 'HKCU:\Software\RegisteredApplications'
$ctxOpenKey = 'HKCU:\Software\Classes\*\shell\OxideZipOpen'
$ctxDirKey = 'HKCU:\Software\Classes\Directory\shell\OxideZipCompress'

function Notify-ShellChanged {
    Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class OxideShellNotify {
    [DllImport("shell32.dll")]
    public static extern void SHChangeNotify(int wEventId, uint uFlags, IntPtr dwItem1, IntPtr dwItem2);
}
"@ -ErrorAction SilentlyContinue
    [OxideShellNotify]::SHChangeNotify(0x08000000, 0x2000, [IntPtr]::Zero, [IntPtr]::Zero)
}

function Ensure-RegKey {
    param([string]$LiteralKey)
    if (-not (Test-Path -LiteralPath $LiteralKey)) {
        New-Item -Path $LiteralKey -Force | Out-Null
    }
}

if ($Uninstall) {
    foreach ($k in @($appKey, $progIdKey, 'HKCU:\Software\OxideZip', $ctxDirKey)) {
        if (Test-Path -LiteralPath $k) {
            Remove-Item -LiteralPath $k -Recurse -Force
            Write-Host "Removed: $k"
        }
    }
    # Use reg.exe for literal `*` path to avoid PowerShell wildcard expansion
    reg.exe delete 'HKCU\Software\Classes\*\shell\OxideZipOpen' /f 2>$null | Out-Null
    if (Test-Path -LiteralPath $regAppsKey) {
        Remove-ItemProperty -LiteralPath $regAppsKey -Name 'OxideZip' -ErrorAction SilentlyContinue
    }
    foreach ($ext in $extensions) {
        $owp = "HKCU:\Software\Classes\$ext\OpenWithProgids"
        if (Test-Path -LiteralPath $owp) {
            Remove-ItemProperty -LiteralPath $owp -Name $progId -ErrorAction SilentlyContinue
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

# 1. Applications\oxidezip-gui.exe (enables Windows right-click "打开方式")
Ensure-RegKey "$appKey\DefaultIcon"
Ensure-RegKey "$appKey\shell\open\command"
Ensure-RegKey "$appKey\SupportedTypes"
Set-ItemProperty -LiteralPath $appKey -Name 'FriendlyAppName' -Value 'OxideZip'
Set-ItemProperty -LiteralPath "$appKey\DefaultIcon" -Name '(Default)' -Value $iconSpec
Set-ItemProperty -LiteralPath "$appKey\shell\open" -Name 'FriendlyAppName' -Value 'OxideZip'
Set-ItemProperty -LiteralPath "$appKey\shell\open\command" -Name '(Default)' -Value $openCmd
foreach ($ext in $extensions) {
    Set-ItemProperty -LiteralPath "$appKey\SupportedTypes" -Name $ext -Value '' -Type String
}

# 2. ProgID OxideZip.Archive
Ensure-RegKey "$progIdKey\DefaultIcon"
Ensure-RegKey "$progIdKey\shell\open\command"
Set-ItemProperty -LiteralPath $progIdKey -Name '(Default)' -Value 'OxideZip 压缩包'
Set-ItemProperty -LiteralPath "$progIdKey\DefaultIcon" -Name '(Default)' -Value $iconSpec
Set-ItemProperty -LiteralPath "$progIdKey\shell\open\command" -Name '(Default)' -Value $openCmd

# 3. OpenWithProgids + Default Apps Capabilities
Ensure-RegKey "$capKey\FileAssociations"
Set-ItemProperty -LiteralPath $capKey -Name 'ApplicationName' -Value 'OxideZip'
Set-ItemProperty -LiteralPath $capKey -Name 'ApplicationDescription' -Value '轻量级 Rust 压缩与解压客户端（支持 ZIP、7Z、OXZ、TAR.ZST 等 12 种格式）'
foreach ($ext in $extensions) {
    $owp = "HKCU:\Software\Classes\$ext\OpenWithProgids"
    Ensure-RegKey $owp
    Set-ItemProperty -LiteralPath $owp -Name $progId -Value '' -Type String
    Set-ItemProperty -LiteralPath "$capKey\FileAssociations" -Name $ext -Value $progId -Type String
}
Ensure-RegKey $regAppsKey
Set-ItemProperty -LiteralPath $regAppsKey -Name 'OxideZip' -Value 'Software\OxideZip\Capabilities' -Type String

# 4. Explorer right-click menu via reg.exe (avoids PowerShell `*` wildcard expansion!)
# Use explicit escaped double quotes so paths containing spaces work reliably.
$regIcon = "\`"$icoPath\`",0"
if (-not (Test-Path -LiteralPath $icoPath)) { $regIcon = "\`"$GuiExePath\`",0" }
$regOpenCmd = "\`"$GuiExePath\`" \`"%1\`""
reg.exe add 'HKCU\Software\Classes\*\shell\OxideZipOpen' /ve /d '使用 OxideZip 打开' /f | Out-Null
reg.exe add 'HKCU\Software\Classes\*\shell\OxideZipOpen' /v 'Icon' /d $regIcon /f | Out-Null
reg.exe add 'HKCU\Software\Classes\*\shell\OxideZipOpen\command' /ve /d $regOpenCmd /f | Out-Null

Ensure-RegKey "$ctxDirKey\command"
Set-ItemProperty -LiteralPath $ctxDirKey -Name '(Default)' -Value '使用 OxideZip 压缩'
Set-ItemProperty -LiteralPath $ctxDirKey -Name 'Icon' -Value $iconSpec
Set-ItemProperty -LiteralPath "$ctxDirKey\command" -Name '(Default)' -Value $openCmd

Notify-ShellChanged

Write-Host "Registered OxideZip for Windows '打开方式', Default Apps, and Explorer menu."
Write-Host "  EXE : $GuiExePath"
Write-Host "  ICON: $iconSpec"
Write-Host "  EXTS: $($extensions -join ', ')"
Write-Host "Run with -Uninstall to remove."
