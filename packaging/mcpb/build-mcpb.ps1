<#
.SYNOPSIS
    Assemble the MCP Bundle (.mcpb) for Windows from a release build folder.

.DESCRIPTION
    Bundle layout (a zip with forward-slash entry names, manifest.json at the root, as the
    official `mcpb pack` writes it):

        manifest.json                       packaging/mcpb/manifest.template.json, version injected
        icon.png                            assets/brand/icon-512.png (512x512)
        server/deskuse.exe                  from -BinDir
        server/deskuse-tsfunnel.exe         from -BinDir (kept next to the server, as in the zip)
        LICENSE.txt                         from -NoticesDir
        THIRD-PARTY-LICENSES-rust.txt       from -NoticesDir
        THIRD-PARTY-LICENSES-go.txt         from -NoticesDir

    Output: <OutDir>\deskuse-v<Version>-win64.mcpb. Entry order and times are fixed, so
    the same inputs give the same bytes on the same PowerShell/.NET version (Windows PowerShell
    5.1 and PowerShell 7 compress differently). The script deletes nothing and refuses to
    overwrite an existing output file.

    Validate the result with the official CLI (see packaging/README.md):
        npx --yes @anthropic-ai/mcpb@2.1.2 validate <unpacked>\manifest.json

.PARAMETER BinDir
    Folder that holds deskuse.exe and deskuse-tsfunnel.exe (the -OutDir of build-release.ps1).

.PARAMETER NoticesDir
    Folder that holds LICENSE.txt and THIRD-PARTY-LICENSES-rust.txt / -go.txt (the notices
    folder of the release workflow).

.PARAMETER Version
    Release version without the leading "v" (the tag is v<Version>).

.PARAMETER Repository
    "owner/name". Default: packaging/project.psd1.

.PARAMETER OutDir
    Folder for the .mcpb. Created if missing.

.PARAMETER AllowMissingNotices
    Local tests only: build even if a third-party notices file is missing (a warning is printed
    and the file is simply absent from the bundle). Never used by the release workflow.
#>
param(
    [Parameter(Mandatory)][string]$BinDir,
    [Parameter(Mandatory)][string]$NoticesDir,
    [Parameter(Mandatory)][string]$Version,
    [string]$Repository = '',
    [Parameter(Mandatory)][string]$OutDir,
    [switch]$AllowMissingNotices
)

. (Join-Path (Split-Path -Parent $PSScriptRoot) 'common.ps1')

Assert-ReleaseVersion $Version
$cfg = Get-PackagingConfig -Repository $Repository

$serverFiles = @('deskuse.exe', 'deskuse-tsfunnel.exe')
$noticeFiles = @('LICENSE.txt', 'THIRD-PARTY-LICENSES-rust.txt', 'THIRD-PARTY-LICENSES-go.txt')
$icon = Join-Path $script:RepoRoot 'assets\brand\icon-512.png'
$template = Join-Path $PSScriptRoot 'manifest.template.json'

foreach ($f in $serverFiles) {
    if (-not (Test-Path -LiteralPath (Join-Path $BinDir $f) -PathType Leaf)) { throw "Missing $f in -BinDir '$BinDir'" }
}
$size = Get-PngSize $icon
if ($null -eq $size -or $size.Width -ne 512 -or $size.Height -ne 512) { throw "Icon '$icon' must be a 512x512 PNG" }

$entries = New-Object 'System.Collections.Generic.List[object]'
foreach ($f in $serverFiles) { $entries.Add(@("server/$f", (Join-Path $BinDir $f))) }
foreach ($f in $noticeFiles) {
    $src = Join-Path $NoticesDir $f
    if (Test-Path -LiteralPath $src -PathType Leaf) {
        $entries.Add(@($f, $src))
    } elseif ($f -eq 'LICENSE.txt' -or -not $AllowMissingNotices) {
        throw "Missing $f in -NoticesDir '$NoticesDir'"
    } else {
        Write-Warning "LOCAL TEST BUILD: $f is missing and is NOT in this bundle. Do not publish it."
    }
}

New-Item -ItemType Directory -Path $OutDir -Force | Out-Null
$outFile = Join-Path ([System.IO.Path]::GetFullPath($OutDir)) "$($cfg.McpbName)-v$Version-win64.mcpb"
if (Test-Path -LiteralPath $outFile) { throw "Refusing to overwrite '$outFile'" }

$manifestText = Expand-Template -Text (Read-TextUtf8 $template) -What 'manifest.template.json' -Values @{
    VERSION    = $Version
    REPO_URL   = $cfg.RepoUrl
    DOCS_URL   = $cfg.DocsUrl
    ISSUES_URL = $cfg.IssuesUrl
}
$manifest = $manifestText | ConvertFrom-Json
if ($manifest.version -ne $Version -or $manifest.name -ne $cfg.McpbName) { throw 'manifest.json name/version do not match the inputs' }
if ($manifest.server.entry_point -ne 'server/deskuse.exe') { throw 'entry_point changed; update the file list in this script' }

Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem
$fixedTime = New-Object System.DateTimeOffset(2000, 1, 1, 0, 0, 0, [System.TimeSpan]::Zero)
$utf8 = New-Object System.Text.UTF8Encoding($false)

$stream = [System.IO.File]::Open($outFile, [System.IO.FileMode]::CreateNew)
try {
    $zip = New-Object System.IO.Compression.ZipArchive($stream, [System.IO.Compression.ZipArchiveMode]::Create)
    try {
        $all = @(@('manifest.json', $null), @('icon.png', $icon)) + $entries.ToArray()
        foreach ($pair in $all) {
            $name = [string]$pair[0]
            $entry = $zip.CreateEntry($name, [System.IO.Compression.CompressionLevel]::Optimal)
            $entry.LastWriteTime = $fixedTime
            $es = $entry.Open()
            try {
                if ($null -eq $pair[1]) {
                    $bytes = $utf8.GetBytes(($manifestText -replace "`r`n", "`n"))
                    $es.Write($bytes, 0, $bytes.Length)
                } else {
                    $fs = [System.IO.File]::OpenRead([string]$pair[1])
                    try { $fs.CopyTo($es) } finally { $fs.Dispose() }
                }
            } finally { $es.Dispose() }
        }
    } finally { $zip.Dispose() }
} finally { $stream.Dispose() }

# Read it back: manifest at the root, forward slashes only, every file present with its size.
$check = [System.IO.Compression.ZipFile]::OpenRead($outFile)
try {
    $names = @($check.Entries | ForEach-Object FullName)
    if ($names -notcontains 'manifest.json') { throw 'manifest.json is not at the root of the bundle' }
    if (@($names | Where-Object { $_ -match '\\' }).Count -gt 0) { throw 'Backslash in a zip entry name' }
    foreach ($pair in $entries) {
        $e = $check.GetEntry([string]$pair[0])
        if ($null -eq $e -or $e.Length -ne (Get-Item -LiteralPath ([string]$pair[1])).Length) { throw "Bundle entry $($pair[0]) is missing or has the wrong size" }
    }
} finally { $check.Dispose() }

Write-Host "MCPB      : $outFile"
Write-Host "SHA-256   : $(Get-Sha256Lower $outFile)"
Write-Host "Entries   : $($names -join ', ')"
Write-Output $outFile
