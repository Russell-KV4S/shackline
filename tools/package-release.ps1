# Makes the Windows download: a zip of the built app, without ETSI's codec (each
# user's computer builds that; see SHACKLINE-CODEC-STUDY.md). It publishes nothing.
param([string]$KeyFile = (Join-Path $HOME '.shackline\signing\release.key'))
$ErrorActionPreference = 'Stop'

$project = (Get-Item (Split-Path $PSScriptRoot -Parent)).FullName
# The version is the engine's, which is what the app compares releases with.
$Version = [regex]::Match((Get-Content (Join-Path $project 'engine\Cargo.toml') -Raw), '(?m)^version = "([\d.]+)"').Groups[1].Value
if (-not $Version) { throw 'the version was not found in engine\Cargo.toml' }
foreach ($toml in 'core\Cargo.toml', 'codec\Cargo.toml', 'updater\Cargo.toml', 'cli\Cargo.toml') {
    $v = [regex]::Match((Get-Content (Join-Path $project $toml) -Raw), '(?m)^version = "([\d.]+)"').Groups[1].Value
    if ($v -ne $Version) { throw "version mismatch in ${toml}: $v != $Version" }
}
$pubspec = [regex]::Match((Get-Content (Join-Path $project 'app\pubspec.yaml') -Raw), '(?m)^version:\s*([\d.]+)').Groups[1].Value
if ($pubspec -ne $Version) { throw "version mismatch in app\pubspec.yaml: $pubspec != $Version" }
# Without the signature, copies already out will not take the update.
if (-not (Test-Path $KeyFile)) { throw "the signing key is not at $KeyFile" }
# Built apart from the everyday build, so that an open Shackline is not in the way.
$work = Join-Path $HOME '.shackline\release-build'
$releaseBuild = Join-Path $work 'build'
if (Test-Path $releaseBuild) { Remove-Item $releaseBuild -Recurse -Force }
# Flutter's cache must go with it, or it believes build\native_assets is still there.
$dartTool = Join-Path $work '.dart_tool'
if (Test-Path $dartTool) { Remove-Item $dartTool -Recurse -Force }
$program = Join-Path $work 'build\windows\x64\runner\Release'
$out = Join-Path $HOME '.shackline\release'
$name = "Shackline-$Version-windows-x64"
$stage = Join-Path $out $name
$zip = "$stage.zip"

# Keep the folders of the person building out of what is handed to others.
# (This form of the flags allows spaces in the folder names, and both drive-letter cases.)
$homeFull = (Get-Item $HOME).FullName
$projectLower = $project.Substring(0, 1).ToLower() + $project.Substring(1)
$homeLower = $homeFull.Substring(0, 1).ToLower() + $homeFull.Substring(1)
$before = $env:CARGO_ENCODED_RUSTFLAGS
$env:CARGO_ENCODED_RUSTFLAGS = (
    "--remap-path-prefix=$project=shackline",
    "--remap-path-prefix=$projectLower=shackline",
    "--remap-path-prefix=$homeFull=home",
    "--remap-path-prefix=$homeLower=home"
) -join [char]0x1f
try {
    & (Join-Path $PSScriptRoot 'build-app.ps1') -Work $work
    Push-Location $project
    try {
        cargo build --release -p shackline-updater
        if ($LASTEXITCODE -ne 0) { throw 'building the updater failed' }
        $target = (cargo metadata --format-version 1 --no-deps | ConvertFrom-Json).target_directory
        if ($LASTEXITCODE -ne 0 -or -not $target) { throw 'reading cargo metadata failed' }
    } finally { Pop-Location }
} finally { $env:CARGO_ENCODED_RUSTFLAGS = $before }

if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
New-Item -ItemType Directory -Force $stage | Out-Null
Copy-Item (Join-Path $program 'shackline_app.exe'), (Join-Path $program 'shackline_engine.dll'), (Join-Path $program 'flutter_windows.dll') $stage
Copy-Item (Join-Path $program 'data') $stage -Recurse
Copy-Item (Join-Path $target 'release\shackline_update.exe') $stage

# The Visual C++ runtime, which a computer without developer tools may lack.
$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
if (-not (Test-Path $vswhere)) { throw "vswhere.exe not found at $vswhere" }
$studio = & $vswhere -latest -products * -property installationPath
if (-not $studio) { throw 'Visual Studio installation was not found' }
$runtime = Get-ChildItem (Join-Path $studio 'VC\Redist\MSVC\*\x64\Microsoft.VC*.CRT') -Directory |
    Sort-Object { [version](Split-Path (Split-Path (Split-Path $_.FullName -Parent) -Parent) -Leaf) } |
    Select-Object -Last 1
if (-not $runtime) { throw 'the Visual C++ runtime to include was not found' }
foreach ($dll in 'msvcp140.dll', 'vcruntime140.dll', 'vcruntime140_1.dll') { Copy-Item (Join-Path $runtime.FullName $dll) $stage }

Copy-Item (Join-Path $project 'LICENSE') (Join-Path $stage 'LICENSE.txt')
Copy-Item (Join-Path $PSScriptRoot 'release-readme.txt') (Join-Path $stage 'READ-ME-FIRST.txt')

# The licences of the Rust libraries inside the engine. Flutter's own list is in data.
Push-Location $project
try {
    $meta = cargo metadata --format-version 1 --filter-platform x86_64-pc-windows-msvc | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0 -or -not $meta) { throw 'reading cargo dependency metadata failed' }
} finally { Pop-Location }
$notices = [Collections.Generic.List[string]]::new()
$notices.Add("Rust libraries used by Shackline's engine, with their licences.`r`n")
foreach ($p in $meta.packages | Where-Object { $_.source } | Sort-Object name, version) {
    $notices.Add("`r`n" + ('=' * 70) + "`r`n$($p.name) $($p.version): $($p.license)`r`n$($p.repository)`r`n")
    $texts = Get-ChildItem (Split-Path $p.manifest_path -Parent) -File | Where-Object { $_.Name -match '^(LICEN[SC]E|COPYING|NOTICE)' }
    foreach ($t in $texts) { $notices.Add("`r`n--- $($t.Name)`r`n" + (Get-Content $t.FullName -Raw)) }
}
Set-Content (Join-Path $stage 'THIRD-PARTY-LICENSES.txt') ($notices -join '') -Encoding utf8

# Nothing of ETSI's, debug symbols, or build tools may be inside.
# (data\app.so is Flutter's compiled program, and belongs.)
$appSo = Join-Path $stage 'data\app.so'
$wrong = Get-ChildItem $stage -Recurse -File | Where-Object { $_.Name -match 'etsi|shackline_codec|tcc|\.(c|h|tab|zip|so|dylib|pdb)$' -and $_.FullName -ne $appSo }
if ($wrong) { throw "these must not be in a release: $($wrong.FullName -join ', ')" }

if (Test-Path $zip) { Remove-Item $zip -Force }
Compress-Archive -Path $stage -DestinationPath $zip
$sha = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLower()
& (Join-Path $target 'release\shackline_sign.exe') sign $KeyFile $Version $sha "$zip.sig"
if ($LASTEXITCODE -ne 0) { throw 'signing failed' }
"Release: $zip"
"Signature: $zip.sig"
"SHA-256: $sha"
