# Fetches ETSI's TETRA speech codec (EN 300 395-2) for building on this computer.
# The code is ETSI's. Do not copy it into this project or share builds; see SHACKLINE-CODEC-STUDY.md.
param(
    [string]$SourceZip,
    [string]$Destination = (Join-Path $HOME ".shackline\etsi-codec")
)
$ErrorActionPreference = "Stop"
$url = "https://www.etsi.org/deliver/etsi_en/300300_300399/30039502/01.03.03_60/en_30039502v010303p0.zip"
$sha = "06FA7611FC92D46A2C0FB173AA3E007DC80A0C3F03B94EB8ED181C9B7E5F3034"
if (-not $SourceZip) {
    $SourceZip = Join-Path ([IO.Path]::GetTempPath()) "en_30039502v010303p0.zip"
    Invoke-WebRequest $url -OutFile $SourceZip
}
if ((Get-FileHash $SourceZip -Algorithm SHA256).Hash -ne $sha) { throw "The archive does not match the expected checksum." }
Add-Type -AssemblyName System.IO.Compression.FileSystem
$archive = [IO.Compression.ZipFile]::OpenRead((Resolve-Path $SourceZip))
try {
    $folder = Join-Path $Destination "C-CODE"
    New-Item -ItemType Directory -Force $folder | Out-Null
    foreach ($entry in $archive.Entries | Where-Object { $_.FullName -like "C-CODE/*" -and $_.Name }) {
        [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, (Join-Path $folder $entry.Name), $true)
    }
} finally { $archive.Dispose() }
"ETSI codec source is in $folder"
