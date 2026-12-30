# Sets up the update signing key, once: installed copies of MaTools only
# install updates signed with it.
#
#   .\scripts\setup-update-signing.ps1
#
# 1. Makes the key with Tauri's signer (it asks for a password) and keeps it
#    in your profile, outside the repository: back it up somewhere safe. A
#    lost key means installed copies can't be updated by a new release.
# 2. Gives the release workflow (.github/workflows/release.yml) the key and
#    its password as repository secrets, and the public half as a
#    repository variable. Needs the GitHub CLI, signed in (gh auth login).
#    Only needed when GitHub builds the releases: scripts/build-setup.ps1
#    uses the key in your profile.
#
# The public half belongs in app/src-tauri/tauri.release.conf.json. A new key
# there cuts off every copy installed with the old one.
#
# Then publish a version by pushing a tag that matches Cargo.toml's version:
#   git tag v0.1.0; git push origin v0.1.0

$ErrorActionPreference = 'Stop'
$repo = 'shaeif/MaTools'
$key = Join-Path $HOME '.tauri\matools-updater.key'

if (Test-Path $key) {
    Write-Host "Using the existing key $key"
} else {
    New-Item -ItemType Directory -Force (Split-Path $key) | Out-Null
    Push-Location (Join-Path $PSScriptRoot '..\app')
    try {
        npx tauri signer generate --write-keys $key
        if ($LASTEXITCODE -ne 0) { throw 'The key could not be made.' }
    } finally {
        Pop-Location
    }
}

$password = Read-Host 'The key''s password (as typed when it was made)' -AsSecureString
$plain = [Runtime.InteropServices.Marshal]::PtrToStringAuto(
    [Runtime.InteropServices.Marshal]::SecureStringToBSTR($password))

Get-Content -Raw $key | gh secret set TAURI_SIGNING_PRIVATE_KEY --repo $repo
if ($plain) { $plain | gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD --repo $repo }
$public = (Get-Content -Raw "$key.pub").Trim()
gh variable set TAURI_UPDATER_PUBKEY --repo $repo --body $public
Write-Host 'Public half:' $public

Write-Host 'Done. Back up' $key 'and its password.'
