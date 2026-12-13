$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath (Split-Path -Parent $PSScriptRoot)
$compiler = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Inno Setup 6\ISCC.exe'
if (-not (Test-Path -LiteralPath $compiler)) {
    $compiler = (Get-Command 'ISCC.exe' -ErrorAction Stop).Source
}
$version = (Get-Item -LiteralPath 'target\release\skyglide.exe').VersionInfo.ProductVersion
if ($version -notmatch '^\d+\.\d+\.\d+$') { throw 'Build a versioned SkyGlide executable first.' }
& $compiler "/DAppVersion=$version" 'windows\SkyGlide.iss'
if ($LASTEXITCODE -ne 0) { throw 'Inno Setup compilation failed.' }
