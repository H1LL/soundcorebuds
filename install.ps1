# Installs (or with -Remove, removes) soundcore Buds next to the other rustyfiles add-ons.
# Settings in %APPDATA%\soundcorebuds are kept either way.
param([switch]$Remove)
$ErrorActionPreference = 'Stop'
$version = '0.1.0'
$root = Join-Path $env:LOCALAPPDATA 'rustyfiles-addons\soundcorebuds'
$exe = Join-Path $root 'current\soundcorebuds.exe'
$shortcut = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\soundcore Buds.lnk'

if (Test-Path $exe) {
    $arg = if ($Remove) { '--uninstall' } else { '--quit' }
    Start-Process $exe $arg -Wait
    Get-Process soundcorebuds -ErrorAction SilentlyContinue | Wait-Process -Timeout 15
}
if ($Remove) {
    $link = Join-Path $root 'current'
    if (Test-Path $link) { [IO.Directory]::Delete($link) }
    if (Test-Path $root) { Remove-Item -LiteralPath $root -Recurse -Force }
    if (Test-Path $shortcut) { Remove-Item -LiteralPath $shortcut }
    'Removed.'
    return
}

$target = Join-Path $root $version
New-Item -ItemType Directory -Force $target | Out-Null
Copy-Item (Join-Path $PSScriptRoot 'dist\soundcorebuds.exe') $target -Force
Copy-Item (Join-Path $PSScriptRoot 'LICENSE') $target -Force
$link = Join-Path $root 'current'
if (Test-Path $link) { [IO.Directory]::Delete($link) }
New-Item -ItemType Junction -Path $link -Target $target | Out-Null
$json = @{ version = $version; exe = 'soundcorebuds.exe' } | ConvertTo-Json
[IO.File]::WriteAllText((Join-Path $root 'installed.json'), $json)

$lnk = (New-Object -ComObject WScript.Shell).CreateShortcut($shortcut)
$lnk.TargetPath = $exe
$lnk.Save()
Start-Process $exe
"Installed: $exe"
