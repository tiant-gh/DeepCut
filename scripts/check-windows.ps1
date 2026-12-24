# SPDX-License-Identifier: MIT OR Apache-2.0
# Run only on a disposable Windows runner with a fresh profile.
$ErrorActionPreference = 'Stop'
$setup = @(Get-ChildItem 'target/release/bundle/nsis/*.exe')
if ($setup.Count -ne 1) { throw 'Expected exactly one Windows installer' }
$dest = Join-Path $env:RUNNER_TEMP 'DeepCut Smoke Test'
$env:DRIFT_PROFILE_DIR = Join-Path $env:RUNNER_TEMP 'DeepCut-Test-Profile'
$env:WEBVIEW2_USER_DATA_FOLDER = Join-Path $env:RUNNER_TEMP 'DeepCut-Test-WebView'
$installer = Start-Process $setup[0].FullName -ArgumentList "/S /D=$dest" -PassThru -Wait
if ($installer.ExitCode -ne 0) { throw "Setup failed: $($installer.ExitCode)" }
$exe = Join-Path $dest 'DeepCut.exe'
$helper = Join-Path $dest 'torrentplayer-ffmpeg.exe'
if (!(Test-Path $exe) -or !(Test-Path $helper)) { throw 'App or playback helper missing' }
& $helper -version
if ($LASTEXITCODE -ne 0) { throw 'Playback helper failed' }
$app = Start-Process $exe -PassThru
try {
  for ($i = 0; $i -lt 45; $i++) {
    Start-Sleep -Seconds 1
    $app.Refresh()
    if ($app.HasExited) { throw "DeepCut quit unexpectedly: $($app.ExitCode)" }
    if ($app.MainWindowHandle -ne 0 -and $app.Responding) { break }
  }
  if ($app.MainWindowHandle -eq 0 -or !$app.Responding) { throw 'No responsive DeepCut window' }
  Write-Host "DeepCut started with window: $($app.MainWindowTitle)"
} finally {
  if (!$app.HasExited) {
    [void]$app.CloseMainWindow()
    if (!$app.WaitForExit(10000)) { $app.Kill() }
  }
}
$version = (Get-Content ui/package.json -Raw | ConvertFrom-Json).version
New-Item release-assets -ItemType Directory -Force | Out-Null
Copy-Item $setup[0].FullName "release-assets/DeepCut-$version-Windows-x64-Setup.exe"
