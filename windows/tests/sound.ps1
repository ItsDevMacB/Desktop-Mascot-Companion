# Installs a sound card that is not there, for the machines that have none, as those of GitHub.
# The recipe: https://github.com/actions/runner-images/issues/2528
$ErrorActionPreference = 'Stop'
Set-Location $env:RUNNER_TEMP
Invoke-WebRequest https://github.com/duncanthrax/scream/releases/download/4.0/Scream4.0.zip -OutFile Scream4.0.zip
Expand-Archive Scream4.0.zip -DestinationPath Scream -Force
$ErrorActionPreference = 'Continue'
openssl req -batch -x509 -newkey rsa -keyout Scream.pvk -out Scream.cer -nodes -extensions v3_req 2>$null
openssl pkcs12 -export -nodes -in Scream.cer -inkey Scream.pvk -out Scream.pfx -passout pass:
$signtool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\signtool.exe" | Select-Object -Last 1
& $signtool.FullName sign /fd SHA256 /f Scream.pfx Scream\Install\driver\x64\Scream.cat
foreach ($store in 'Root', 'TrustedPublisher') {
  Import-Certificate -FilePath Scream.cer -CertStoreLocation "Cert:\LocalMachine\$store" | Out-Null
}
Scream\Install\helpers\devcon-x64.exe install Scream\Install\driver\x64\Scream.inf *Scream
Start-Service audiosrv
Get-CimInstance Win32_SoundDevice | ForEach-Object { "$($_.Name): $($_.Status)" }
