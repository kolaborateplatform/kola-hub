# Installs an earlier release, then installs the new build over it the way the app's update does, and
# checks that saved settings survive. Windows PowerShell 5.1, no admin rights.
param(
    [Parameter(Mandatory = $true)][string]$InstallerDir,
    [Parameter(Mandatory = $true)][string]$FromTag,
    [Parameter(Mandatory = $true)][string]$Repository
)

$ErrorActionPreference = 'Stop'

$new = @(Get-ChildItem -Path $InstallerDir -Filter '*-setup.exe')
if ($new.Count -ne 1) { throw "Expected one installer in $InstallerDir, found $($new.Count)" }
$oldDir = Join-Path $env:RUNNER_TEMP 'earlier-release'
& gh release download $FromTag --repo $Repository --pattern '*_x64-setup.exe' --dir $oldDir
if ($LASTEXITCODE -ne 0) { throw "Could not download $FromTag" }
$old = @(Get-ChildItem -Path $oldDir -Filter '*-setup.exe')[0]

function Install($file, $arguments) {
    $run = Start-Process -FilePath $file -ArgumentList $arguments -Wait -PassThru
    if ($run.ExitCode -ne 0) { throw "Install failed with code $($run.ExitCode)" }
}

Install $old.FullName @('/S')
$folder = Join-Path $env:LOCALAPPDATA 'Kola Hub'
$exe = Join-Path $folder 'kola-hub.exe'
$before = (Get-FileHash -LiteralPath $exe).Hash

$data = Join-Path $env:APPDATA 'co.kolaborate.kolahub'
New-Item -ItemType Directory -Force -Path $data | Out-Null
$settings = Join-Path $data 'settings.json'
Set-Content -LiteralPath $settings -Value '{"language":"en","labellerName":"Invented"}' -Encoding ASCII
$kept = (Get-FileHash -LiteralPath $settings).Hash

try {
    # The app passes /UPDATE alone. /S is added only because nobody is here to press the buttons.
    Install $new[0].FullName @('/UPDATE', '/S')
    if (-not (Test-Path -LiteralPath $exe)) { throw 'The app is missing after the update' }
    if ((Get-FileHash -LiteralPath $exe).Hash -eq $before) { throw 'The app was not replaced' }
    if ((Get-FileHash -LiteralPath $settings).Hash -ne $kept) { throw 'Settings changed during the update' }
} finally {
    Start-Process -FilePath (Join-Path $folder 'uninstall.exe') -ArgumentList '/S' -Wait
    $deadline = (Get-Date).AddSeconds(60)
    while ((Test-Path -LiteralPath $exe) -and (Get-Date) -lt $deadline) { Start-Sleep -Seconds 1 }
    Remove-Item -LiteralPath $settings -ErrorAction SilentlyContinue
}
Write-Output "Updated from $FromTag with settings kept"
