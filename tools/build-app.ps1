# Builds the Windows app outside this project (and so outside OneDrive), in
# .shackline\app-build in your user folder. ETSI's codec is not part of the build;
# the app sets it up on the computer it runs on.
#   -Run    start the app when it is built
#   -Work   build somewhere else
param([switch]$Run, [string]$Work = (Join-Path $HOME '.shackline\app-build'))
$ErrorActionPreference = 'Stop'

$project = Split-Path $PSScriptRoot -Parent

function Invoke-Step([string]$what, [scriptblock]$command) {
    Write-Host "== $what"
    & $command
    if ($LASTEXITCODE -ne 0) { throw "$what failed" }
}

Push-Location $project
try {
    Invoke-Step 'engine' { cargo build --release -p shackline-engine }
    $target = (cargo metadata --format-version 1 --no-deps | ConvertFrom-Json).target_directory
    if ($LASTEXITCODE -ne 0 -or -not $target) { throw 'reading cargo metadata failed' }
} finally { Pop-Location }

# Copy the app's sources, keeping what earlier builds left in the work folder.
robocopy (Join-Path $project 'app') $work /MIR /XD build .dart_tool ephemeral .idea /XF .flutter-plugins-dependencies *.iml /NFL /NDL /NJH /NJS /NP | Out-Null
if ($LASTEXITCODE -ge 8) { throw 'copying the app sources failed' }

$program = Join-Path $work 'build\windows\x64\runner\Release'
if (Get-Process shackline_app -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path.StartsWith("$program\", [StringComparison]::OrdinalIgnoreCase) }) {
    throw 'close the Shackline app first'
}

Push-Location $work
try {
    # Fetches any package missing from this account's cache. The build alone does not.
    Invoke-Step 'packages' { flutter pub get --enforce-lockfile }
    Invoke-Step 'app' { flutter build windows --release }
} finally { Pop-Location }

Copy-Item (Join-Path $target 'release\shackline_engine.dll') $program -Force
Write-Host "Built: $program\shackline_app.exe"
if ($Run) { Start-Process "$program\shackline_app.exe" -WorkingDirectory $program }
