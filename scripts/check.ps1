[CmdletBinding()]
param(
  [ValidateSet('local', 'push', 'release')]
  [string]$Scope = 'local'
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$RepoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $RepoRoot

function Invoke-Step {
  param(
    [Parameter(Mandatory = $true)]
    [string]$Name,
    [Parameter(Mandatory = $true)]
    [scriptblock]$Action
  )

  Write-Host "==> $Name" -ForegroundColor Cyan
  $global:LASTEXITCODE = 0
  & $Action
  if ($LASTEXITCODE -ne 0) {
    throw "Step failed with exit code ${LASTEXITCODE}: $Name"
  }
}

Invoke-Step -Name 'svelte-check' -Action {
  Push-Location (Join-Path $RepoRoot 'web\frontend')
  try { npx svelte-check } finally { Pop-Location }
}

Invoke-Step -Name 'cargo check (core)' -Action {
  cargo check -p acliv-core --features desktop
}

Invoke-Step -Name 'cargo check (GPUI desktop)' -Action {
  cargo check -p acliv-desktop
}

Invoke-Step -Name 'cargo check (release tool)' -Action {
  cargo check -p acliv-release-tool
}

if ($Scope -in @('push', 'release')) {
  Invoke-Step -Name 'cargo test (core)' -Action {
    cargo test -p acliv-core --features desktop
  }
  Invoke-Step -Name 'cargo test (desktop)' -Action {
    cargo test -p acliv-desktop
  }
}

if ($Scope -eq 'release') {
  Invoke-Step -Name 'cargo check (web)' -Action {
    cargo check -p acliv-web
  }
}

Write-Host "Check complete: $Scope" -ForegroundColor Green
