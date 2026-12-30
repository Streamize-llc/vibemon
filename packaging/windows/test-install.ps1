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
$remove = Join-Path $dest 'uninstall.exe'
function Invoke-CrewInstallFixture([string]$File,[string[]]$Arguments) {
  $proc = Start-Process -FilePath $File -ArgumentList $Arguments -PassThru
  if (-not $proc.WaitForExit(120000)) { throw 'Installer test timed out' }
  if ($proc.ExitCode -ne 0) { throw 'Installer test failed' }
}
try {
  Invoke-CrewInstallFixture $bundle[0].FullName @('/S',"/D=$dest")
  foreach ($file in @($binary,$helper,$remove)) {
    if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { throw 'Missing app, relay or uninstaller' }
  }
  node tests/platform/smoke.mjs $binary
  if ($LASTEXITCODE -ne 0) { throw 'Native check failed' }
  $installed = (Get-FileHash -LiteralPath $helper -Algorithm SHA256).Hash
  $built = (Get-FileHash -LiteralPath 'target/release/vibemon-relay.exe' -Algorithm SHA256).Hash
  if ($installed -ne $built) { throw 'Installed relay differs from this build' }
} finally {
  if (Test-Path -LiteralPath $remove -PathType Leaf) {
    Invoke-CrewInstallFixture $remove @('/S',"_?=$dest")
    for ($i=0; $i -lt 20 -and (Test-Path -LiteralPath $binary); $i++) { Start-Sleep -Milliseconds 500 }
    if ((Test-Path -LiteralPath $binary) -or (Test-Path -LiteralPath $helper)) { throw 'Removal incomplete' }
    Write-Output 'REMOVAL app=absent relay=absent'
  }
}

