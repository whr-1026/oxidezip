param(
    [switch]$Uninstall,
    [string]$GuiExePath = ""
)

$ErrorActionPreference = 'Stop'

$basePaths = @(
    'HKCU:\Software\Classes\*\shell\OxideZipOpen',
    'HKCU:\Software\Classes\Directory\shell\OxideZipCompress',
    'HKCU:\Software\Classes\*\shell\OxideZipCompress'
)

if ($Uninstall) {
    foreach ($p in $basePaths) {
        if (Test-Path $p) {
            Remove-Item -Path $p -Recurse -Force
            Write-Host "Removed: $p"
        }
    }
    Write-Host "OxideZip Explorer context menu removed."
    exit 0
}

if ([string]::IsNullOrWhiteSpace($GuiExePath)) {
    $scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
    $candidates = @(
        (Join-Path $scriptDir '..\oxidezip-gui.exe'),
        (Join-Path $scriptDir '..\target\release\oxidezip-gui.exe')
    )
    foreach ($c in $candidates) {
        if (Test-Path $c) {
            $GuiExePath = (Resolve-Path $c).Path
            break
        }
    }
}

if (-not (Test-Path $GuiExePath)) {
    throw "Could not find oxidezip-gui.exe. Pass -GuiExePath <full path>."
}

$openKey = 'HKCU:\Software\Classes\*\shell\OxideZipOpen'
New-Item -Path "$openKey\command" -Force | Out-Null
Set-ItemProperty -Path $openKey -Name '(Default)' -Value 'Open with OxideZip'
Set-ItemProperty -Path $openKey -Name 'Icon' -Value "`"$GuiExePath`",0"
Set-ItemProperty -Path "$openKey\command" -Name '(Default)' -Value "`"$GuiExePath`" `"%1`""

$dirKey = 'HKCU:\Software\Classes\Directory\shell\OxideZipCompress'
New-Item -Path "$dirKey\command" -Force | Out-Null
Set-ItemProperty -Path $dirKey -Name '(Default)' -Value 'Compress with OxideZip'
Set-ItemProperty -Path $dirKey -Name 'Icon' -Value "`"$GuiExePath`",0"
Set-ItemProperty -Path "$dirKey\command" -Name '(Default)' -Value "`"$GuiExePath`" `"%1`""

Write-Host "Installed HKCU Explorer context menu pointing to: $GuiExePath"
Write-Host "Run again with -Uninstall to remove."
