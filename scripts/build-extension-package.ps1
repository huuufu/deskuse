<#
.SYNOPSIS
    Build the package of the Chrome extension for the Chrome Web Store.

.DESCRIPTION
    The package holds the files of browser-extension\ as they are, except for one line: the store
    refuses a manifest with a "key", which gives the copy that chrome-install unpacks its fixed ID,
    and gives the extension an ID of its own.

        .\scripts\build-extension-package.ps1            # release-artifacts\deskuse-extension-<version>-store.zip
        .\scripts\build-extension-package.ps1 -Check     # build it in memory, check it, write nothing

    Both run the same checks first, on what no other test looks at and the store or Chrome would
    only complain about later:
      * the manifest, the version and the store's limits for the name and the description;
      * every file that is named exists, and every file in the folder is named somewhere;
      * every language has the texts and placeholders of the English one, and the scripts ask for no
        text that does not exist and leave none unused;
      * no script comes from outside of the package or is made from text (the store forbids both).

    The entries are sorted and carry a fixed date, so the same files give the same package, byte by
    byte. (Windows PowerShell 5.1 and PowerShell 7 compress differently; both work, on any system.)

.PARAMETER Check
    Check only. Writes nothing. The exit code is 1 when something is wrong.

.PARAMETER OutDir
    Output folder. Default: <repo>\release-artifacts (git-ignored).

.PARAMETER Source
    The folder of the extension. Default: <repo>\browser-extension.
