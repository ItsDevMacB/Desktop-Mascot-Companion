# Installs, updates and removes Desk Buddy with its installer, on a Windows that is thrown away afterwards.
#   installer.ps1 DeskBuddy-Setup.exe
param([Parameter(Mandatory)][string]$Setup)
$ErrorActionPreference = 'Stop'
$folder = Join-Path $env:LOCALAPPDATA 'Programs\Desk Buddy'
$program = Join-Path $folder 'desk-buddy.exe'
$quiet = '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/SP-'

function Check($what, $isSo) {
  if (-not $isSo) { throw "FAIL  $what" }
  Write-Host "ok    $what"
}
function Run($file, $words) {
  $done = Start-Process $file -ArgumentList $words -Wait -PassThru
  Check "$(Split-Path $file -Leaf) $words ends well" ($done.ExitCode -eq 0)
}
function Pet { Get-Process desk-buddy -ErrorAction SilentlyContinue | Where-Object Path -eq $program }
function Wait-For($isSo) {
  foreach ($try in 1..100) { if (& $isSo) { return $true }; Start-Sleep -Milliseconds 200 }
  $false
}

Run $Setup $quiet
Check 'the program is where it was installed' (Test-Path $program)
Check 'it is in the Start menu' (Test-Path (Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\Desk Buddy.lnk'))
Check 'Windows lists it among its programs' (Test-Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{6D8B4F0E-93C1-4B7A-A2F5-0D35C6E1B7A9}_is1')

Start-Process $program 'start'
Check 'the pet comes out' (Wait-For { Pet })
$before = (Pet | Select-Object -First 1).Id
Run $Setup ($quiet + '/UPDATE')
Check 'updating, the new one takes the place of the old one' (Wait-For { $now = @(Pet); $now.Count -eq 1 -and $now[0].Id -ne $before })

Run (Join-Path $folder 'unins000.exe') $quiet
Check 'removing it closes the pet' (Wait-For { -not (Pet) })
Check 'and leaves no program' (Wait-For { -not (Test-Path $program) })
Check 'but keeps your settings' (Test-Path (Join-Path $env:APPDATA 'DeskBuddy\settings.json'))
