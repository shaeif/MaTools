# Builds the signed setup program and latest.json, the files of a GitHub
# release, on this PC (the release workflow does the same on GitHub).
#
#   .\scripts\build-setup.ps1
#
# Needs the update signing key (scripts/setup-update-signing.ps1). Puts in
# target\setup: MaTools_<version>_x64-setup.exe, its .sig and latest.json.
# Attach the setup program and latest.json to the release: installed copies
# read latest.json from the newest release, so one without it stops their
# update notices.

param([string]$Password = '')

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$key = Join-Path $HOME '.tauri\matools-updater.key'
if (-not (Test-Path $key)) { throw "The update signing key is missing: $key" }
$cargo = Join-Path $HOME '.cargo\bin'
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) { $env:Path += ";$cargo" }

# A native program's messages on stderr are not failures; its exit code is.
function Invoke-Native([scriptblock]$Command, [string]$Problem) {
    $ErrorActionPreference = 'Continue'
    & $Command
    if ($LASTEXITCODE -ne 0) { throw $Problem }
}

Push-Location $root
$binaries = 'app\src-tauri\binaries'
$temporary = Join-Path ([IO.Path]::GetTempPath()) "matools-iperf3-$PID"
try {
    $version = ((cargo metadata --no-deps --format-version 1 | ConvertFrom-Json).packages |
        Where-Object name -eq 'matools-app').version

    Invoke-Native { cargo build -p matools-service --release } 'The service did not build.'
    New-Item -ItemType Directory -Force "$binaries\iperf3", $temporary | Out-Null
    Copy-Item target\release\matools-service.exe "$binaries\matools-service-x86_64-pc-windows-msvc.exe"

    # The same pinned build as release.yml and build-msix.ps1.
    $zip = Join-Path $temporary 'iperf3.zip'
    Invoke-WebRequest 'https://github.com/ar51an/iperf3-win-builds/releases/download/3.22.2/iperf-3.22.2-win64.zip' -OutFile $zip -UseBasicParsing
    if ((Get-FileHash $zip -Algorithm SHA256).Hash -ne '9F72D0526CE9C8768A3EC5B3FC2E6ED4EC2A45412C5522A9E267941D429C25AF') {
        throw 'The iperf3 download does not match its checksum'
    }
    Expand-Archive $zip (Join-Path $temporary 'iperf3')
    Get-ChildItem (Join-Path $temporary 'iperf3') -Recurse -File |
        Where-Object { $_.Extension -in '.exe', '.dll' -or $_.Name -like 'LICENSE*' } |
        Copy-Item -Destination "$binaries\iperf3"

    $env:TAURI_SIGNING_PRIVATE_KEY = (Get-Content -Raw $key).Trim()
    $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = $Password
    Push-Location app
    try {
        Invoke-Native {
            npm run tauri -- build --bundles nsis `
                --config src-tauri/tauri.installer.conf.json `
                --config src-tauri/tauri.release.conf.json
        } 'The setup program did not build.'
    } finally {
        Pop-Location
    }

    $out = 'target\setup'
    if (Test-Path $out) { Remove-Item -Recurse -Force $out }
    New-Item -ItemType Directory $out | Out-Null
    $setup = "target\release\bundle\nsis\MaTools_${version}_x64-setup.exe"
    Copy-Item $setup, "$setup.sig" $out
    $json = python .github\scripts\updater_manifest.py --repo shaeif/MaTools --tag "v$version" `
        --notes 'See the release notes on GitHub.' $out
    if ($LASTEXITCODE -ne 0) { throw 'latest.json could not be written.' }
    [IO.File]::WriteAllLines((Join-Path $root "$out\latest.json"), $json)
    Write-Host "Ready in $out"
    Get-FileHash "$out\*-setup.exe" -Algorithm SHA256 | Format-List Hash
} finally {
    Remove-Item Env:\TAURI_SIGNING_PRIVATE_KEY, Env:\TAURI_SIGNING_PRIVATE_KEY_PASSWORD -ErrorAction SilentlyContinue
    if (Test-Path $binaries) { Remove-Item -Recurse -Force $binaries }
    if (Test-Path $temporary) { Remove-Item -Recurse -Force $temporary }
    Pop-Location
}
