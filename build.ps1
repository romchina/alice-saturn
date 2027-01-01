param(
    [string]$Game = "ayumi-live-256",
    [string]$SdkRoot,
    [switch]$Run
)

$ErrorActionPreference = "Stop"
$ImageName = "segasaturn-rust-toolchain:latest"
$VolumeName = "segasaturn-cargo-cache"
$ProjectRoot = $PSScriptRoot

# Resolve segasaturn-rust SDK root:
#   1) explicit -SdkRoot
#   2) $env:SATURN_SDK_ROOT
#   3) sibling ../segasaturn-rust or ../../segasaturn-rust
$ResolvedSdk = $null
if (-not [string]::IsNullOrWhiteSpace($SdkRoot)) {
    $ResolvedSdk = $SdkRoot
} elseif (-not [string]::IsNullOrWhiteSpace($env:SATURN_SDK_ROOT)) {
    $ResolvedSdk = $env:SATURN_SDK_ROOT
} else {
    $ParentDir = Split-Path -Parent $ProjectRoot
    $GrandParentDir = Split-Path -Parent $ParentDir
    foreach ($cand in @((Join-Path $ParentDir "segasaturn-rust"), (Join-Path $GrandParentDir "segasaturn-rust"))) {
        if (Test-Path (Join-Path $cand "docker\build-saturn.sh")) {
            $ResolvedSdk = $cand
            break
        }
    }
}

if ([string]::IsNullOrWhiteSpace($ResolvedSdk) -or (-not (Test-Path (Join-Path $ResolvedSdk "docker\build-saturn.sh")))) {
    throw (
        "Sega Saturn Rust SDK ('segasaturn-rust') not found.`n" +
        "Clone https://github.com/romchina/segasaturn-rust and either:`n" +
        "  1) pass -SdkRoot <path/to/segasaturn-rust>,`n" +
        "  2) set environment variable SATURN_SDK_ROOT=<path/to/segasaturn-rust>, or`n" +
        "  3) place segasaturn-rust alongside this repository."
    )
}
$ResolvedSdk = (Resolve-Path $ResolvedSdk).Path

$GameDir = Join-Path $ProjectRoot "games\$Game"
$CdStage = Join-Path $GameDir "cd_stage"
$AudioStage = Join-Path $GameDir "audio_stage"
$OutDir = Join-Path $ProjectRoot "out"

if (-not (Test-Path $CdStage)) {
    throw "Staged CD directory not found: $CdStage (see games\$Game\README.md to prepare game assets)."
}
if (-not (Test-Path $OutDir)) {
    New-Item -ItemType Directory -Path $OutDir | Out-Null
}

# Optional native iso2bin2352 accelerator (falls back to Docker Python converter if unavailable)
$Iso2BinExe = Join-Path $ResolvedSdk "tools\iso2bin2352\target\release\iso2bin2352.exe"
$UseNativeBin2352 = $false
if (Test-Path $Iso2BinExe) {
    $UseNativeBin2352 = $true
} elseif ((Get-Command cargo -ErrorAction SilentlyContinue) -and (Test-Path (Join-Path $ResolvedSdk "tools\iso2bin2352\Cargo.toml"))) {
    Write-Host "Building native iso2bin2352 accelerator..." -ForegroundColor Cyan
    cargo build --release --manifest-path (Join-Path $ResolvedSdk "tools\iso2bin2352\Cargo.toml")
    if ($LASTEXITCODE -eq 0 -and (Test-Path $Iso2BinExe)) {
        $UseNativeBin2352 = $true
    }
}

$IsoVolId = ($Game.ToUpper() -replace '[^A-Z0-9_]', '_')
if ($IsoVolId.Length -gt 16) {
    $IsoVolId = $IsoVolId.Substring(0, 16)
}
$SkipBin2352 = if ($UseNativeBin2352) { "1" } else { "0" }

$DockerArgs = @(
    "run", "--rm", "--entrypoint", "bash",
    "-v", "${ProjectRoot}:/workspace",
    "-v", "${ResolvedSdk}:/sdk",
    "-v", "${VolumeName}:/root/.cargo/registry",
    "-e", "WORKSPACE=/workspace",
    "-e", "SDK_DIR=/sdk",
    "-e", "PROJECT_MANIFEST=/workspace/Cargo.toml",
    "-e", "CD_SRC_DIR=/workspace/games/${Game}/cd_stage",
    "-e", "OUT_DIR=/workspace/out",
    "-e", "OUT_PREFIX=${Game}",
    "-e", "ISO_VOLID=${IsoVolId}",
    "-e", "SKIP_BIN2352=${SkipBin2352}",
    "-e", "CARGO_TARGET_DIR=/workspace/target"
)

$HasAudio = (Test-Path $AudioStage) -and (@(Get-ChildItem -Path $AudioStage -Filter "*.wav" -File -ErrorAction SilentlyContinue).Count -gt 0)
if ($HasAudio -and (-not $UseNativeBin2352)) {
    $DockerArgs += @("-e", "AUDIO_DIR=/workspace/games/${Game}/audio_stage")
}

$DockerArgs += @(
    $ImageName,
    "/sdk/docker/build-saturn.sh",
    "alice-saturn"
)

Write-Host "Building alice-saturn for game '$Game' (VOLID=$IsoVolId, SDK=$ResolvedSdk)..." -ForegroundColor Cyan
& docker @DockerArgs
if ($LASTEXITCODE -ne 0) {
    exit $LASTEXITCODE
}

$OutIso = Join-Path $OutDir "${Game}.iso"
$OutBin = Join-Path $OutDir "${Game}.bin"
$OutCue = Join-Path $OutDir "${Game}.cue"

if ($UseNativeBin2352) {
    Write-Host "Converting ${Game}.iso -> MODE1/2352 BIN/CUE with native iso2bin2352..." -ForegroundColor Cyan
    $binArgs = @($OutIso, $OutBin, $OutCue)
    if ($HasAudio) {
        $binArgs += @("--audio-dir", $AudioStage)
    }
    & $Iso2BinExe @binArgs
    if ($LASTEXITCODE -ne 0) {
        exit $LASTEXITCODE
    }
}

if ($Run) {
    Write-Host "Launching Mednafen with $OutCue..." -ForegroundColor Cyan
    & mednafen.exe '-ss.region_autodetect' '0' '-ss.region_default' 'jp' '-ss.cart' 'extram4' '-ss.xscale' '2' '-ss.yscale' '2' $OutCue
}
