param(
    [string]$GameData = (Join-Path (Split-Path -Parent $PSScriptRoot) 'data\master'),
    [string]$Output = (Join-Path (Split-Path -Parent $PSScriptRoot) 'target\android-out'),
    [string]$TargetDir = $env:CARGO_TARGET_DIR,
    [switch]$Emulator
)

$ErrorActionPreference = 'Stop'
$env:CARGO_BUILD_JOBS = '2'
$env:CARGO_INCREMENTAL = '0'
if (!$TargetDir) { $TargetDir = (Join-Path (Split-Path -Parent $PSScriptRoot) 'target') }
$env:CARGO_TARGET_DIR = [IO.Path]::GetFullPath($TargetDir)
$env:TEMP = Join-Path $env:CARGO_TARGET_DIR 'pack-tmp'
$env:TMP = $env:TEMP
$env:ANDROID_HOME = (Join-Path $env:LOCALAPPDATA 'Android\Sdk')
$env:ANDROID_USER_HOME = Join-Path $env:USERPROFILE '.android-blayt'
if (!$env:JAVA_HOME) {
    $jbr = Get-ChildItem 'C:\Program Files\Android\Android Studio\jbr', 'C:\Program Files\Java\jdk*', 'C:\Program Files\Eclipse Adoptium\jdk*' -ErrorAction SilentlyContinue |
        Select-Object -First 1 -ExpandProperty FullName
    if ($jbr) { $env:JAVA_HOME = $jbr } else { throw 'JAVA_HOME' }
}
$bin = Join-Path $env:ANDROID_HOME 'ndk\27.2.12479018\toolchains\llvm\prebuilt\windows-x86_64\bin'
$gradle = Get-ChildItem (Join-Path $env:USERPROFILE '.gradle\wrapper\dists\gradle-9.6.1-bin\*\gradle-9.6.1\bin\gradle.bat') |
    Select-Object -First 1 -ExpandProperty FullName
if (!$gradle) { throw 'Gradle 9.6.1' }
$null = New-Item -ItemType Directory -Force -Path $env:TEMP,$env:ANDROID_USER_HOME
$GameData = (Resolve-Path -LiteralPath $GameData).Path
$Output = [IO.Path]::GetFullPath($Output)

Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    foreach ($entry in @(
        @{ Triple = 'aarch64-linux-android'; Abi = 'arm64-v8a' },
        @{ Triple = 'x86_64-linux-android'; Abi = 'x86_64'; Optional = $true }
    )) {
        if ($entry.Optional -and -not $Emulator) { continue }
        $triple = $entry.Triple
        $key = $triple.Replace('-', '_')
        $linker = Join-Path $bin "$($triple)26-clang.cmd"
        Set-Item "Env:CARGO_TARGET_$($key.ToUpperInvariant())_LINKER" $linker
        Set-Item "Env:CC_$key" $linker
        Set-Item "Env:AR_$key" (Join-Path $bin 'llvm-ar.exe')
        & cargo +stable-x86_64-pc-windows-gnu rustc --release -p blayt-server --bin blayt-server --target $triple --offline -- -C 'link-arg=-Wl,-z,max-page-size=16384'
        if ($LASTEXITCODE -ne 0) { throw "blayt-server build $triple ($LASTEXITCODE)" }
        & cargo +stable-x86_64-pc-windows-gnu rustc --release -p blayt-android --target $triple --offline -- -C 'link-arg=-Wl,-z,max-page-size=16384'
        if ($LASTEXITCODE -ne 0) { throw "blayt-android build $triple ($LASTEXITCODE)" }
        $release = Join-Path $env:CARGO_TARGET_DIR "$triple\release"
        $libs = Join-Path $PSScriptRoot "app\src\main\jniLibs\$($entry.Abi)"
        $null = New-Item -ItemType Directory -Force -Path $libs
        Copy-Item -LiteralPath (Join-Path $release 'blayt-server') -Destination (Join-Path $libs 'libblayt_server.so') -Force
        Copy-Item -LiteralPath (Join-Path $release 'libblayt_android.so') -Destination $libs -Force
    }
} finally {
    Pop-Location
}

Add-Type -AssemblyName System.IO.Compression.FileSystem
$assets = Join-Path $PSScriptRoot 'app\src\main\assets'
$null = New-Item -ItemType Directory -Force -Path $assets
$zip = Join-Path $assets 'gamedata.zip'
$staged = Join-Path $env:CARGO_TARGET_DIR "blayt-gamedata-$PID.zip"
try {
    [IO.Compression.ZipFile]::CreateFromDirectory($GameData, $staged, [IO.Compression.CompressionLevel]::Optimal, $false)
    $version = (Get-FileHash -LiteralPath $staged -Algorithm SHA256).Hash.Substring(0, 16).ToLowerInvariant()
    [IO.File]::Copy($staged, $zip, $true)
    Set-Content -LiteralPath (Join-Path $assets 'gamedata.version') -Value $version -Encoding ascii
    $commit = (& git -C (Split-Path -Parent (Split-Path -Parent $GameData)) rev-parse HEAD 2>$null)
    if ($LASTEXITCODE -eq 0 -and $commit -match '^[0-9a-f]{40}$') {
        Set-Content -LiteralPath (Join-Path $assets 'gamedata.commit') -Value $commit -Encoding ascii -NoNewline
    } elseif (Test-Path -LiteralPath (Join-Path $assets 'gamedata.commit')) {
        Remove-Item -LiteralPath (Join-Path $assets 'gamedata.commit')
    }
} finally {
    if (Test-Path -LiteralPath $staged) { Remove-Item -LiteralPath $staged }
}

$emulatorArgument = if ($Emulator) { '-Pemulator' } else { '-Pnoemulator' }
& $gradle -p $PSScriptRoot --no-daemon --max-workers=2 $emulatorArgument :app:assembleDebug
if ($LASTEXITCODE -ne 0) { throw "assembleDebug ($LASTEXITCODE)" }
$null = New-Item -ItemType Directory -Force -Path $Output
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'app\build\outputs\apk\debug\app-debug.apk') -Destination (Join-Path $Output 'blayt.apk') -Force
