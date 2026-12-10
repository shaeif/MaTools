<#
.SYNOPSIS
  Signs one file with MaTools' Azure Artifact Signing account.

.DESCRIPTION
  Runs signtool with Microsoft's Artifact Signing library, which signs in as
  whoever is signed in to Azure CLI (az login), so no secret is kept on the PC.
  The account, its region and the certificate profile are in signing.json next
  to this script. scripts/build-setup.ps1 -Sign runs this for every file the
  setup program needs signed.

  The first run downloads the library (Microsoft.ArtifactSigning.Client from
  nuget.org, pinned by version and checksum) into %LOCALAPPDATA%\MaTools-build.

  Needs: Azure CLI, signed in with the "Artifact Signing Certificate Profile
  Signer" role on the account; the .NET 10 runtime; the Windows SDK's signtool.

.EXAMPLE
  scripts/sign.ps1 target/release/matools-service.exe
#>
param(
  [Parameter(Mandatory)] [string] $Path
)
$ErrorActionPreference = 'Stop'

$version = '1.0.151'
$expected = '35375A4BC4E1102DA729FC3D8D9925F774C3BAAE6B8B7FF6398D948CA9AB0D8A'
$metadata = Join-Path $PSScriptRoot 'signing.json'

$settings = Get-Content $metadata -Raw | ConvertFrom-Json
if ($settings.Endpoint -match 'REGION' -or $settings.CertificateProfileName -eq 'PROFILE') {
  throw "Fill in the account's region and certificate profile in $metadata first."
}

# Microsoft's signing library, fetched once.
$library = Join-Path $env:LOCALAPPDATA "MaTools-build\artifact-signing\$version"
$dlib = Join-Path $library 'bin\x64\Azure.CodeSigning.Dlib.dll'
if (-not (Test-Path $dlib)) {
  $package = Join-Path ([IO.Path]::GetTempPath()) "artifact-signing-$version.zip"
  Invoke-WebRequest "https://api.nuget.org/v3-flatcontainer/microsoft.artifactsigning.client/$version/microsoft.artifactsigning.client.$version.nupkg" -OutFile $package
  if ((Get-FileHash $package -Algorithm SHA256).Hash -ne $expected) {
    Remove-Item $package
    throw 'The Artifact Signing library download does not match its checksum'
  }
  Expand-Archive $package $library -Force
  Remove-Item $package
}

# The newest x64 signtool in the Windows SDK.
$signtool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\signtool.exe" -ErrorAction SilentlyContinue |
  Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1
if (-not $signtool) { throw 'signtool is not installed: install the Windows SDK.' }

$ErrorActionPreference = 'Continue'  # signtool's stderr is checked by its exit code
& $signtool.FullName sign /v /fd SHA256 /tr 'http://timestamp.acs.microsoft.com' /td SHA256 `
  /d MaTools /du 'https://github.com/shaeif/MaTools' `
  /dlib $dlib /dmdf $metadata $Path
if ($LASTEXITCODE -ne 0) { throw "Signing $Path failed (signtool exit code $LASTEXITCODE)" }
