# Copies the built browser and the libraries it needs into one folder you can run it from.
#   .\install.ps1                     installs to %LOCALAPPDATA%\Programs\Volo and adds a desktop shortcut
#   .\install.ps1 -To D:\somewhere -NoShortcut
param(
    [string]$To = "$env:LOCALAPPDATA\Programs\Volo",
    [string]$From = "$PSScriptRoot\target\release",
    [switch]$NoShortcut
)
$ErrorActionPreference = "Stop"

$exe = Join-Path $From "browser.exe"
if (-not (Test-Path $exe)) { throw "Build first: $exe is missing." }
if (Get-Process browser -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq (Join-Path $To "browser.exe") }) {
    throw "Close the browser first."
}

New-Item -ItemType Directory -Force $To | Out-Null
# The drive root gives every local user write access, so anyone could replace the program
# that runs as you. Keep only the owner, SYSTEM and Administrators able to write.
& icacls.exe $To /inheritance:r /grant:r "*S-1-5-18:(OI)(CI)F" "*S-1-5-32-544:(OI)(CI)F" "*S-1-5-32-545:(OI)(CI)RX" "$($env:USERNAME):(OI)(CI)F" | Out-Null
if ($LASTEXITCODE -ne 0) { throw "Could not set permissions on $To." }
# Remove the last install's files, so an old DLL or module cannot linger beside the new ones.
Get-ChildItem $To -Force | Remove-Item -Recurse -Force
Copy-Item $exe $To -Force
Copy-Item (Join-Path $From "*.dll") $To -Force
Copy-Item (Join-Path $From "gio-modules") $To -Recurse -Force

if (-not $NoShortcut) {
    $shell = New-Object -ComObject WScript.Shell
    $link = $shell.CreateShortcut((Join-Path ([Environment]::GetFolderPath("Desktop")) "Volo.lnk"))
    $link.TargetPath = Join-Path $To "browser.exe"
    $link.WorkingDirectory = $To
    $link.Save()
}

$size = (Get-ChildItem $To -Recurse -File | Measure-Object Length -Sum).Sum / 1MB
"Installed to $To ({0:N0} MB)" -f $size
