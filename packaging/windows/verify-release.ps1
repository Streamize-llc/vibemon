param(
  [Parameter(Mandatory)][string]$Installer,
  [Parameter(Mandatory)][string]$InstalledFolder,
  [Parameter(Mandatory)][ValidatePattern('^[A-Fa-f0-9]{40}$')][string]$ExpectedThumbprint
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$files = @($Installer, (Join-Path $InstalledFolder 'vibemon-desktop.exe'), (Join-Path $InstalledFolder 'vibemon-relay.exe'), (Join-Path $InstalledFolder 'vibemon-terminal.exe'))
foreach ($file in $files) {
  $sig = Get-AuthenticodeSignature -LiteralPath $file
  if ($sig.Status -ne 'Valid' -or -not $sig.TimeStamperCertificate -or $sig.SignerCertificate.Thumbprint -ne $ExpectedThumbprint) {
    throw 'Invalid publisher, signature or timestamp'
  }
  signtool.exe verify /pa /all /tw $file
  if ($LASTEXITCODE -ne 0) { throw 'SignTool verification failed' }
  Get-FileHash -Algorithm SHA256 -LiteralPath $file
}
node tests/platform/smoke.mjs (Join-Path $InstalledFolder 'vibemon-desktop.exe')
if ($LASTEXITCODE -ne 0) { throw 'Native check failed' }