#>
param(
    [switch]$Check,
    [string]$OutDir = "",
    [string]$Source = ""
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.IO.Compression

$repo = Split-Path $PSScriptRoot -Parent
if (-not $Source) { $Source = Join-Path $repo 'browser-extension' }
if (-not $OutDir) { $OutDir = Join-Path $repo 'release-artifacts' }

$utf8 = New-Object System.Text.UTF8Encoding $false
$problems = New-Object 'System.Collections.Generic.List[string]'
function Add-Problem([string]$text) { $problems.Add($text) }

# The files by their name in the package, in an order that does not depend on the system.
$root = (Resolve-Path -LiteralPath $Source).ProviderPath.TrimEnd('\', '/')
$files = @{}
foreach ($file in Get-ChildItem -LiteralPath $root -Recurse -File -Force) {
    $files[$file.FullName.Substring($root.Length + 1).Replace('\', '/')] = $file.FullName
}
$names = [string[]]@($files.Keys)
[Array]::Sort($names, [StringComparer]::Ordinal)
function Read-Text([string]$name) { return [System.IO.File]::ReadAllText($files[$name], $utf8) }

# ---- The manifest ---------------------------------------------------------------------------

if (-not $files.ContainsKey('manifest.json')) { throw "No manifest.json in $root" }
$manifestText = Read-Text 'manifest.json'
$manifest = $manifestText | ConvertFrom-Json
$version = [string]$manifest.version

if ($manifest.manifest_version -ne 3) { Add-Problem 'manifest.json: manifest_version is not 3' }
if ($version -notmatch '^\d{1,5}(\.\d{1,5}){0,3}$' -or @($version -split '\.' | Where-Object { [int]$_ -gt 65535 }).Count) {
    Add-Problem "manifest.json: '$version' is not a version that Chrome accepts"
}

# Only the line with the key goes. Reading the manifest and writing it anew would change all of it.
$keyLine = [regex]'(?m)^[ \t]*"key"[ \t]*:[ \t]*"[^"]*"[ \t]*,[ \t]*\r?\n'
if ($keyLine.Matches($manifestText).Count -ne 1) {
    Add-Problem 'manifest.json: "key" is expected once, on a line of its own that is not the last one'
}
$storeManifestText = $keyLine.Replace($manifestText, '')
$storeManifest = $storeManifestText | ConvertFrom-Json
$left = @($storeManifest.PSObject.Properties | ForEach-Object { $_.Name })
$expected = @($manifest.PSObject.Properties | ForEach-Object { $_.Name } | Where-Object { $_ -ne 'key' })
if (($left -join ',') -cne ($expected -join ',')) { Add-Problem "manifest.json: without the key it has '$($left -join ',')'" }

# ---- The files --------------------------------------------------------------------------------

$named = New-Object 'System.Collections.Generic.HashSet[string]'
function Add-Named([string]$name, [string]$by) {
    [void]$named.Add($name)
    if (-not $files.ContainsKey($name)) { Add-Problem "${by}: names '$name', which does not exist" }
}
[void]$named.Add('manifest.json')
Add-Named $manifest.background.service_worker 'manifest.json'
Add-Named $manifest.action.default_popup 'manifest.json'
foreach ($icons in $manifest.icons, $manifest.action.default_icon) {
    foreach ($icon in $icons.PSObject.Properties) { Add-Named $icon.Value 'manifest.json' }
}
Add-Named "_locales/$($manifest.default_locale)/messages.json" 'manifest.json'

$scripts = @($names | Where-Object { $_ -like '*.js' })
foreach ($name in $scripts) {
    $text = Read-Text $name
    foreach ($list in [regex]::Matches($text, 'files:\s*\[([^\]]*)\]')) {
        foreach ($file in [regex]::Matches($list.Groups[1].Value, "'([^']+)'")) { Add-Named $file.Groups[1].Value $name }
    }
    if ($text -match '\beval\s*\(|\bnew\s+Function\s*\(|\bimportScripts\s*\(|\bimport\s*\(|\b(inner|outer)HTML\b|\binsertAdjacentHTML\b|\bdocument\.write') {
        Add-Problem "${name}: '$($Matches[0])' makes code or HTML from text, or loads code"
    }
}
foreach ($name in @($names | Where-Object { $_ -like '*.html' })) {
    foreach ($link in [regex]::Matches((Read-Text $name), '\b(?:src|href)="([^"#]+)"')) {
        $target = $link.Groups[1].Value
        if ($target -match '^[a-z][a-z0-9+.-]*:|^//') { Add-Problem "${name}: loads or names '$target', which is not in the package" }
        else { Add-Named $target $name }
    }
}

# ---- The texts -------------------------------------------------------------------------------

$catalogs = @{}
foreach ($name in $names) {
    if ($name -match '^_locales/([^/]+)/messages\.json$') {
        [void]$named.Add($name)
        $catalogs[$Matches[1]] = Read-Text $name | ConvertFrom-Json
    }
}
$english = $catalogs['en']
if ($null -eq $english) { throw 'There is no _locales/en/messages.json' }
$keys = @($english.PSObject.Properties | ForEach-Object { $_.Name })
function Get-Placeholders($message) {
    $used = @([regex]::Matches([string]$message.message, '\$([A-Za-z0-9_@]+)\$') | ForEach-Object { $_.Groups[1].Value.ToLowerInvariant() })
    $declared = @()
    if ($null -ne $message.placeholders) { $declared = @($message.placeholders.PSObject.Properties | ForEach-Object { "$($_.Name.ToLowerInvariant())=$($_.Value.content)" }) }
    return "$(($used | Sort-Object -Unique) -join ',') of $(($declared | Sort-Object) -join ',')"
}
foreach ($locale in ($catalogs.Keys | Sort-Object)) {
    $catalog = $catalogs[$locale]
    $has = @($catalog.PSObject.Properties | ForEach-Object { $_.Name })
    foreach ($key in $keys) {
        if ($has -cnotcontains $key) { Add-Problem "_locales/${locale}: has no '$key'"; continue }
        if ([string]::IsNullOrWhiteSpace($catalog.$key.message)) { Add-Problem "_locales/${locale}: '$key' is empty" }
        if ((Get-Placeholders $catalog.$key) -cne (Get-Placeholders $english.$key)) { Add-Problem "_locales/${locale}: '$key' has other placeholders than the English text" }
    }
    foreach ($key in $has) { if ($keys -cnotcontains $key) { Add-Problem "_locales/${locale}: '$key' is not in English" } }
    if (([string]$catalog.extName.message).Length -gt 75) { Add-Problem "_locales/${locale}: the name is longer than the 75 characters the store takes" }
    if (([string]$catalog.extDescription.message).Length -gt 132) { Add-Problem "_locales/${locale}: the description is longer than the 132 characters the store takes" }
}

# The scripts name a text by its key, in quotes: right in the call, or, for what the page shows, as
# a key that begins with "live".
$quoted = New-Object 'System.Collections.Generic.HashSet[string]'
$asked = New-Object 'System.Collections.Generic.HashSet[string]'
foreach ($name in $scripts) {
    $text = Read-Text $name
    foreach ($word in [regex]::Matches($text, "'([A-Za-z]+)'")) { [void]$quoted.Add($word.Groups[1].Value) }
    foreach ($call in [regex]::Matches($text, "\b(?:getMessage|text)\('([A-Za-z]+)'|'(live[A-Z][A-Za-z]*)'")) {
        [void]$asked.Add($call.Groups[1].Value + $call.Groups[2].Value)
    }
}
foreach ($message in [regex]::Matches($manifestText, '__MSG_(\w+)__')) {
    [void]$quoted.Add($message.Groups[1].Value)
    [void]$asked.Add($message.Groups[1].Value)
}
foreach ($key in $asked) { if ($keys -cnotcontains $key) { Add-Problem "The text '$key' is used and does not exist" } }
foreach ($key in $keys) { if (-not $quoted.Contains($key)) { Add-Problem "The text '$key' is not used" } }

foreach ($name in $names) { if (-not $named.Contains($name)) { Add-Problem "'$name' is in the folder, and nothing names it" } }

# ---- The package -----------------------------------------------------------------------------

$stream = New-Object System.IO.MemoryStream
$zip = New-Object System.IO.Compression.ZipArchive($stream, [System.IO.Compression.ZipArchiveMode]::Create, $true)
foreach ($name in $names) {
    $bytes = if ($name -ceq 'manifest.json') { $utf8.GetBytes($storeManifestText) } else { [System.IO.File]::ReadAllBytes($files[$name]) }
    $entry = $zip.CreateEntry($name, [System.IO.Compression.CompressionLevel]::Optimal)
    $entry.LastWriteTime = New-Object System.DateTimeOffset(2000, 1, 1, 0, 0, 0, [TimeSpan]::Zero)
    $out = $entry.Open()
    $out.Write($bytes, 0, $bytes.Length)
    $out.Dispose()
}
$zip.Dispose()

# What is in it, read back.
$stream.Position = 0
$zip = New-Object System.IO.Compression.ZipArchive($stream, [System.IO.Compression.ZipArchiveMode]::Read, $true)
$packed = @($zip.Entries | ForEach-Object { $_.FullName })
if (($packed -join '|') -cne ($names -join '|')) { Add-Problem 'The package does not hold the files of the folder' }
$reader = New-Object System.IO.StreamReader($zip.GetEntry('manifest.json').Open(), $utf8)
if (($reader.ReadToEnd() | ConvertFrom-Json).PSObject.Properties['key']) { Add-Problem 'The manifest in the package still has the key' }
$reader.Dispose()
$zip.Dispose()

if ($problems.Count) {
    foreach ($problem in $problems) { Write-Host "  $problem" -ForegroundColor Red }
    Write-Host "$($problems.Count) problem(s) in $root" -ForegroundColor Red
    exit 1
}

$fileName = "deskuse-extension-$version-store.zip"
if ($Check) {
    Write-Host "OK: $fileName would hold $($names.Count) files in $($catalogs.Count) languages, $($stream.Length) bytes."
    exit 0
}
$folder = (New-Item -ItemType Directory -Force -Path $OutDir).FullName
$target = Join-Path $folder $fileName
[System.IO.File]::WriteAllBytes($target, $stream.ToArray())
Write-Host "$target"
Write-Host "  version $version, $($names.Count) files, $($stream.Length) bytes"
Write-Host "  SHA-256 $((Get-FileHash -LiteralPath $target -Algorithm SHA256).Hash.ToLowerInvariant())"
