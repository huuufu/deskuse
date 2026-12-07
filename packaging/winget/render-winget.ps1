<#
.SYNOPSIS
    Render the winget manifests (schema 1.28.0) for one release, with the real zip hash.

.DESCRIPTION
    Writes the multi-file manifest in the folder layout of microsoft/winget-pkgs:

        <OutDir>\manifests\<letter>\<Publisher>\<Package>\<Version>\
            <Id>.yaml                  version manifest
            <Id>.installer.yaml        zip + nested portable deskuse.exe
            <Id>.locale.en-US.yaml     default locale
            <Id>.locale.zh-CN.yaml
            <Id>.locale.ja-JP.yaml

    and, with -ZipOut, the same tree as a zip (the release asset). Nothing is submitted.
    With -Validate, runs `winget validate --manifest <folder>` if winget is installed
    (winget is not on PATH in every session; the WindowsApps alias is tried too).

.PARAMETER ZipPath
    The final release zip (after the license notices were added), as published.

.PARAMETER Version
    Release version without the leading "v".

.PARAMETER ReleaseDate
    yyyy-MM-dd. Default: today (UTC).

.PARAMETER Repository
    "owner/name". Default: packaging/project.psd1.

.PARAMETER OutDir
    Root folder for the manifests tree. The version folder must not exist yet.

.PARAMETER ZipOut
    Optional path of a zip of the manifests tree. Refuses to overwrite.
#>
param(
    [Parameter(Mandatory)][string]$ZipPath,
    [Parameter(Mandatory)][string]$Version,
    [string]$ReleaseDate = '',
    [string]$Repository = '',
    [Parameter(Mandatory)][string]$OutDir,
    [string]$ZipOut = '',
    [switch]$Validate
)

. (Join-Path (Split-Path -Parent $PSScriptRoot) 'common.ps1')

Assert-ReleaseVersion $Version
$cfg = Get-PackagingConfig -Repository $Repository
if ([string]::IsNullOrWhiteSpace($ReleaseDate)) { $ReleaseDate = [DateTime]::UtcNow.ToString('yyyy-MM-dd') }
$parsed = [DateTime]::MinValue
if (-not [DateTime]::TryParseExact($ReleaseDate, 'yyyy-MM-dd', [Globalization.CultureInfo]::InvariantCulture, [Globalization.DateTimeStyles]::None, [ref]$parsed)) {
    throw "ReleaseDate must be yyyy-MM-dd; got '$ReleaseDate'"
}
$zip = Get-Item -LiteralPath $ZipPath
$id = $cfg.WingetIdentifier
$idParts = $id.Split('.')
if ($idParts.Count -ne 2) { throw "WingetIdentifier '$id' must be Publisher.Package" }

$versionDir = Join-Path $OutDir ("manifests\" + $idParts[0].Substring(0, 1).ToLowerInvariant() + "\" + $idParts[0] + "\" + $idParts[1] + "\" + $Version)
if (Test-Path -LiteralPath $versionDir) { throw "Refusing to overwrite '$versionDir'" }

$values = @{
    PACKAGE_IDENTIFIER = $id
    VERSION            = $Version
    RELEASE_DATE       = $ReleaseDate
    INSTALLER_URL      = (Get-ReleaseAssetUrl $cfg $Version $zip.Name)
    # winget accepts either case; upper case is what wingetcreate and komac write.
    INSTALLER_SHA256   = (Get-Sha256Lower $zip.FullName).ToUpperInvariant()
    REPO_URL           = $cfg.RepoUrl
    ISSUES_URL         = $cfg.IssuesUrl
    DOCS_URL           = $cfg.DocsUrl
    LICENSE_URL        = "$($cfg.RepoUrl)/blob/v$Version/LICENSE"
    RELEASE_NOTES_URL  = "$($cfg.RepoUrl)/releases/tag/v$Version"
    MONIKER            = $cfg.WingetMoniker
}

$files = [ordered]@{
    'version.yaml'         = "$id.yaml"
    'installer.yaml'       = "$id.installer.yaml"
    'locale.en-US.yaml'    = "$id.locale.en-US.yaml"
    'locale.zh-CN.yaml'    = "$id.locale.zh-CN.yaml"
    'locale.ja-JP.yaml'    = "$id.locale.ja-JP.yaml"
}
New-Item -ItemType Directory -Path $versionDir -Force | Out-Null
foreach ($t in $files.Keys) {
    $text = Expand-Template -Text (Read-TextUtf8 (Join-Path $PSScriptRoot "templates\$t")) -Values $values -What "winget/templates/$t"
    $dest = Join-Path $versionDir $files[$t]
    Write-TextUtf8NoBom $dest $text
    Assert-NoToken $dest
}
Write-Host "winget    : $versionDir"
Write-Host "  zip     : $($values.INSTALLER_URL)"
Write-Host "  sha256  : $($values.INSTALLER_SHA256)"

if ($Validate) {
    $winget = Get-Command winget -ErrorAction SilentlyContinue
    $wingetPath = if ($winget) { $winget.Source } else { Join-Path $env:LOCALAPPDATA 'Microsoft\WindowsApps\winget.exe' }
    if (-not (Test-Path -LiteralPath $wingetPath)) {
        Write-Warning 'winget is not installed here; skipped `winget validate` (validate against the JSON schema instead).'
    } else {
        & $wingetPath validate --manifest $versionDir
        if ($LASTEXITCODE -ne 0) { throw "winget validate failed (exit $LASTEXITCODE)" }
    }
}

if (-not [string]::IsNullOrWhiteSpace($ZipOut)) {
    if (Test-Path -LiteralPath $ZipOut) { throw "Refusing to overwrite '$ZipOut'" }
    Add-Type -AssemblyName System.IO.Compression
    $root = [System.IO.Path]::GetFullPath($OutDir).TrimEnd('\') + '\'
    $fixedTime = New-Object System.DateTimeOffset(2000, 1, 1, 0, 0, 0, [System.TimeSpan]::Zero)
    $stream = [System.IO.File]::Open([System.IO.Path]::GetFullPath($ZipOut), [System.IO.FileMode]::CreateNew)
    try {
        $archive = New-Object System.IO.Compression.ZipArchive($stream, [System.IO.Compression.ZipArchiveMode]::Create)
        try {
            foreach ($f in @(Get-ChildItem -LiteralPath $versionDir -File | Sort-Object Name)) {
                $entryName = $f.FullName.Substring($root.Length).Replace('\', '/')
                $entry = $archive.CreateEntry($entryName, [System.IO.Compression.CompressionLevel]::Optimal)
                $entry.LastWriteTime = $fixedTime
                $es = $entry.Open()
                try {
                    $fs = [System.IO.File]::OpenRead($f.FullName)
                    try { $fs.CopyTo($es) } finally { $fs.Dispose() }
                } finally { $es.Dispose() }
            }
        } finally { $archive.Dispose() }
    } finally { $stream.Dispose() }
    Write-Host "  zip out : $ZipOut"
}
Write-Output $versionDir
