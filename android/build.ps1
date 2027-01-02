# Builds the Rust library and the APK. Phone: .\build.ps1   Emulator: .\build.ps1 -Abi x86_64
# Play upload file: .\build.ps1 -Bundle
param([ValidateSet('arm64-v8a', 'x86_64')][string]$Abi = 'arm64-v8a', [switch]$Release, [switch]$Bundle)
$ErrorActionPreference = 'Stop'

$target = @{ 'arm64-v8a' = 'aarch64-linux-android'; 'x86_64' = 'x86_64-linux-android' }[$Abi]
$sdk = "$env:LOCALAPPDATA\Android\Sdk"
$linker = "$sdk\ndk\30.0.16248370\toolchains\llvm\prebuilt\windows-x86_64\bin\${target}26-clang.cmd"
Set-Item "env:CARGO_TARGET_$($target.ToUpper().Replace('-', '_'))_LINKER" $linker
# Tor brings C code (SQLite and the TLS library), which needs the same compiler.
Set-Item "env:CC_$($target.Replace('-', '_'))" $linker
Set-Item "env:AR_$($target.Replace('-', '_'))" "$(Split-Path $linker)\llvm-ar.exe"
# Keep the Rust symbols and a build ID so Play can read crash reports. Gradle strips the copy that ships.
Set-Item "env:CARGO_TARGET_$($target.ToUpper().Replace('-', '_'))_RUSTFLAGS" '-C link-arg=-Wl,--build-id=sha1'
$env:CARGO_PROFILE_RELEASE_STRIP = 'false'
$env:CARGO_PROFILE_RELEASE_DEBUG = 'line-tables-only'

cargo build --release --manifest-path "$PSScriptRoot\..\core\Cargo.toml" --target $target -j 4
if ($LASTEXITCODE) { exit $LASTEXITCODE }

$libs = "$PSScriptRoot\app\src\main\jniLibs"
if (Test-Path $libs) { Remove-Item $libs -Recurse -Force }
New-Item -ItemType Directory -Force "$libs\$Abi" | Out-Null
Copy-Item "$PSScriptRoot\..\core\target\$target\release\libvolo.so" "$libs\$Abi\"

$env:ANDROID_HOME = $sdk
$env:JAVA_HOME = (Get-ChildItem 'C:\Program Files\Eclipse Adoptium', 'C:\Program Files\Java' -Directory -ErrorAction SilentlyContinue |
    Where-Object Name -match '^jdk-?21' | Select-Object -First 1).FullName
& "$PSScriptRoot\gradlew.bat" -p $PSScriptRoot $(if ($Bundle) { 'bundleRelease' } elseif ($Release) { 'assembleRelease' } else { 'assembleDebug' }) "-Pabi=$Abi" --console=plain
exit $LASTEXITCODE
