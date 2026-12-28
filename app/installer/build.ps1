# Makes DeskBuddy-Setup.exe out of the program, with Inno Setup and nothing else. It brings Inno Setup from
# its official release if it is not there yet, and takes it only if it is exactly the expected file.
#   build.ps1 -Exe desk-buddy.exe -Version 1.2.3 -Out FOLDER_OR_FILE.exe
# For Windows PowerShell 5.1 and for pwsh.
param(
  [Parameter(Mandatory)][string]$Exe,
  [Parameter(Mandatory)][ValidatePattern('^\d+\.\d+\.\d+$')][string]$Version,
  [Parameter(Mandatory)][string]$Out
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$inno = '7.1.1'
$source = "https://github.com/jrsoftware/issrc/releases/download/is-$($inno -replace '\.', '_')/innosetup-$inno-x64.exe"
$sum = '8a5a6711c3766a6e5fb74f280ba0e3551e719ce94538d901fdbd1f8f9920b3f0'
$tools = Join-Path ([IO.Path]::GetTempPath()) "inno-$inno"
$compiler = Join-Path $tools 'ISCC.exe'

function Get-Inno {
  if (Test-Path $compiler) { return }
  [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
  $setup = Join-Path ([IO.Path]::GetTempPath()) "innosetup-$inno-x64.exe"
  Invoke-WebRequest -Uri $source -OutFile $setup -UseBasicParsing
  if ((Get-FileHash $setup -Algorithm SHA256).Hash -ne $sum) { throw "not the expected file: $source" }
  $words = '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CURRENTUSER /NOICONS', "/DIR=`"$tools`""
  $done = Start-Process $setup -ArgumentList $words -Wait -PassThru
  if ($done.ExitCode -ne 0) { throw "Inno Setup did not install: $($done.ExitCode)" }
}

$program = (Get-Item -LiteralPath $Exe).FullName
$target = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Out)
if ([IO.Path]::GetExtension($target) -eq '.exe') {
  $folder = Split-Path $target; $name = [IO.Path]::GetFileNameWithoutExtension($target)
} else {
  $folder = $target; $name = 'DeskBuddy-Setup'
}
New-Item -ItemType Directory -Force $folder | Out-Null

Get-Inno
& $compiler /Qp "/DVersion=$Version" "/DExe=$program" "/O$folder" "/F$name" (Join-Path $PSScriptRoot 'desk-buddy.iss')
if ($LASTEXITCODE -ne 0) { throw "the installer did not compile: $LASTEXITCODE" }
Join-Path $folder "$name.exe"
