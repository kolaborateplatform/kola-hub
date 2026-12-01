# Proves the in-app update on Windows against the published update list, by pressing the same buttons a
# person would: installs an earlier release, downloads the update on Home, presses "Close and update",
# walks through the installer and checks that the new version runs. Windows PowerShell 5.1.
param(
    [Parameter(Mandatory = $true)][string]$EarlierInstaller,
    [Parameter(Mandatory = $true)][string]$Expected
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$Automation = [System.Windows.Automation.AutomationElement]
$Scope = [System.Windows.Automation.TreeScope]
$TimeoutSeconds = 120

$exe = Join-Path $env:LOCALAPPDATA 'Kola Hub\kola-hub.exe'

function Get-Controls($processName) {
    $found = @()
    foreach ($process in @(Get-Process -Name $processName -ErrorAction SilentlyContinue)) {
        $mine = New-Object System.Windows.Automation.PropertyCondition($Automation::ProcessIdProperty, $process.Id)
        foreach ($window in $Automation::RootElement.FindAll($Scope::Children, $mine)) {
            try { $found += @($window.FindAll($Scope::Descendants, [System.Windows.Automation.Condition]::TrueCondition)) } catch { }
        }
    }
    return $found
}

function Find-Control($processName, $pattern, [switch]$Button) {
    Get-Controls $processName | Where-Object {
        $_.Current.Name -like $pattern -and $_.Current.IsEnabled -and
        (-not $Button -or $_.Current.ControlType -eq [System.Windows.Automation.ControlType]::Button)
    } | Select-Object -First 1
}

function Show-Controls($processName) {
    Get-Controls $processName | ForEach-Object { '{0}: {1}' -f $_.Current.ControlType.ProgrammaticName, $_.Current.Name } |
        Select-Object -First 80 | Write-Output
}

function Wait-For($what, $processName, [scriptblock]$probe) {
    $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
    while ((Get-Date) -lt $deadline) {
        $result = & $probe
        if ($result) { return $result }
        Start-Sleep -Seconds 1
    }
    if ($processName) { Show-Controls $processName }
    throw "Timed out waiting for $what"
}

function Press($control) {
    $control.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
}

# The installer draws old style buttons that accessibility tools cannot press, and a click sent to a window
# that is not in front can be lost. So the installer is told that its main button was chosen.
Add-Type -Namespace Kh -Name Win32 -MemberDefinition '[DllImport("user32.dll")] public static extern bool PostMessage(IntPtr window, uint message, IntPtr w, IntPtr l);'
$WindowCommand = 0x0111
$MainButton = 1

$install = Start-Process -FilePath $EarlierInstaller -ArgumentList '/S' -Wait -PassThru
if ($install.ExitCode -ne 0) { throw "Install failed with code $($install.ExitCode)" }
$before = (Get-Item -LiteralPath $exe).VersionInfo.ProductVersion
Write-Output "Installed version $before"

$errors = Join-Path $env:RUNNER_TEMP 'kola-hub-errors.txt'
Start-Process -FilePath $exe -RedirectStandardError $errors
$download = Wait-For 'the update notice' 'kola-hub' { Find-Control 'kola-hub' 'Download update*' -Button }
Write-Output "Home offers: $($download.Current.Name)"
Press $download
$update = Wait-For 'the download to finish' 'kola-hub' { Find-Control 'kola-hub' 'Close and update' -Button }
Write-Output 'Downloaded and checked'
Press $update
Wait-For 'the app to close' $null { -not (Get-Process -Name 'kola-hub' -ErrorAction SilentlyContinue) } | Out-Null
Write-Output 'The app closed'

# The app saves its download under its own name, not the release file's.
$installerName = "Kola-Hub-$Expected.setup"
try {
    $installer = Wait-For 'the installer to start' $null { Get-Process -Name $installerName -ErrorAction SilentlyContinue }
} catch {
    Write-Output 'Processes that mention Kola:'
    Get-CimInstance Win32_Process | Where-Object { $_.CommandLine -like '*Kola*' -and $_.Name -ne 'msedgewebview2.exe' } |
        ForEach-Object { '{0} {1}' -f $_.Name, $_.CommandLine } | Write-Output
    Write-Output 'Downloaded files:'
    Get-ChildItem (Join-Path $env:APPDATA 'co.kolaborate.kolahub\updates') | ForEach-Object { '{0} {1}' -f $_.Name, $_.Length } | Write-Output
    Write-Output 'App error output:'
    Get-Content -LiteralPath $errors -ErrorAction SilentlyContinue | Write-Output
    Write-Output "Installed version now: $((Get-Item -LiteralPath $exe).VersionInfo.ProductVersion)"
    throw
}
$command = (Get-CimInstance Win32_Process -Filter "ProcessId = $($installer.Id)").CommandLine
if ($command -notlike '*/UPDATE*') { throw "Unexpected command: $command" }
Write-Output 'The installer started in update mode'

# Press whatever the installer asks, as a person would, until it has finished.
# The installer must need at most Install and Finish.
$MaxPresses = 2
$presses = 0
$deadline = (Get-Date).AddSeconds($TimeoutSeconds)
while (Get-Process -Name $installerName -ErrorAction SilentlyContinue) {
    if ((Get-Date) -gt $deadline) { Show-Controls $installerName; throw 'The installer did not finish' }
    foreach ($label in 'Next*', 'Install', 'Finish', 'OK') {
        # Names carry an ampersand before the shortcut letter on some systems.
        $button = Get-Controls $installerName | Where-Object {
            ($_.Current.Name -replace '&', '') -like $label -and $_.Current.IsEnabled -and $_.Current.NativeWindowHandle -ne 0
        } | Select-Object -First 1
        if ($button) {
            Write-Output "Installer button: $($button.Current.Name)"
            $presses++
            if ($presses -gt $MaxPresses) { Show-Controls $installerName; throw "The installer asked for more than $MaxPresses presses" }
            $running = Get-Process -Name $installerName -ErrorAction SilentlyContinue
            if ($running -and $running.MainWindowHandle -ne [IntPtr]::Zero) {
                [Kh.Win32]::PostMessage($running.MainWindowHandle, $WindowCommand, [IntPtr]$MainButton, [IntPtr]::Zero) | Out-Null
            }
            break
        }
    }
    Start-Sleep -Seconds 2
}

$after = (Get-Item -LiteralPath $exe).VersionInfo.ProductVersion
if ($after -ne $Expected) { throw "Installed version is $after, expected $Expected" }
if (-not (Get-Process -Name 'kola-hub' -ErrorAction SilentlyContinue)) { Start-Process -FilePath $exe }
Wait-For 'the new version to show' 'kola-hub' { Find-Control 'kola-hub' "*Kola Hub $Expected*" } | Out-Null
Start-Sleep -Seconds 10
if (Find-Control 'kola-hub' 'Download update*' -Button) { throw 'The newest version still offers an update' }
Write-Output "Updated from $before to $after"
Get-Process -Name 'kola-hub' -ErrorAction SilentlyContinue | Stop-Process -Force
