[CmdletBinding()]
param(
  [Parameter(Mandatory = $true)]
  [string]$Version
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$RepoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $RepoRoot

if ($Version.StartsWith('v')) {
  $Version = $Version.Substring(1)
}

function Write-Utf8NoBom {
  param(
    [string]$FilePath,
    [string]$Content
  )

  $utf8NoBom = New-Object System.Text.UTF8Encoding($false)
  [System.IO.File]::WriteAllText($FilePath, $Content, $utf8NoBom)
}

function Set-JsonVersion {
  param(
    [string]$FilePath,
    [string]$NewVersion
  )

  $content = Get-Content $FilePath -Raw
  $updated = [regex]::Replace($content, '(?m)^(\s*"version"\s*:\s*")[^"]+(")', "`${1}$NewVersion`${2}", 1)
  if ($updated -eq $content) {
    if ($content -notmatch ('(?m)^\s*"version"\s*:\s*"' + [regex]::Escape($NewVersion) + '"')) {
      throw "Failed to update version in $FilePath"
    }
    return
  }

  Write-Utf8NoBom -FilePath $FilePath -Content $updated
}

function Set-PackageLockVersion {
  param(
    [string]$FilePath,
    [string]$NewVersion
  )

  $content = Get-Content $FilePath -Raw
  $updated = [regex]::Replace(
    $content,
    '(?s)\A(\s*\{\s*"name"\s*:\s*"acliv"\s*,\s*"version"\s*:\s*")[^"]+(")',
    "`${1}$NewVersion`${2}",
    1
  )
  $updated = [regex]::Replace(
    $updated,
    '(?s)("packages"\s*:\s*\{\s*""\s*:\s*\{\s*"name"\s*:\s*"acliv"\s*,\s*"version"\s*:\s*")[^"]+(")',
    "`${1}$NewVersion`${2}",
    1
  )

  if ($updated -eq $content) {
    if (
      $content -notmatch ('(?s)\A\s*\{\s*"name"\s*:\s*"acliv"\s*,\s*"version"\s*:\s*"' + [regex]::Escape($NewVersion) + '"') -or
      $content -notmatch ('(?s)"packages"\s*:\s*\{\s*""\s*:\s*\{\s*"name"\s*:\s*"acliv"\s*,\s*"version"\s*:\s*"' + [regex]::Escape($NewVersion) + '"')
    ) {
      throw "Failed to update version in $FilePath"
    }
    return
  }

  Write-Utf8NoBom -FilePath $FilePath -Content $updated
}

function Set-CargoVersion {
  param([string]$FilePath, [string]$NewVersion)

  $content = Get-Content $FilePath -Raw
  $updated = [regex]::Replace($content, '(?m)^(\s*version\s*=\s*")[^"]+(")', "`${1}$NewVersion`${2}", 1)
  if ($updated -eq $content) {
    if ($content -notmatch ('(?m)^\s*version\s*=\s*"' + [regex]::Escape($NewVersion) + '"')) {
      throw "Failed to update Cargo version in $FilePath"
    }
    return
  }
  Write-Utf8NoBom -FilePath $FilePath -Content $updated
}

function Set-CargoLockPackageVersion {
  param(
    [string]$FilePath,
    [string]$PackageName,
    [string]$NewVersion
  )

  $content = Get-Content $FilePath -Raw
  $escapedPackageName = [regex]::Escape($PackageName)
  $pattern = "(?ms)(\[\[package\]\]\s+name\s*=\s*`"$escapedPackageName`"\s+version\s*=\s*`")[^`"]+(`")"
  $updated = [regex]::Replace($content, $pattern, "`${1}$NewVersion`${2}", 1)
  if ($updated -eq $content) {
    if ($content -notmatch "(?ms)\[\[package\]\]\s+name\s*=\s*`"$escapedPackageName`"\s+version\s*=\s*`"$([regex]::Escape($NewVersion))`"") {
      throw "Failed to update Cargo lock package version in $FilePath for $PackageName"
    }
    return
  }
  Write-Utf8NoBom -FilePath $FilePath -Content $updated
}

$packageJson = Join-Path $RepoRoot 'web\frontend\package.json'
$packageLock = Join-Path $RepoRoot 'web\frontend\package-lock.json'
$coreDir = Join-Path $RepoRoot 'crates\acliv-core'
$desktopManifest = Join-Path $RepoRoot 'Cargo.toml'
$releaseToolDir = Join-Path $RepoRoot 'crates\acliv-release-tool'
$webDir = Join-Path $RepoRoot 'web\backend'
$cargoLock = Join-Path $RepoRoot 'Cargo.lock'
$coreCargoToml = Join-Path $coreDir 'Cargo.toml'
$desktopCargoToml = $desktopManifest
$releaseToolCargoToml = Join-Path $releaseToolDir 'Cargo.toml'
$webCargoToml = Join-Path $webDir 'Cargo.toml'

Set-JsonVersion -FilePath $packageJson -NewVersion $Version
if (Test-Path $packageLock) {
  Set-PackageLockVersion -FilePath $packageLock -NewVersion $Version
}
Set-CargoVersion -FilePath $coreCargoToml -NewVersion $Version
Set-CargoVersion -FilePath $desktopCargoToml -NewVersion $Version
Set-CargoVersion -FilePath $releaseToolCargoToml -NewVersion $Version
Set-CargoVersion -FilePath $webCargoToml -NewVersion $Version
Set-CargoLockPackageVersion -FilePath $cargoLock -PackageName 'acliv-core' -NewVersion $Version
Set-CargoLockPackageVersion -FilePath $cargoLock -PackageName 'acliv-desktop' -NewVersion $Version
Set-CargoLockPackageVersion -FilePath $cargoLock -PackageName 'acliv-release-tool' -NewVersion $Version
Set-CargoLockPackageVersion -FilePath $cargoLock -PackageName 'acliv-web' -NewVersion $Version

Write-Host "Version files synced: $Version" -ForegroundColor Green
