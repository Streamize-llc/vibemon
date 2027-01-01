# Only for an ephemeral GitHub-hosted Windows VM with no previous installation.
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or $env:RUNNER_OS -ne 'Windows') {
  throw 'Use the isolated Windows CI job.'
}
$bundle = @(Get-ChildItem -LiteralPath 'target/release/bundle/nsis' -Filter '*.exe' -File)
if ($bundle.Count -ne 1) { throw 'Expected exactly one installer' }
$dest = Join-Path $env:RUNNER_TEMP ('crew-' + [guid]::NewGuid().ToString('N'))
if ((Test-Path -LiteralPath $dest) -or $dest.Contains('"') -or $dest.Contains(' ')) { throw 'Invalid disposable directory' }
$binary = Join-Path $dest 'vibemon-desktop.exe'
$helper = Join-Path $dest 'vibemon-relay.exe'
$terminal = Join-Path $dest 'vibemon-terminal.exe'
$remove = Join-Path $dest 'uninstall.exe'
$command = Join-Path $env:LOCALAPPDATA 'Microsoft\WindowsApps\vibemon.cmd'
if (Test-Path -LiteralPath $command) { throw 'A command of that name was here before' }
$open = @()
function Invoke-CrewInstallFixture([string]$File,[string[]]$Arguments) {
  $proc = Start-Process -FilePath $File -ArgumentList $Arguments -PassThru
  if (-not $proc.WaitForExit(120000)) { throw 'Installer test timed out' }
  if ($proc.ExitCode -ne 0) { throw 'Installer test failed' }
}
# In a console window of its own, as a person has it open.
function Open-CrewTerminal([string]$File) {
  $proc = Start-Process -FilePath $File -PassThru
  Start-Sleep -Seconds 5
  if ($proc.HasExited) { throw "The program did not stay open in a console: $($proc.ExitCode)" }
  return $proc
}
try {
  Invoke-CrewInstallFixture $bundle[0].FullName @('/S',"/D=$dest")
  foreach ($file in @($binary,$helper,$terminal,$remove)) {
    if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { throw 'Missing app, relay, terminal program or uninstaller' }
  }
  node tests/platform/smoke.mjs $binary
  if ($LASTEXITCODE -ne 0) { throw 'Native check failed' }
  foreach ($file in @($helper,$terminal)) {
    $name = Split-Path -Leaf $file
    $installed = (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash
    $built = (Get-FileHash -LiteralPath (Join-Path 'target/release' $name) -Algorithm SHA256).Hash
    if ($installed -ne $built) { throw "Installed $name differs from this build" }
  }
  # Installed again, twice, while a terminal shows the program each time. The
  # running ones are moved aside, go on, and the new one is in its place.
  foreach ($round in 1,2) {
    $open += Open-CrewTerminal $terminal
    Invoke-CrewInstallFixture $bundle[0].FullName @('/S',"/D=$dest")
    if (-not (Test-Path -LiteralPath $terminal -PathType Leaf)) { throw 'The program was not replaced while it ran' }
    $aside = @(Get-ChildItem -LiteralPath $dest -Filter 'vibemon-terminal.old*')
    if ($aside.Count -ne $round) { throw "Expected $round running programs aside, found $($aside.Count)" }
    foreach ($proc in $open) { if ($proc.HasExited) { throw 'An installation ended the program in a terminal' } }
  }
  Write-Output 'REINSTALL running=2 replaced=2'
  $open | ForEach-Object { Stop-Process -InputObject $_ -Force; $_.WaitForExit() }
  Start-Sleep -Seconds 1
  # The first two lines of what src-tauri/src/terminal/link.rs writes.
  New-Item -ItemType Directory -Force -Path (Split-Path -Parent $command) | Out-Null
  [IO.File]::WriteAllText($command, "@echo off`r`nrem Made by Vibemon. Switched off in Vibemon, it is deleted.`r`n")
} finally {
  $open | Where-Object { -not $_.HasExited } | ForEach-Object { Stop-Process -InputObject $_ -Force }
  if (Test-Path -LiteralPath $remove -PathType Leaf) {
    Invoke-CrewInstallFixture $remove @('/S',"_?=$dest")
    for ($i=0; $i -lt 20 -and (Test-Path -LiteralPath $binary); $i++) { Start-Sleep -Milliseconds 500 }
    if ((Test-Path -LiteralPath $binary) -or (Test-Path -LiteralPath $helper) -or (Test-Path -LiteralPath $terminal)) { throw 'Removal incomplete' }
    if (Get-ChildItem -LiteralPath $dest -Filter 'vibemon-terminal*' -ErrorAction SilentlyContinue) { throw 'A program that was moved aside is still there' }
    if (Test-Path -LiteralPath $command) { throw 'The command is still there' }
    Write-Output 'REMOVAL app=absent relay=absent terminal=absent command=absent'
  }
}

