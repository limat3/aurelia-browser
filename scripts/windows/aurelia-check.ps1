param([Parameter(Mandatory = $true)][string]$Setup)

$ErrorActionPreference = "Stop"
if (-not $env:CI) { throw "this check installs and removes Aurelia, so it only runs on a build machine" }

$out = New-Item -ItemType Directory -Force "$env:RUNNER_TEMP\check"
$app = "$env:LOCALAPPDATA\Programs\Aurelia"
$own = "$env:LOCALAPPDATA\Aurel"
$ardias = @("$env:LOCALAPPDATA\Ardia", "$env:APPDATA\Ardia", "$env:LOCALAPPDATA\Programs\Ardia", "$env:USERPROFILE\.config\ardia")

function Invoke-Quietly([string]$program) {
  $run = Start-Process $program -ArgumentList "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART" -Wait -PassThru
  if ($run.ExitCode) { throw "$program exited with $($run.ExitCode)" }
}

function Save-Screen([string]$name) {
  Add-Type -AssemblyName System.Windows.Forms, System.Drawing
  $size = [System.Windows.Forms.SystemInformation]::VirtualScreen
  $picture = New-Object System.Drawing.Bitmap $size.Width, $size.Height
  $canvas = [System.Drawing.Graphics]::FromImage($picture)
  try {
    $canvas.CopyFromScreen($size.Location, [System.Drawing.Point]::Empty, $size.Size)
    $picture.Save("$out\$name.png")
  } catch {
    Write-Warning "no screenshot: $_"
  } finally {
    $canvas.Dispose()
    $picture.Dispose()
  }
}

Add-Type @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
public static class OpenWindows {
  delegate bool Each(IntPtr window, IntPtr extra);
  [DllImport("user32.dll")] static extern bool EnumWindows(Each each, IntPtr extra);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr window, StringBuilder text, int size);
  public static List<string> Titles() {
    var titles = new List<string>();
    EnumWindows((window, extra) => {
      var text = new StringBuilder(256);
      if (IsWindowVisible(window) && GetWindowText(window, text, 256) > 0) titles.Add(text.ToString());
      return true;
    }, IntPtr.Zero);
    return titles;
  }
}
'@

