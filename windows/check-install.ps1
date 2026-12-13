# Disposable hosted runner only. Do not start the application or enable login.
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:SKYGLIDE_RUNNER -ne 'github-hosted') {throw 'CI only'}
$folder = Join-Path $env:LOCALAPPDATA 'Programs\SkyGlide'
$exe = Join-Path $folder 'SkyGlide.exe'
$link = Join-Path ([Environment]::GetFolderPath('Programs')) 'SkyGlide.lnk'
$settings = Join-Path $env:APPDATA 'SkyGlide\devices.v1'
$runKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
function Test-SkyGlideLogin {
    return [bool](Get-ItemPropertyValue -LiteralPath $runKey -Name 'SkyGlide' -ErrorAction SilentlyContinue)
}
function Invoke-SkyGlideInstaller([string] $Path) {
    $result = Start-Process -FilePath $Path -ArgumentList '/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART','/SP-' -WindowStyle Hidden -Wait -PassThru
    if ($result.ExitCode -ne 0) {throw "Installer exit code $($result.ExitCode)"}
}
if ((Test-Path -LiteralPath $folder) -or (Test-Path -LiteralPath $link) -or (Test-Path -LiteralPath $settings) -or (Test-SkyGlideLogin)) {throw 'Expected a clean runner.'}
Invoke-SkyGlideInstaller (Resolve-Path -LiteralPath 'target\SkyGlide-Setup.exe').Path
if ((Get-FileHash -LiteralPath $exe).Hash -ne (Get-FileHash -LiteralPath 'target\release\skyglide.exe').Hash) {throw 'Installed binary mismatch'}
if (-not (Test-Path -LiteralPath $link) -or (Test-Path -LiteralPath $settings) -or (Test-SkyGlideLogin)) {throw 'Unexpected shortcuts, settings or login state.'}
Invoke-SkyGlideInstaller (Join-Path $folder 'unins000.exe')
if ((Test-Path -LiteralPath $exe) -or (Test-Path -LiteralPath $link)) {throw 'Uninstall failed'}
Write-Output 'Verified Windows setup, shortcut, login disabled and uninstall'
