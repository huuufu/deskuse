<#
.SYNOPSIS
    Render server.json for the official MCP Registry from a built .mcpb.

.DESCRIPTION
    Fills packaging/registry/server.template.json (schema 2025-12-11) with the version, the
    GitHub release URL of the .mcpb and its SHA-256, then checks the rules the registry's
    MCPB validator applies (internal/validators/registries/mcpb.go) and the official-registry
    limits, offline:
      * name io.github.<owner>/<name>, matching the repository;
      * description 1-100 characters;
      * identifier: https, host github.com, a releases/download URL, contains "mcp";
      * fileSha256: 64 lowercase hex characters, equal to the .mcpb on disk;
      * no registryBaseUrl; version is not a range and not "latest".
    The registry additionally checks, at publish time, that the URL answers (so publish only
    after the GitHub release exists). This script sends nothing anywhere.

.PARAMETER McpbPath
    The .mcpb built by packaging/mcpb/build-mcpb.ps1. Its file name becomes the asset name.

.PARAMETER Version
    Release version without the leading "v".

.PARAMETER Repository
    "owner/name". Default: packaging/project.psd1.

.PARAMETER OutFile
    Where to write server.json. Refuses to overwrite.
#>
param(
    [Parameter(Mandatory)][string]$McpbPath,
    [Parameter(Mandatory)][string]$Version,
    [string]$Repository = '',
    [Parameter(Mandatory)][string]$OutFile
)

. (Join-Path (Split-Path -Parent $PSScriptRoot) 'common.ps1')

Assert-ReleaseVersion $Version
$cfg = Get-PackagingConfig -Repository $Repository
$mcpb = Get-Item -LiteralPath $McpbPath
if ($mcpb.Extension -ne '.mcpb') { throw "Expected a .mcpb file, got '$($mcpb.Name)'" }
if (Test-Path -LiteralPath $OutFile) { throw "Refusing to overwrite '$OutFile'" }

$hash = Get-Sha256Lower $mcpb.FullName
$url = Get-ReleaseAssetUrl $cfg $Version $mcpb.Name
$iconUrl = "https://raw.githubusercontent.com/$($cfg.Repository)/v$Version/assets/brand/icon-512.png"

$text = Expand-Template -Text (Read-TextUtf8 (Join-Path $PSScriptRoot 'server.template.json')) -What 'server.template.json' -Values @{
    REGISTRY_NAME = $cfg.RegistryName
    REPO_URL      = $cfg.RepoUrl
    DOCS_URL      = $cfg.DocsUrl
    ICON_URL      = $iconUrl
    VERSION       = $Version
    MCPB_URL      = $url
    MCPB_SHA256   = $hash
}

# Offline checks that mirror the official registry's validation.
$j = $text | ConvertFrom-Json
$problems = New-Object 'System.Collections.Generic.List[string]'
if ($j.'$schema' -ne 'https://static.modelcontextprotocol.io/schemas/2025-12-11/server.schema.json') { $problems.Add('$schema is not the 2025-12-11 schema') }
if ($j.name -notmatch '^[a-zA-Z0-9.-]+/[a-zA-Z0-9._-]+$' -or $j.name.Length -gt 200) { $problems.Add("name '$($j.name)' does not match the schema pattern") }
if (-not $j.name.StartsWith("io.github.$($cfg.Owner)/")) { $problems.Add('name must start with io.github.<owner>/ for GitHub authentication') }
if ($j.description.Length -lt 1 -or $j.description.Length -gt 100) { $problems.Add("description is $($j.description.Length) characters (limit 100)") }
if ($j.title.Length -gt 100) { $problems.Add('title over 100 characters') }
foreach ($p in @($j.packages)) {
    if ($p.registryType -ne 'mcpb') { $problems.Add("unexpected registryType '$($p.registryType)'") }
    if ($p.PSObject.Properties.Name -contains 'registryBaseUrl') { $problems.Add('MCPB packages must not have registryBaseUrl') }
    $u = [System.Uri]$p.identifier
    if ($u.Scheme -ne 'https' -or $u.Host -ne 'github.com') { $problems.Add('identifier must be an https://github.com/ URL') }
    if ($u.AbsolutePath -notmatch '^/[^/]+/[^/]+/releases/download/[^/]+/[^/]+$') { $problems.Add('identifier is not a GitHub release asset URL') }
    if ($p.identifier.ToLowerInvariant() -notmatch 'mcp') { $problems.Add("identifier must contain 'mcp'") }
    if ($p.fileSha256 -cnotmatch '^[a-f0-9]{64}$') { $problems.Add('fileSha256 must be 64 lowercase hex characters') }
    if ($p.fileSha256 -ne $hash) { $problems.Add('fileSha256 does not match the .mcpb') }
    if ($p.version -match '^[\^~<>=]|\*|\.x$|^latest$') { $problems.Add("package version '$($p.version)' looks like a range") }
    if ($p.transport.type -ne 'stdio') { $problems.Add('transport must be stdio') }
}
if ($problems.Count -gt 0) { throw "server.json failed the registry checks:`n  - $($problems -join "`n  - ")" }

Write-TextUtf8NoBom $OutFile $text
Assert-NoToken $OutFile
Write-Host "server.json : $OutFile"
Write-Host "  name      : $($j.name)"
Write-Host "  package   : $url"
Write-Host "  sha256    : $hash"
Write-Output (Get-Item -LiteralPath $OutFile).FullName
