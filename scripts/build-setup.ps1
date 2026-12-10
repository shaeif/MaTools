<#
.SYNOPSIS
  Builds the x64 setup program on this PC, the way CI does.

.DESCRIPTION
  Builds the MaTools Service, places it and iperf3 where the setup program
  expects them, builds the desktop app and its setup program, then removes
  the placed files again. The setup program ends up in
  target\release\bundle\nsis.

  With -Sign, the service, the desktop app, the uninstaller and the setup
  program are signed with Azure Artifact Signing through scripts/sign.ps1
  (see there for what it needs).

.EXAMPLE
  scripts/build-setup.ps1 -Sign
#>
param(
  [switch] $Sign
)
$ErrorActionPreference = 'Stop'

$root = Split-Path $PSScriptRoot -Parent
$binaries = Join-Path $root 'app\src-tauri\binaries'
$target = 'x86_64-pc-windows-msvc'
$signScript = Join-Path $PSScriptRoot 'sign.ps1'

function Invoke-Checked([scriptblock] $Command, [string] $What) {
  # cargo and npm report progress on stderr; Windows PowerShell would stop on it.
  $ErrorActionPreference = 'Continue'
  & $Command
  if ($LASTEXITCODE -ne 0) { throw "$What failed (exit code $LASTEXITCODE)" }
}

Push-Location $root
try {
  Invoke-Checked { cargo build -p matools-service --release } 'Building the service'
  $service = Join-Path $root 'target\release\matools-service.exe'
  if ($Sign) { & $signScript $service }

  New-Item -ItemType Directory -Force $binaries | Out-Null
  Copy-Item $service (Join-Path $binaries "matools-service-$target.exe")

  # The same iperf3 as in ci.yml, pinned by version and checksum.
  $zip = Join-Path ([IO.Path]::GetTempPath()) 'matools-iperf3.zip'
  $unpacked = Join-Path ([IO.Path]::GetTempPath()) 'matools-iperf3'
  Invoke-WebRequest 'https://github.com/ar51an/iperf3-win-builds/releases/download/3.22.1/iperf-3.22.1-win64.zip' -OutFile $zip
  $expected = 'E6E4121D5BFF91D13A07DC84C7CADF222CCA93A5ADCEC3DF21A03CA384604962'
  if ((Get-FileHash $zip -Algorithm SHA256).Hash -ne $expected) { throw 'The iperf3 download does not match its checksum' }
  if (Test-Path $unpacked) { Remove-Item $unpacked -Recurse -Force }
  Expand-Archive $zip $unpacked
  New-Item -ItemType Directory -Force (Join-Path $binaries 'iperf3') | Out-Null
  Get-ChildItem $unpacked -Recurse -File |
    Where-Object { $_.Extension -in '.exe', '.dll' -or $_.Name -like 'LICENSE*' } |
    Copy-Item -Destination (Join-Path $binaries 'iperf3')
  Remove-Item $zip, $unpacked -Recurse -Force

  $configs = @('--config', 'src-tauri/tauri.installer.conf.json')
  if ($Sign) {
    # Tauri runs this for the desktop app, the uninstaller and the setup program.
    $signing = Join-Path ([IO.Path]::GetTempPath()) 'matools-signing.conf.json'
    @{ bundle = @{ windows = @{ signCommand = @{
            cmd  = 'powershell'
            args = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $signScript, '%1')
          } } } } | ConvertTo-Json -Depth 6 | Set-Content -Encoding utf8 $signing
    $configs += @('--config', $signing)
  }

  Push-Location (Join-Path $root 'app')
  try {
    Invoke-Checked { npm run tauri -- build --bundles nsis @configs } 'Building the setup program'
  } finally {
    Pop-Location
  }

  $setup = Get-ChildItem (Join-Path $root 'target\release\bundle\nsis\*-setup.exe') |
    Sort-Object LastWriteTime | Select-Object -Last 1
  Write-Host "Setup program: $($setup.FullName)"
  if ($Sign) {
    foreach ($file in $setup.FullName, (Join-Path $root 'target\release\matools.exe'), $service) {
      $signature = Get-AuthenticodeSignature $file
      if ($signature.Status -ne 'Valid') { throw "$file is not signed: $($signature.StatusMessage)" }
      Write-Host "Signed: $file ($($signature.SignerCertificate.Subject))"
    }
  }
} finally {
  if (Test-Path $binaries) { Remove-Item $binaries -Recurse -Force }
  Pop-Location
}
