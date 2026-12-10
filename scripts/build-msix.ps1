<#
.SYNOPSIS
  Builds the Microsoft Store version of MaTools: an x64 MSIX package.

.DESCRIPTION
  Builds the desktop app and the MaTools Service, adds iperf3 (the same pinned
  build as the setup program) and the tile pictures, fills in the version in
  packaging/msix/AppxManifest.xml and packs it all into
  target\msix\MaTools_<version>_x64.msix.

  The package goes to Partner Center unsigned: the Store signs it. To install
  it on this PC first, add -TestSign: the package is then signed with a test
  certificate made here for the Store publisher name. Windows only installs it
  once that certificate is trusted (see scripts/test-msix.ps1).

.EXAMPLE
  scripts/build-msix.ps1
  scripts/build-msix.ps1 -TestSign
#>
param(
  [switch] $TestSign
)
$ErrorActionPreference = 'Stop'

$root = Split-Path $PSScriptRoot -Parent
$out = Join-Path $root 'target\msix'
$layout = Join-Path $out 'MaTools'
$manifest = Join-Path $root 'packaging\msix\AppxManifest.xml'

function Invoke-Checked([scriptblock] $Command, [string] $What) {
  # cargo and npm report progress on stderr; Windows PowerShell would stop on it.
  $ErrorActionPreference = 'Continue'
  & $Command
  if ($LASTEXITCODE -ne 0) { throw "$What failed (exit code $LASTEXITCODE)" }
}

function Get-SdkTool([string] $Name) {
  $tool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\$Name" -ErrorAction SilentlyContinue |
    Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1
  if (-not $tool) { throw "$Name is not installed: install the Windows SDK." }
  $tool.FullName
}

# The Store wants four numbers with the last one 0: 0.2.10 becomes 0.2.10.0.
$version = (Select-String -Path (Join-Path $root 'Cargo.toml') -Pattern '^version = "(.+)"' |
    Select-Object -First 1).Matches[0].Groups[1].Value
$packageVersion = "$version.0"

Push-Location $root
try {
  Invoke-Checked { cargo build -p matools-service --release } 'Building the service'
  Push-Location (Join-Path $root 'app')
  try {
    Invoke-Checked { npm run tauri -- build --no-bundle } 'Building the desktop app'
  } finally {
    Pop-Location
  }

  if (Test-Path $layout) { Remove-Item $layout -Recurse -Force }
  New-Item -ItemType Directory -Force (Join-Path $layout 'Assets'), (Join-Path $layout 'iperf3') | Out-Null
  Copy-Item (Join-Path $root 'target\release\matools.exe'), (Join-Path $root 'target\release\matools-service.exe') $layout
  Copy-Item (Join-Path $root 'LICENSE') $layout

  # The same iperf3 as the setup program (ci.yml), pinned by version and checksum.
  $zip = Join-Path ([IO.Path]::GetTempPath()) 'matools-iperf3.zip'
  $unpacked = Join-Path ([IO.Path]::GetTempPath()) 'matools-iperf3'
  Invoke-WebRequest 'https://github.com/ar51an/iperf3-win-builds/releases/download/3.22.1/iperf-3.22.1-win64.zip' -OutFile $zip
  $expected = 'E6E4121D5BFF91D13A07DC84C7CADF222CCA93A5ADCEC3DF21A03CA384604962'
  if ((Get-FileHash $zip -Algorithm SHA256).Hash -ne $expected) { throw 'The iperf3 download does not match its checksum' }
  if (Test-Path $unpacked) { Remove-Item $unpacked -Recurse -Force }
  Expand-Archive $zip $unpacked
  Get-ChildItem $unpacked -Recurse -File |
    Where-Object { $_.Extension -in '.exe', '.dll' } |
    Copy-Item -Destination (Join-Path $layout 'iperf3')
  Copy-Item (Join-Path $root 'app\src-tauri\licenses\iperf3\*') (Join-Path $layout 'iperf3')
  Remove-Item $zip, $unpacked -Recurse -Force

  # Tile and Store pictures, drawn from the app icon at the sizes the manifest names.
  Add-Type -AssemblyName System.Drawing
  $icon = [System.Drawing.Image]::FromFile((Join-Path $root 'app\src-tauri\icons\icon.png'))
  try {
    foreach ($asset in @(
        @{ Name = 'StoreLogo.png'; Size = 50 },
        @{ Name = 'Square44x44Logo.png'; Size = 44 },
        @{ Name = 'Square150x150Logo.png'; Size = 150 })) {
      $bitmap = New-Object System.Drawing.Bitmap $asset.Size, $asset.Size
      $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
      $graphics.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
      $graphics.DrawImage($icon, 0, 0, $asset.Size, $asset.Size)
      $graphics.Dispose()
      $bitmap.Save((Join-Path $layout "Assets\$($asset.Name)"), [System.Drawing.Imaging.ImageFormat]::Png)
      $bitmap.Dispose()
    }
  } finally {
    $icon.Dispose()
  }

  $text = [IO.File]::ReadAllText($manifest).Replace('@VERSION@', $packageVersion)
  [IO.File]::WriteAllText((Join-Path $layout 'AppxManifest.xml'), $text)

  $package = Join-Path $out "MaTools_${version}_x64.msix"
  Invoke-Checked { & (Get-SdkTool 'makeappx.exe') pack /o /d $layout /p $package } 'Packing the MSIX'

  if ($TestSign) {
    $publisher = ([xml]$text).Package.Identity.Publisher
    $certificate = Get-ChildItem Cert:\CurrentUser\My |
      Where-Object { $_.Subject -eq $publisher -and $_.FriendlyName -eq 'MaTools MSIX test' -and $_.NotAfter -gt (Get-Date) } |
      Select-Object -First 1
    if (-not $certificate) {
      $certificate = New-SelfSignedCertificate -Type Custom -Subject $publisher -FriendlyName 'MaTools MSIX test' `
        -KeyUsage DigitalSignature -CertStoreLocation Cert:\CurrentUser\My `
        -TextExtension @('2.5.29.37={text}1.3.6.1.5.5.7.3.3', '2.5.29.19={text}')
    }
    Export-Certificate -Cert $certificate -FilePath (Join-Path $out 'MaTools-test.cer') | Out-Null
    Invoke-Checked { & (Get-SdkTool 'signtool.exe') sign /fd SHA256 /sha1 $certificate.Thumbprint $package } 'Test-signing the MSIX'
  }
  Write-Host "MSIX package: $package"
} finally {
  Pop-Location
}
