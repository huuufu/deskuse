<#
.SYNOPSIS
    Build the .mcpb and render the MCP Registry, winget and Scoop files for one release.

.DESCRIPTION
    Used by .github/workflows/release.yml after the license notices were added to the zip,
    and by maintainers to reproduce a release's packaging files locally. Writes into
    -ReleaseDir, next to the final zip:

        deskuse-v<Version>-win64.mcpb           MCP Bundle (packaging/mcpb)
        server.json                             MCP Registry entry (packaging/registry)
        deskuse.json                            Scoop manifest (packaging/scoop)
        winget-manifests-v<Version>.zip         winget manifests tree (packaging/winget)

    and the unzipped winget tree into -WorkDir. Every hash is computed from the files on disk;
    nothing is submitted or uploaded.

.PARAMETER BuildDir
    -OutDir of scripts/build-release.ps1 (deskuse.exe, deskuse-tsfunnel.exe).

.PARAMETER NoticesDir
    Folder with LICENSE.txt, THIRD-PARTY-LICENSES-rust.txt and THIRD-PARTY-LICENSES-go.txt.

.PARAMETER ReleaseDir
    Folder with the final DeskUse-v<Version>-win64-universal.zip. Outputs go here.

.PARAMETER WorkDir
    Scratch folder for the winget tree (must not contain this version's tree yet).
#>
param(
    [Parameter(Mandatory)][string]$BuildDir,
    [Parameter(Mandatory)][string]$NoticesDir,
    [Parameter(Mandatory)][string]$ReleaseDir,
    [Parameter(Mandatory)][string]$WorkDir,
    [Parameter(Mandatory)][string]$Version,
    [string]$Repository = '',
    [string]$ReleaseDate = '',
    [switch]$AllowMissingNotices,
    [switch]$ValidateWinget
)

. (Join-Path $PSScriptRoot 'common.ps1')

Assert-ReleaseVersion $Version
$cfg = Get-PackagingConfig -Repository $Repository
$zip = Get-ReleaseZip $ReleaseDir $Version
Write-Host "Repository: $($cfg.Repository)   version: $Version   zip: $($zip.Name)" -ForegroundColor Cyan

$mcpb = & (Join-Path $PSScriptRoot 'mcpb\build-mcpb.ps1') -BinDir $BuildDir -NoticesDir $NoticesDir -Version $Version -Repository $cfg.Repository -OutDir $ReleaseDir -AllowMissingNotices:$AllowMissingNotices
$mcpb = @($mcpb)[-1]

& (Join-Path $PSScriptRoot 'registry\render-server-json.ps1') -McpbPath $mcpb -Version $Version -Repository $cfg.Repository -OutFile (Join-Path $ReleaseDir 'server.json') | Out-Null

& (Join-Path $PSScriptRoot 'scoop\render-scoop.ps1') -ZipPath $zip.FullName -Version $Version -Repository $cfg.Repository -OutFile (Join-Path $ReleaseDir "$($cfg.ScoopAppName).json") | Out-Null

& (Join-Path $PSScriptRoot 'winget\render-winget.ps1') -ZipPath $zip.FullName -Version $Version -ReleaseDate $ReleaseDate -Repository $cfg.Repository -OutDir $WorkDir -ZipOut (Join-Path $ReleaseDir "winget-manifests-v$Version.zip") -Validate:$ValidateWinget | Out-Null

Write-Host 'Packaging files:' -ForegroundColor Green
foreach ($name in @((Split-Path -Leaf $mcpb), 'server.json', "$($cfg.ScoopAppName).json", "winget-manifests-v$Version.zip")) {
    $p = Join-Path $ReleaseDir $name
    Write-Host ("  {0}  {1}" -f (Get-Sha256Lower $p), $name)
}