function Get-Running { @(Get-Process | Where-Object { $_.Path -and $_.Path.StartsWith("$app\") }) }

foreach ($folder in $ardias + $own) { if (Test-Path $folder) { throw "$folder is there before the check" } }
New-Item -ItemType Directory -Force $app | Out-Null
foreach ($old in "ArdiaApp.dll", "Ardia.build.json", "windows-update.pem") { [System.IO.File]::WriteAllText("$app\$old", "left by an older version") }
Invoke-Quietly $Setup
$leftovers = @(Get-ChildItem $app -Force | Where-Object { $_.Name -match "ardia|windows-update" } | ForEach-Object Name)

function Clear-Desktop {
  Get-Process WWAHost, UserOOBEBroker, CloudExperienceHost*, StartMenuExperienceHost, SearchHost, WindowsTerminal -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  Start-Sleep -Seconds 3
  (New-Object -ComObject Shell.Application).MinimizeAll()
  Start-Sleep -Seconds 1
}

Clear-Desktop
$started = Start-Process "$app\Aurelia.exe" -PassThru -RedirectStandardError "$out\first-start.txt"
foreach ($second in 1..60) {
  Start-Sleep -Seconds 1
  if ($started.HasExited) { break }
  if ($second -in 3, 8, 20) { Save-Screen "after-$second-seconds" }
  if ($second -ge 20 -and (Test-Path "$own\User Data\Local State")) { break }
}
$processes = Get-Running
Get-Process | Where-Object MainWindowTitle | ForEach-Object { "$($_.Name): $($_.MainWindowTitle)" } | Set-Content "$out\windows.txt"
$memory = [Math]::Round(($processes | Measure-Object WorkingSet64 -Sum).Sum / 1MB)
Write-Host "aurelia-check: $($processes.Count) processes, $memory MB working set"
Get-ChildItem $own -Recurse -Depth 1 -ErrorAction SilentlyContinue | ForEach-Object FullName | Set-Content "$out\data-folder.txt"
Copy-Item "$own\*.log", "$own\Logs\*" $out -ErrorAction SilentlyContinue

$problems = @()
if ($leftovers) { $problems += "the app folder still holds $($leftovers -join ', ')" }
if ($started.HasExited) { $problems += "Aurelia closed by itself with code $($started.ExitCode)" }
if ($processes.Count -lt 2) { $problems += "Aurelia started without its engine processes" }
foreach ($trace in "Telemetry", "telemetry-daily.json") { if (Test-Path "$own\$trace") { $problems += "Aurelia wrote usage data at $own\$trace" } }
if (-not (Test-Path $own)) { $problems += "Aurelia made no data folder at $own" }
foreach ($folder in $ardias) { if (Test-Path $folder) { $problems += "Aurelia made or touched Ardia's folder $folder" } }

function Stop-Aurelia {
  Get-Running | Stop-Process -Force -ErrorAction SilentlyContinue
  Start-Sleep -Seconds 2
}

function Save-Page([string]$name, [string]$address, [int]$wait = 3) {
  $asked = Start-Process "$app\Aurelia.exe" -ArgumentList $address -PassThru -RedirectStandardOutput "$out\asked.tmp" -RedirectStandardError "$out\asked-errors.tmp"
  Start-Sleep -Seconds $wait
  Save-Screen $name
  $answer = (Get-Content "$out\asked.tmp", "$out\asked-errors.tmp" -ErrorAction SilentlyContinue) -join " "
  "$name | exited: $($asked.HasExited) | $answer | front to back: $([OpenWindows]::Titles() -join ' / ')" | Add-Content "$out\links.txt"
}

Stop-Aurelia
[System.IO.File]::WriteAllText("$own\onboarding.json", '{"version":1,"completedAt":1}')
$look = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"
foreach ($mode in "light", "dark") {
  Set-ItemProperty $look -Name AppsUseLightTheme -Value ([int]($mode -eq "light"))
  Clear-Desktop
  Start-Process "$app\Aurelia.exe" -RedirectStandardError "$out\$mode.txt"
  Start-Sleep -Seconds 10
  Save-Screen "$mode-1-new-tab"
  Save-Page "$mode-2-page" "https://limat3.github.io/aurelia-business-solutions/" 6
  Stop-Aurelia
  Start-Process "$app\Aurelia.exe" -RedirectStandardError "$out\$mode-settings.txt"
  Start-Sleep -Seconds 6
  foreach ($section in "general", "appearance", "privacy", "performance", "extensions", "developer", "advanced") {
    Save-Page "$mode-settings-$section" "ardia://settings/$section"
  }
  Get-Process | Where-Object MainWindowTitle | ForEach-Object { "$mode $($_.Name): $($_.MainWindowTitle)" } | Add-Content "$out\windows.txt"
  Stop-Aurelia
}
$config = New-Item -ItemType Directory -Force "$env:USERPROFILE\.config\aurelia"
foreach ($bar in @(
    @{ name = "single-bar"; settings = @{ tabLayout = "top"; singleBar = $true } },
    @{ name = "slim-right"; settings = @{ slimStrip = "right" } },
    @{ name = "slim-right-open"; settings = @{ slimStrip = "right"; slimStripOpen = $true; slimStripItems = @("back", "reload", "search", "tabs", "playing", "extensions", "tools") } },
    @{ name = "slim-left"; settings = @{ slimStrip = "left"; slimStripWidth = 64 } },
    @{ name = "slim-top-open"; settings = @{ slimStrip = "top"; slimStripOpen = $true } },
    @{ name = "slim-bottom"; settings = @{ slimStrip = "bottom" } },
    @{ name = "slim-bar"; settings = @{ slimStrip = "right"; slimTopBar = $true } },
    @{ name = "two-rows"; settings = @{ tabLayout = "top"; singleBar = $false } },
    @{ name = "frameless"; settings = @{ tabLayout = "top"; singleBar = $true; borderlessMode = $true; autoHideTabs = $true } })) {
  [System.IO.File]::WriteAllText("$config\config.json", (@{ settings = $bar.settings } | ConvertTo-Json))
  Clear-Desktop
  Start-Process "$app\Aurelia.exe" -RedirectStandardError "$out\$($bar.name).txt"
  Start-Sleep -Seconds 10
  Save-Screen "$($bar.name)-new-tab"
  if ($bar.name -eq "slim-right") {
    $screen = [System.Windows.Forms.SystemInformation]::WorkingArea
    foreach ($step in 0..3) {
      [System.Windows.Forms.Cursor]::Position = New-Object System.Drawing.Point ($screen.Right - 26), (400 + $step)
      Start-Sleep -Milliseconds 100
    }
    Start-Sleep -Seconds 2
    Save-Screen "slim-right-pointed"
    [System.Windows.Forms.Cursor]::Position = New-Object System.Drawing.Point 300, 200
    Start-Sleep -Seconds 1
  }
  Save-Page "$($bar.name)-page" "https://limat3.github.io/aurelia-business-solutions/" 6
  Stop-Aurelia
}
if (-not (Test-Path "$own\Aurelia Built-in Extensions\*")) { $problems += "SpeedCraft didn't install with the first window" }
Invoke-Quietly "$app\unins000.exe"
if (Test-Path "$app\Aurelia.exe") { $problems += "uninstalling left Aurelia.exe behind" }
if ($problems) { throw ($problems -join "; ") }
Write-Host "aurelia-check: installs, opens, keeps its own data folder and uninstalls"
