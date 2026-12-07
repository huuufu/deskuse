<#
.SYNOPSIS
    Shared helpers for the packaging scripts. Dot-source it: . "$PSScriptRoot\..\common.ps1"

.DESCRIPTION
    Templates mark the values a script fills in as @@NAME@@ (upper case, digits, underscore).
    That form cannot clash with the literal ${__dirname} of MCPB or the $version / $baseurl
    variables of Scoop, which must stay in the rendered files. Expand-Template refuses to
    return text that still contains a token, so nothing half-rendered is ever written.

    Works in Windows PowerShell 5.1 and PowerShell 7. Keep this file ASCII.
#>

Set-StrictMode -Version 3.0
$ErrorActionPreference = 'Stop'

$script:PackagingRoot = $PSScriptRoot
$script:RepoRoot = Split-Path -Parent $PSScriptRoot
$script:Utf8NoBom = New-Object System.Text.UTF8Encoding($false)
$script:TokenPattern = '@@[A-Z0-9_]+@@'

function Get-PackagingConfig {
    param([string]$Repository = '')
    $data = Import-PowerShellDataFile -LiteralPath (Join-Path $script:PackagingRoot 'project.psd1')
    $repo = if ([string]::IsNullOrWhiteSpace($Repository)) { [string]$data.Repository } else { $Repository.Trim() }
    if ($repo -notmatch '^([A-Za-z0-9](?:[A-Za-z0-9-]{0,38}))/([A-Za-z0-9._-]{1,100})$') {
        throw "Repository must be 'owner/name' (GitHub form); got '$repo'"
    }
    $owner = $Matches[1]
    $name = $Matches[2]
    $docs = [string]$data.DocsUrl
    if ([string]::IsNullOrWhiteSpace($docs)) {
        $docs = "https://$($owner.ToLowerInvariant()).github.io/$name/"
    }
    if ($docs -notmatch '^https://[^\s"]+/$') { throw "DocsUrl must be an https URL ending in '/'; got '$docs'" }
    return [pscustomobject]@{
        Repository       = $repo
        Owner            = $owner
        Name             = $name
        RepoUrl          = "https://github.com/$repo"
        IssuesUrl        = "https://github.com/$repo/issues"
        DocsUrl          = $docs
        RegistryName     = "io.github.$owner/$name"
        ProductName      = [string]$data.ProductName
        Publisher        = [string]$data.Publisher
        McpbName         = [string]$data.McpbName
        ScoopAppName     = [string]$data.ScoopAppName
        WingetIdentifier = [string]$data.WingetIdentifier
        WingetMoniker    = [string]$data.WingetMoniker
    }
}

function Assert-ReleaseVersion([string]$Version) {
    # Semantic version without the leading "v" (the tag is v<version>).
    if ($Version -notmatch '^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(-[0-9A-Za-z.-]+)?$') {
        throw "Version must be a semantic version without a leading 'v' (for example 2.0.0); got '$Version'"
    }
}

function Get-Sha256Lower([string]$Path) {
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Read-TextUtf8([string]$Path) {
    return [System.IO.File]::ReadAllText($Path, $script:Utf8NoBom)
}

# Writes UTF-8 without BOM and with LF line ends, whatever the template's checkout used.
function Write-TextUtf8NoBom([string]$Path, [string]$Text) {
    $dir = Split-Path -Parent $Path
    if ($dir -and -not (Test-Path -LiteralPath $dir)) { New-Item -ItemType Directory -Path $dir -Force | Out-Null }
    $normalized = $Text -replace "`r`n", "`n"
    [System.IO.File]::WriteAllText($Path, $normalized, $script:Utf8NoBom)
}

# Replaces @@KEY@@ for every key of $Values and fails if any token is left.
# Values are restricted to characters that need no escaping in JSON or plain YAML scalars
# (URLs, versions, hashes, dates), so a value can never break the file it is put into.
function Expand-Template {
    param(
        [Parameter(Mandatory)][string]$Text,
        [Parameter(Mandatory)][hashtable]$Values,
        [string]$What = 'template'
    )
    $out = $Text
    foreach ($key in $Values.Keys) {
        if ($key -notmatch '^[A-Z0-9_]+$') { throw "Bad token name '$key'" }
        $value = [string]$Values[$key]
        if ([string]::IsNullOrEmpty($value)) { throw "Value for @@$key@@ is empty ($What)" }
        if ($value -notmatch '^[A-Za-z0-9._~:/+%$-]+$') {
            throw "Value for @@$key@@ contains characters that are not allowed in a token value ($What): '$value'"
        }
        $out = $out.Replace("@@$key@@", $value)
    }
    $left = @([regex]::Matches($out, $script:TokenPattern) | ForEach-Object { $_.Value } | Select-Object -Unique)
    if ($left.Count -gt 0) {
        throw "Unreplaced token(s) in ${What}: $($left -join ', ')"
    }
    return $out
}

function Assert-NoToken([string]$Path) {
    $text = Read-TextUtf8 $Path
    $m = [regex]::Match($text, $script:TokenPattern)
    if ($m.Success) { throw "Unreplaced token '$($m.Value)' in $Path" }
}

function Assert-AssetFileName([string]$FileName) {
    if ($FileName -notmatch '^[A-Za-z0-9._+-]+$') { throw "Release asset name '$FileName' has characters that would need URL escaping" }
}

function Get-ReleaseAssetUrl($Config, [string]$Version, [string]$FileName) {
    Assert-ReleaseVersion $Version
    Assert-AssetFileName $FileName
    return "https://github.com/$($Config.Repository)/releases/download/v$Version/$FileName"
}

# The universal zip written by scripts/build-release.ps1 (name: DeskUse-v<version>-win64-universal.zip).
function Get-ReleaseZip([string]$Dir, [string]$Version) {
    $name = "DeskUse-v$Version-win64-universal.zip"
    $path = Join-Path $Dir $name
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
        $found = @(Get-ChildItem -LiteralPath $Dir -Filter '*.zip' -File -ErrorAction SilentlyContinue | ForEach-Object Name) -join ', '
        throw "Expected the release zip '$name' in '$Dir'; found: $found. If scripts/build-release.ps1 changed the name, update Get-ReleaseZip in packaging/common.ps1."
    }
    return Get-Item -LiteralPath $path
}

# Width and height from a PNG header (IHDR), or $null if the file is not a PNG.
function Get-PngSize([string]$Path) {
    $bytes = [System.IO.File]::ReadAllBytes($Path)
    if ($bytes.Length -lt 24) { return $null }
    $sig = @(0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A)
    for ($i = 0; $i -lt 8; $i++) { if ($bytes[$i] -ne $sig[$i]) { return $null } }
    $w = ([int]$bytes[16] -shl 24) -bor ([int]$bytes[17] -shl 16) -bor ([int]$bytes[18] -shl 8) -bor [int]$bytes[19]
    $h = ([int]$bytes[20] -shl 24) -bor ([int]$bytes[21] -shl 16) -bor ([int]$bytes[22] -shl 8) -bor [int]$bytes[23]
    return [pscustomobject]@{ Width = $w; Height = $h }
}
