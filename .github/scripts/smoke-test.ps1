# Installs a MaTools setup program, checks the installation, runs the smoke
# client against the installed MaTools Service, then uninstalls and checks
# that nothing is left behind. Needs an administrator (GitHub's Windows
# machines are). Stops at the first failure.
#
#   smoke-test.ps1 -Setup <MaTools_..._setup.exe> -SmokeClient <smoke.exe>

param(
    [Parameter(Mandatory)] [string] $Setup,
    [Parameter(Mandatory)] [string] $SmokeClient
)

$ErrorActionPreference = 'Stop'
$ServiceName = 'MaToolsService'
$InstallDir = Join-Path $env:ProgramFiles 'MaTools'
# "MaTools – " with an en dash, built from its code so the file's encoding
# cannot change it.
$RulePrefix = 'MaTools ' + [char]0x2013 + ' '

function Fail([string] $Message) {
    Write-Host "::error::$Message"
    exit 1
}

function Wait-ServiceRunning {
    for ($i = 0; $i -lt 30; $i++) {
        $service = Get-Service -Name $ServiceName -ErrorAction SilentlyContinue
        if ($service -and $service.Status -eq 'Running') { return $service }
        Start-Sleep -Seconds 1
    }
    Fail "the MaTools Service is not running 30 s after installing"
}

Write-Host "== Installing $Setup"
$install = Start-Process -FilePath $Setup -ArgumentList '/S' -Wait -PassThru
if ($install.ExitCode -ne 0) { Fail "setup program exited with $($install.ExitCode)" }

foreach ($file in 'matools.exe', 'matools-service.exe', 'uninstall.exe') {
    if (-not (Test-Path (Join-Path $InstallDir $file))) { Fail "$file is missing from $InstallDir" }
}

$service = Wait-ServiceRunning
if ($service.StartType -ne 'Automatic') { Fail "the MaTools Service starts '$($service.StartType)', expected Automatic" }
$path = (Get-CimInstance Win32_Service -Filter "Name='$ServiceName'").PathName
if ($path -notlike "*$InstallDir\matools-service.exe*") { Fail "the MaTools Service runs '$path'" }
Write-Host "MaTools Service running from $path"

$startMenu = Join-Path $env:ProgramData 'Microsoft\Windows\Start Menu\Programs'
$shortcut = Get-ChildItem -Path $startMenu -Recurse -Filter 'MaTools.lnk' -ErrorAction SilentlyContinue
if (-not $shortcut) { Fail "no MaTools entry in the Start menu ($startMenu)" }
Write-Host "Start menu entry: $($shortcut[0].FullName)"

# The installed service talks only to the MaTools programs in its folder, so
# the smoke client is put in place of matools.exe for a moment.
function Invoke-SmokeAsApp {
    $app = Join-Path $InstallDir 'matools.exe'
    $kept = Join-Path $env:TEMP 'matools.exe.kept'
    Copy-Item $app $kept -Force
    try {
        Copy-Item $SmokeClient $app -Force
        # To the log, not into the return value.
        & $app | Out-Host
        $code = $LASTEXITCODE
    } finally {
        Copy-Item $kept $app -Force
        Remove-Item $kept
    }
    return $code
}

Write-Host "== A program that isn't MaTools is refused"
& $SmokeClient
if ($LASTEXITCODE -eq 0) { Fail "the installed service answered a program that isn't MaTools" }

Write-Host "== Connecting to the installed service as the MaTools app"
if ((Invoke-SmokeAsApp) -ne 0) { Fail "the smoke client failed" }

Write-Host "== Installing over the existing installation"
$install = Start-Process -FilePath $Setup -ArgumentList '/S' -Wait -PassThru
if ($install.ExitCode -ne 0) { Fail "second run of the setup program exited with $($install.ExitCode)" }
Wait-ServiceRunning | Out-Null
if ((Invoke-SmokeAsApp) -ne 0) { Fail "the smoke client failed after installing again" }

Write-Host "== Uninstalling"
# Rules that stand in for ones MaTools tools create, and one that is not ours.
$ours = @("$($RulePrefix)Smoke test", "$($RulePrefix)Smoke test")
New-NetFirewallRule -DisplayName $ours[0] -Direction Inbound -Protocol UDP -LocalPort 9 -Action Allow | Out-Null
New-NetFirewallRule -DisplayName $ours[1] -Direction Inbound -Protocol TCP -LocalPort 9 -Action Allow | Out-Null
$other = 'Smoke test - not MaTools'
New-NetFirewallRule -DisplayName $other -Direction Inbound -Protocol UDP -LocalPort 9 -Action Allow | Out-Null
# What the app sets for "Start MaTools when I sign in".
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
New-ItemProperty -Path $run -Name 'MaTools' -Value "`"$InstallDir\matools.exe`" --autostarted" -Force | Out-Null

# `_?=` makes the uninstaller run in place and wait, instead of copying
# itself to a temporary folder and returning at once.
$uninstall = Start-Process -FilePath (Join-Path $InstallDir 'uninstall.exe') `
    -ArgumentList '/S', "_?=$InstallDir" -Wait -PassThru
if ($uninstall.ExitCode -ne 0) { Fail "uninstaller exited with $($uninstall.ExitCode)" }

if (Get-Service -Name $ServiceName -ErrorAction SilentlyContinue) { Fail "the MaTools Service is still registered" }
$left = Get-NetFirewallRule -DisplayName "$($RulePrefix)*" -ErrorAction SilentlyContinue
if ($left) { Fail "MaTools firewall rules left behind: $($left.DisplayName -join ', ')" }
if (-not (Get-NetFirewallRule -DisplayName $other -ErrorAction SilentlyContinue)) { Fail "uninstalling removed a rule that is not MaTools'" }
Remove-NetFirewallRule -DisplayName $other
if (Get-ItemProperty -Path $run -Name 'MaTools' -ErrorAction SilentlyContinue) { Fail "the start-at-sign-in entry is still there" }
if (Test-Path (Join-Path $InstallDir 'matools.exe')) { Fail "matools.exe is still installed" }
if (Test-Path (Join-Path $InstallDir 'matools-service.exe')) { Fail "matools-service.exe is still installed" }

Write-Host "== Smoke test passed"
