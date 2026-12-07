<#
.SYNOPSIS
    Render the Scoop manifest (deskuse.json) for one release, with the real zip hash.

.DESCRIPTION
    The manifest has `checkver` (latest GitHub release) and `autoupdate` (release URL pattern
    plus the hash read from the release's SHA256SUMS), so Scoop's checkver.ps1 can update a
    bucket copy for later releases. The autoupdate URL is derived from the real zip name by
    replacing the version with Scoop's $version variable, so it follows the asset naming of
    scripts/build-release.ps1.

    How the file is used (see packaging/README.md):
      * release asset deskuse.json  -> scoop install <release URL of deskuse.json>
      * bucket/deskuse.json in the repository root (committed by hand) -> scoop bucket add

.PARAMETER ZipPath
    The final release zip (after the license notices were added), as published.

.PARAMETER Version
    Release version without the leading "v".

.PARAMETER Repository
    "owner/name". Default: packaging/project.psd1.

.PARAMETER OutFile
    Where to write the manifest. Its file name must be <ScoopAppName>.json, because Scoop
    takes the app name from it. Refuses to overwrite.
#>
param(
    [Parameter(Mandatory)][string]$ZipPath,
    [Parameter(Mandatory)][string]$Version,
    [string]$Repository = '',
    [Parameter(Mandatory)][string]$OutFile
)

. (Join-Path (Split-Path -Parent $PSScriptRoot) 'common.ps1')

Assert-ReleaseVersion $Version
$cfg = Get-PackagingConfig -Repository $Repository
if ((Split-Path -Leaf $OutFile) -ne "$($cfg.ScoopAppName).json") { throw "OutFile must be named $($cfg.ScoopAppName).json" }
if (Test-Path -LiteralPath $OutFile) { throw "Refusing to overwrite '$OutFile'" }
$zip = Get-Item -LiteralPath $ZipPath
if (-not $zip.Name.Contains("v$Version")) { throw "Zip name '$($zip.Name)' does not contain v$Version" }

$url = Get-ReleaseAssetUrl $cfg $Version $zip.Name
$autoName = $zip.Name.Replace($Version, '$version')
$autoUrl = "https://github.com/$($cfg.Repository)/releases/download/v`$version/$autoName"
$hash = Get-Sha256Lower $zip.FullName

$text = Expand-Template -Text (Read-TextUtf8 (Join-Path $PSScriptRoot 'deskuse.template.json')) -What 'scoop/deskuse.template.json' -Values @{
    VERSION        = $Version
    DOCS_URL       = $cfg.DocsUrl
    REPO_URL       = $cfg.RepoUrl
    ZIP_URL        = $url
    ZIP_SHA256     = $hash
    AUTOUPDATE_URL = $autoUrl
}

$j = $text | ConvertFrom-Json
if ($j.architecture.'64bit'.hash -ne $hash) { throw 'hash mismatch after rendering' }
if ($j.autoupdate.architecture.'64bit'.url.Replace('$version', $Version) -ne $url) { throw 'autoupdate URL does not reproduce this release URL' }

Write-TextUtf8NoBom $OutFile $text
Assert-NoToken $OutFile
Write-Host "scoop     : $OutFile"
Write-Host "  url     : $url"
Write-Host "  sha256  : $hash"
Write-Output (Get-Item -LiteralPath $OutFile).FullName
