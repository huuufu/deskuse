<#
.SYNOPSIS
    Build a distributable DeskUse bundle (deskuse.exe + tsnet sidecar + scripts + zip).

.DESCRIPTION
    The UI language is chosen at runtime, so ONE universal build serves every language:

        .\scripts\build-release.ps1                      # universal: English + every locale in locales\

    A single-locale build embeds English (always present: default, fallback and the only language
    the AI model sees) plus only the locales you name, and is verified to contain no text of any
    other locale catalog:

        .\scripts\build-release.ps1 -Locales ja          # English + Japanese only
        .\scripts\build-release.ps1 -Locales en          # English only
        .\scripts\build-release.ps1 -Locales ja,zh-CN    # same content as the universal build today

    Safety rules of this script:
      * It never stops, kills or restarts any process. If something is running from the output
        folder, it stops with an error instead.
      * It never writes outside -OutDir (plus cargo's target dir and a temp folder), and refuses
        the legacy production folders dist\ and dist-zh\.
      * It only empties an output folder that it created itself (marker file) or that is empty.
      * Tests run with DESKUSE_DATA_DIR and GEMINI_WINUSE_DATA_DIR pointing at a temp folder,
        never at the live %LOCALAPPDATA%\DeskUse or %LOCALAPPDATA%\GeminiWinUse data.
      * A build whose deskuse.exe or deskuse-tsfunnel.exe needs a C/C++ runtime DLL that is
        not part of Windows (for example VCRUNTIME140.dll) fails: the C runtime is linked
        statically, and the import table of both files is checked.

.PARAMETER Locales
    "all" (default) or a comma-separated list of locale tags from locales\*.json ("en" = none extra).

.PARAMETER OutDir
    Output folder. Default: <repo>\release-artifacts\<universal|tags> (git-ignored).

.PARAMETER SkipChecks
    Skip `cargo clippy -D warnings` and `cargo test` (the release build and binary scans still run).

.PARAMETER SidecarExe
    Use this prebuilt deskuse-tsfunnel.exe instead of building the Go sidecar.

.PARAMETER SelfTest
    Run the checks of this script's own helper functions (version lookup, locale scan rules,
    checksum format, readme list, import-table reader) and exit. Builds nothing and writes
    nothing but two temp files.
#>
param(
    [string]$Locales = "all",
    [string]$OutDir = "",
    [switch]$SkipChecks,
    [string]$SidecarExe = "",
    [switch]$SelfTest
)

$ErrorActionPreference = 'Stop'

# ---------------------------------------------------------------------------------------------
# Helper functions without side effects (checked by -SelfTest)
# ---------------------------------------------------------------------------------------------

# The release version is the `version` key of the [workspace.package] table of the root
# Cargo.toml. Other tables can have a `version` key of their own, and can come first.
function Get-WorkspacePackageVersion([string]$cargoTomlText) {
    $inTable = $false
    foreach ($line in ($cargoTomlText -split "`r?`n")) {
        $trimmed = $line.Trim()
        if ($trimmed -match '^\[\[?\s*([^\]]+?)\s*\]\]?\s*(#.*)?$') {
            $inTable = ($Matches[1] -ceq 'workspace.package')
            continue
        }
        if ($inTable -and $trimmed -match '^version\s*=\s*"([^"]+)"') {
            return $Matches[1]
        }
    }
    return $null
}

# Lowercase hex, the form `sha256sum` prints and most verification guides show.
function Get-Sha256Lower([string]$path) {
    return (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant()
}

# Readme files a bundle is expected to carry: English always, plus one per selected locale
# (scripts\README_<LANGUAGE>.txt, language = first part of the locale tag, e.g. zh-CN -> ZH).
function Get-ExpectedReadmeNames([string[]]$selectedTags) {
    $names = @("README_EN.txt")
    foreach ($tag in $selectedTags) {
        if ([string]::IsNullOrWhiteSpace($tag)) { continue }
        $name = "README_" + ($tag -split '-')[0].ToUpperInvariant() + ".txt"
        if ($names -notcontains $name) { $names += $name }
    }
    return $names
}

# Which texts of a locale catalog that was left out of the build can prove, by their absence
# from the binary, that the catalog is really not compiled in.
#   Own    = texts that no embedded catalog has (the catalog's own translations).
#   Probes = the own texts that are specific enough to search for:
#            * not part of a text every build contains anyway ($EmbeddedText: the embedded
#              catalogs and the default policy; for plain-ASCII texts also $SourceText, the
#              project's own sources, because a Latin-script phrase can occur there);
#            * 4+ characters if the text has a non-ASCII character, 12+ characters if it is
#              plain ASCII (short Latin words such as "Menu" occur in any binary).
# The rule does not depend on the script of the language: a Latin-script catalog is checked
# through its longer phrases, a CJK or Cyrillic catalog through nearly all of its texts.
function Get-LocaleProbeSet {
    param(
        [string[]]$Values,
        [string[]]$EmbeddedValues,
        [string]$EmbeddedText,
        [string]$SourceText
    )
    $embedded = New-Object 'System.Collections.Generic.HashSet[string]' -ArgumentList (, [System.StringComparer]::Ordinal)
    foreach ($v in $EmbeddedValues) { if ($null -ne $v) { [void]$embedded.Add($v) } }
    $seen = New-Object 'System.Collections.Generic.HashSet[string]' -ArgumentList (, [System.StringComparer]::Ordinal)
    $own = New-Object 'System.Collections.Generic.List[string]'
    $probes = New-Object 'System.Collections.Generic.List[string]'
    foreach ($value in $Values) {
        if ([string]::IsNullOrWhiteSpace($value)) { continue }
        if (-not $seen.Add($value)) { continue }
        if ($embedded.Contains($value)) { continue }
        $own.Add($value)
        $isAscii = ($value -notmatch '[^\x00-\x7F]')
        $minLength = if ($isAscii) { 12 } else { 4 }
        if ($value.Length -lt $minLength) { continue }
        if (-not [string]::IsNullOrEmpty($EmbeddedText) -and $EmbeddedText.Contains($value)) { continue }
        if ($isAscii -and -not [string]::IsNullOrEmpty($SourceText) -and $SourceText.Contains($value)) { continue }
        $probes.Add($value)
    }
    return [pscustomobject]@{ Own = $own.ToArray(); Probes = $probes.ToArray() }
}

# How to judge a scan that found none of the probes in the binary:
#   'verified'   - enough probes were searched;
#   'nothing'    - the catalog has no text of its own, so there is nothing to find;
#   'unverified' - it has own texts but none is specific enough (a tiny or very terse catalog):
#                  reported as a warning, because the scan proves nothing either way;
#   'untrusted'  - a full catalog (40+ own texts) gave fewer than 20 probes: the scan itself is
#                  suspect (wrong encoding, changed catalog format), so the build stops.
function Get-LocaleScanVerdict([int]$ownCount, [int]$probeCount) {
    if ($ownCount -eq 0) { return 'nothing' }
    if ($probeCount -eq 0) { return 'unverified' }
    if ($ownCount -ge 40 -and $probeCount -lt 20) { return 'untrusted' }
    return 'verified'
}

# Names of the DLLs a PE file (exe or dll, 32 or 64 bit) loads at start (import directory) or on
# first use (delay-import directory), as written in the file.
function Get-PeImportedDlls([string]$path) {
    $bytes = [System.IO.File]::ReadAllBytes($path)
    if ($bytes.Length -lt 0x40 -or $bytes[0] -ne 0x4D -or $bytes[1] -ne 0x5A) { throw "Not a PE file (no MZ header): $path" }
    $pe = [int][System.BitConverter]::ToUInt32($bytes, 0x3C)
    if ($pe + 24 -gt $bytes.Length -or [System.BitConverter]::ToUInt32($bytes, $pe) -ne 0x4550) { throw "Not a PE file (no PE signature): $path" }
    $sectionCount = [int][System.BitConverter]::ToUInt16($bytes, $pe + 6)
    $optionalSize = [int][System.BitConverter]::ToUInt16($bytes, $pe + 20)
    $opt = $pe + 24
    $magic = [System.BitConverter]::ToUInt16($bytes, $opt)
    if ($magic -eq 0x20B) {
        $imageBase = [System.BitConverter]::ToUInt64($bytes, $opt + 24)
        $dirs = $opt + 112
    } elseif ($magic -eq 0x10B) {
        $imageBase = [uint64][System.BitConverter]::ToUInt32($bytes, $opt + 28)
        $dirs = $opt + 96
    } else {
        throw "Unknown PE optional-header type 0x$($magic.ToString('x')): $path"
    }
    $dirCount = [int][System.BitConverter]::ToUInt32($bytes, $dirs - 4)
    $sections = @()
    $sectionTable = $opt + $optionalSize
    for ($i = 0; $i -lt $sectionCount; $i++) {
        $s = $sectionTable + 40 * $i
        $virtualSize = [System.BitConverter]::ToUInt32($bytes, $s + 8)
        $rawSize = [System.BitConverter]::ToUInt32($bytes, $s + 16)
        $sections += [pscustomobject]@{
            Start = [uint64][System.BitConverter]::ToUInt32($bytes, $s + 12)
            Size  = [uint64][System.Math]::Max($virtualSize, $rawSize)
            Raw   = [uint64][System.BitConverter]::ToUInt32($bytes, $s + 20)
        }
    }
    $toOffset = {
        param([uint64]$rva)
        foreach ($section in $sections) {
            if ($rva -ge $section.Start -and $rva -lt ($section.Start + $section.Size)) {
                return [int]($rva - $section.Start + $section.Raw)
            }
        }
        throw "PE address 0x$($rva.ToString('x')) is in no section: $path"
    }
    $readName = {
        param([uint64]$rva)
        $start = & $toOffset $rva
        $end = $start
        while ($end -lt $bytes.Length -and $bytes[$end] -ne 0) { $end++ }
        return [System.Text.Encoding]::ASCII.GetString($bytes, $start, $end - $start)
    }
    $names = New-Object 'System.Collections.Generic.List[string]'
    # Data directory 1: import descriptors of 20 bytes, DLL name address at +12, zero entry ends.
    if ($dirCount -gt 1) {
        $rva = [System.BitConverter]::ToUInt32($bytes, $dirs + 8)
        if ($rva -ne 0) {
            $o = & $toOffset $rva
            while ($true) {
                $allZero = $true
                for ($k = 0; $k -lt 20; $k++) { if ($bytes[$o + $k] -ne 0) { $allZero = $false; break } }
                if ($allZero) { break }
                $names.Add((& $readName ([uint64][System.BitConverter]::ToUInt32($bytes, $o + 12))))
                $o += 20
            }
        }
    }
    # Data directory 13: delay-import descriptors of 32 bytes, DLL name at +4 (an address
    # relative to the image when attribute bit 0 is set, an absolute address in old files).
    if ($dirCount -gt 13) {
        $rva = [System.BitConverter]::ToUInt32($bytes, $dirs + 8 * 13)
        if ($rva -ne 0) {
            $o = & $toOffset $rva
            while ($true) {
                $allZero = $true
                for ($k = 0; $k -lt 32; $k++) { if ($bytes[$o + $k] -ne 0) { $allZero = $false; break } }
                if ($allZero) { break }
                $nameAddress = [uint64][System.BitConverter]::ToUInt32($bytes, $o + 4)
                if (([System.BitConverter]::ToUInt32($bytes, $o) -band 1) -eq 0) { $nameAddress = $nameAddress - $imageBase }
                $names.Add((& $readName $nameAddress))
                $o += 32
            }
        }
    }
    return $names.ToArray()
}

# True for a C/C++ runtime DLL that Windows does not ship: the Visual C++ Redistributable
# (vcruntime140.dll, msvcp140.dll, older msvcr120.dll ...), its OpenMP, concurrency, MFC and ATL
# parts, the debug C runtime, and the MinGW runtime. A release must not depend on any of them,
# because the project promises that no runtime has to be installed.
# Part of Windows and therefore fine: msvcrt.dll, ucrtbase.dll and the api-ms-win-crt-* names
# of the Universal C Runtime (Windows 10 and later).
function Test-NonSystemRuntimeDll([string]$dllName) {
    return ($dllName -match '^(vcruntime\d|msvcp\d|msvcr\d|vcomp\d|concrt\d|vccorlib\d|mfc\d|atl\d|ucrtbased|libgcc|libstdc\+\+|libwinpthread)')
}

# Stop the build if $path imports a runtime DLL that Windows does not ship; otherwise print
# what it imports, so the person releasing sees the list.
function Assert-NoNonSystemRuntimeImport([string]$path) {
    $imports = @(Get-PeImportedDlls $path)
    $leaf = Split-Path -Leaf $path
    if ($imports.Count -eq 0) {
        throw "Import-table check of '$path' found no imported DLL at all; refusing to trust the check."
    }
    $foreign = @($imports | Where-Object { Test-NonSystemRuntimeDll $_ })
    if ($foreign.Count -gt 0) {
        throw "Release binary '$path' needs a runtime that is not part of Windows: $($foreign -join ', '). The C runtime must be linked statically (-C target-feature=+crt-static; see .cargo\config.toml and the rustflags this script passes)."
    }
    Write-Host "  - $leaf imports $($imports.Count) DLLs, none from a runtime that has to be installed: $((@($imports | Sort-Object)) -join ', ')" -ForegroundColor Green
}

# The first of $markers that occurs in the file at $path, or $null. The file is searched as
# UTF-8 text and as UTF-16LE text: Windows APIs and many libraries keep paths as UTF-16, and
# such a string does not show up in a UTF-8 reading. UTF-16 text can start at an even or an
# odd offset, so both are decoded. The comparison is exact (ordinal), as for the UTF-8 scan.
function Find-PathLeakMarker([string]$path, [string[]]$markers) {
    $bytes = [System.IO.File]::ReadAllBytes($path)
    $views = New-Object 'System.Collections.Generic.List[string]'
    $views.Add([System.Text.Encoding]::UTF8.GetString($bytes))
    $views.Add([System.Text.Encoding]::Unicode.GetString($bytes))
    if ($bytes.Length -gt 1) {
        $views.Add([System.Text.Encoding]::Unicode.GetString($bytes, 1, $bytes.Length - 1))
    }
    foreach ($marker in $markers) {
        if ([string]::IsNullOrWhiteSpace($marker)) { continue }
        foreach ($view in $views) {
            if ($view.Contains($marker)) { return $marker }
        }
    }
    return $null
}

if ($SelfTest) {
    $script:selfTestFailures = New-Object 'System.Collections.Generic.List[string]'
    $script:selfTestCount = 0
    function Assert-Same($expected, $actual, [string]$what) {
        $script:selfTestCount++
        $e = [string]::Join('|', @($expected))
        $a = [string]::Join('|', @($actual))
        if ($e -cne $a) { $script:selfTestFailures.Add("${what}: expected '$e', got '$a'") }
    }

    # Version: only [workspace.package] counts, wherever other `version` keys are.
    $toml = "[workspace]`nmembers = []`n`n[workspace.metadata.x]`nversion = `"9.9.9`"`n`n[workspace.package]`nedition = `"2021`"`nversion = `"2.3.4`"   # release`n`n[workspace.dependencies]`nversion = `"0.0.1`"`nfoo = { version = `"1`" }`n"
    Assert-Same '2.3.4' (Get-WorkspacePackageVersion $toml) 'version of [workspace.package]'
    Assert-Same '2.3.4' (Get-WorkspacePackageVersion ($toml -replace "`n", "`r`n")) 'version with CRLF line ends'
    Assert-Same '' (Get-WorkspacePackageVersion "[package]`nversion = `"1.0.0`"`n") 'no [workspace.package] table'
    Assert-Same '' (Get-WorkspacePackageVersion "[workspace.package]`nedition = `"2021`"`n[package]`nversion = `"1.0.0`"`n") 'version key of a later table is not used'
    $realToml = Join-Path (Split-Path -Parent $PSScriptRoot) 'Cargo.toml'
    if (Test-Path -LiteralPath $realToml) {
        $realVersion = Get-WorkspacePackageVersion ([System.IO.File]::ReadAllText($realToml, [System.Text.Encoding]::UTF8))
        Assert-Same 'True' ([bool]($realVersion -match '^\d+\.\d+\.\d+')) "version of the real Cargo.toml ('$realVersion')"
    }

    # Checksums are lowercase hex.
    $tmp = Join-Path ([System.IO.Path]::GetTempPath()) ("winuse_selftest_" + [System.Guid]::NewGuid().ToString("N") + ".txt")
    [System.IO.File]::WriteAllBytes($tmp, [System.Text.Encoding]::ASCII.GetBytes("abc"))
    try {
        Assert-Same 'ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad' (Get-Sha256Lower $tmp) 'SHA-256 of "abc" in lowercase'
    } finally {
        Remove-Item -LiteralPath $tmp -Force -ErrorAction SilentlyContinue
    }

    # Path-leak scan: a marker is found as UTF-8 and as UTF-16LE at either byte alignment.
    $leakMarker = 'D:\build\agent-7\'
    $leakTmp = Join-Path ([System.IO.Path]::GetTempPath()) ("winuse_selftest_leak_" + [System.Guid]::NewGuid().ToString("N") + ".bin")
    try {
        $filler = [byte[]](0x4D, 0x5A, 0x90, 0x00, 0x03, 0x00)
        $cases = @(
            @{ Name = 'UTF-8'; Bytes = $filler + [System.Text.Encoding]::UTF8.GetBytes($leakMarker + 'src\main.rs') },
            @{ Name = 'UTF-16LE at an even offset'; Bytes = $filler + [System.Text.Encoding]::Unicode.GetBytes($leakMarker + 'x.pdb') },
            @{ Name = 'UTF-16LE at an odd offset'; Bytes = $filler + [byte[]](0x01) + [System.Text.Encoding]::Unicode.GetBytes($leakMarker + 'x.pdb') }
        )
        foreach ($case in $cases) {
            [System.IO.File]::WriteAllBytes($leakTmp, [byte[]]$case.Bytes)
            Assert-Same $leakMarker (Find-PathLeakMarker $leakTmp @('C:\nothing\', $leakMarker)) "path-leak scan finds a $($case.Name) string"
        }
        [System.IO.File]::WriteAllBytes($leakTmp, [byte[]]($filler + [System.Text.Encoding]::Unicode.GetBytes('D:\other\place\x.pdb')))
        Assert-Same '' ([string](Find-PathLeakMarker $leakTmp @('C:\nothing\', $leakMarker, '', $null))) 'path-leak scan reports a clean file as clean'
    } finally {
        Remove-Item -LiteralPath $leakTmp -Force -ErrorAction SilentlyContinue
    }

    # Readme list.
    Assert-Same @('README_EN.txt') (Get-ExpectedReadmeNames @()) 'readme list of an English-only bundle'
    Assert-Same @('README_EN.txt', 'README_JA.txt', 'README_ZH.txt') (Get-ExpectedReadmeNames @('ja', 'zh-CN')) 'readme list of ja + zh-CN'
    Assert-Same @('README_EN.txt', 'README_PT.txt') (Get-ExpectedReadmeNames @('pt-BR', 'pt-PT')) 'one readme per language'

    # Locale scan: a CJK catalog.
    $embeddedValues = @('Stop', 'Emergency stop', 'Gemini WinUse RS Console', 'Approve this action')
    $embeddedText = ($embeddedValues -join "`n") + "`npolicy: " + [char]0x524A + [char]0x9664
    $sourceText = 'fn main() { println!("Server status changed"); } // Annuler la connexion'
    $ja = @(('' + [char]0x7DCA + [char]0x6025 + [char]0x505C + [char]0x6B62), ('' + [char]0x505C + [char]0x6B62), ('' + [char]0x524A + [char]0x9664), 'Stop', 'Stop')
    $set = Get-LocaleProbeSet -Values $ja -EmbeddedValues $embeddedValues -EmbeddedText $embeddedText -SourceText $sourceText
    Assert-Same 3 $set.Own.Count 'CJK catalog: own texts (text shared with English is not counted)'
    Assert-Same 1 $set.Probes.Count 'CJK catalog: probes (2-character text too short)'

    # Locale scan: a Latin-script catalog has plain-ASCII texts only and must still be checkable.
    $nl = @('Noodstop inschakelen', 'Wachten op goedkeuring van de gebruiker', 'Menu', 'Server status', 'Annuler la connexion', 'Emergency stop', 'Koppelcode vernieuwen')
    $set = Get-LocaleProbeSet -Values $nl -EmbeddedValues $embeddedValues -EmbeddedText $embeddedText -SourceText $sourceText
    Assert-Same 6 $set.Own.Count 'Latin catalog: own texts'
    Assert-Same @('Noodstop inschakelen', 'Wachten op goedkeuring van de gebruiker', 'Koppelcode vernieuwen') $set.Probes 'Latin catalog: long phrases that occur nowhere else are probes'

    # Locale scan: accented Latin text counts as non-ASCII (4+ characters).
    $set = Get-LocaleProbeSet -Values @(('Arr' + [char]0x00EA + 't'), ('Param' + [char]0x00E8 + 'tres'), 'Oui') -EmbeddedValues $embeddedValues -EmbeddedText $embeddedText -SourceText $sourceText
    Assert-Same 3 $set.Own.Count 'accented catalog: own texts'
    Assert-Same 2 $set.Probes.Count 'accented catalog: probes'

    # A text that is part of an embedded text cannot prove anything.
    $set = Get-LocaleProbeSet -Values @('Gemini WinUse RS', 'Approve this') -EmbeddedValues $embeddedValues -EmbeddedText $embeddedText -SourceText $sourceText
    Assert-Same 0 $set.Probes.Count 'texts contained in embedded texts are not probes'

    # Verdicts.
    Assert-Same 'nothing' (Get-LocaleScanVerdict 0 0) 'verdict: no own text'
    Assert-Same 'unverified' (Get-LocaleScanVerdict 5 0) 'verdict: small catalog without specific text'
    Assert-Same 'verified' (Get-LocaleScanVerdict 5 1) 'verdict: small catalog with a probe'
    Assert-Same 'verified' (Get-LocaleScanVerdict 150 90) 'verdict: full Latin catalog'
    Assert-Same 'untrusted' (Get-LocaleScanVerdict 150 3) 'verdict: full catalog, hardly any probe'
    Assert-Same 'verified' (Get-LocaleScanVerdict 39 1) 'verdict: just below the full-catalog limit'

    # Runtime DLLs that are not part of Windows are recognized, system ones are not flagged.
    foreach ($name in @('VCRUNTIME140.dll', 'vcruntime140_1.dll', 'MSVCP140.dll', 'msvcr120.dll', 'VCOMP140.DLL', 'concrt140.dll', 'ucrtbased.dll', 'libgcc_s_seh-1.dll', 'libstdc++-6.dll')) {
        Assert-Same 'True' (Test-NonSystemRuntimeDll $name) "runtime DLL that Windows does not ship: $name"
    }
    foreach ($name in @('KERNEL32.dll', 'msvcrt.dll', 'ucrtbase.dll', 'api-ms-win-crt-runtime-l1-1-0.dll', 'ntdll.dll', 'bcrypt.dll', 'msvcp_win.dll')) {
        Assert-Same 'False' (Test-NonSystemRuntimeDll $name) "part of Windows: $name"
    }
    # The import-table reader, tried on a program every Windows has (where System32 exists).
    $sampleExe = if ($env:SystemRoot) { Join-Path $env:SystemRoot 'System32\cmd.exe' } else { '' }
    if ($sampleExe -and (Test-Path -LiteralPath $sampleExe)) {
        $sampleImports = @(Get-PeImportedDlls $sampleExe)
        Assert-Same 'True' ($sampleImports.Count -gt 0) 'import table of cmd.exe: at least one DLL'
        Assert-Same 0 (@($sampleImports | Where-Object { $_ -notmatch '^[A-Za-z0-9_.+-]+\.dll$' }).Count) "import table of cmd.exe: every entry is a DLL name ($($sampleImports -join ', '))"
        Assert-Same 0 (@($sampleImports | Where-Object { Test-NonSystemRuntimeDll $_ }).Count) 'import table of cmd.exe: no runtime DLL from outside Windows'
    }
    $notPe = Join-Path ([System.IO.Path]::GetTempPath()) ("winuse_selftest_" + [System.Guid]::NewGuid().ToString("N") + ".bin")
    [System.IO.File]::WriteAllBytes($notPe, [System.Text.Encoding]::ASCII.GetBytes("this is not a program, only some text that is long enough to hold a header"))
    try {
        $rejected = $false
        try { [void](Get-PeImportedDlls $notPe) } catch { $rejected = $true }
        Assert-Same 'True' $rejected 'a file that is not a PE file is rejected, not reported as clean'
    } finally {
        Remove-Item -LiteralPath $notPe -Force -ErrorAction SilentlyContinue
    }

    # The catalogs of this repository: every non-English catalog must be checkable when it is
    # left out of an English-only build.
    $realLocales = Join-Path (Split-Path -Parent $PSScriptRoot) 'locales'
    if (Test-Path -LiteralPath (Join-Path $realLocales 'en.json')) {
        $readValues = {
            param([string]$file)
            $json = [System.IO.File]::ReadAllText($file, [System.Text.Encoding]::UTF8) | ConvertFrom-Json
            return @($json.PSObject.Properties | ForEach-Object { [string]$_.Value })
        }
        $enValues = & $readValues (Join-Path $realLocales 'en.json')
        foreach ($file in @(Get-ChildItem -LiteralPath $realLocales -Filter *.json -File | Where-Object { $_.BaseName -ne 'en' })) {
            $set = Get-LocaleProbeSet -Values (& $readValues $file.FullName) -EmbeddedValues $enValues -EmbeddedText ($enValues -join "`n") -SourceText ''
            Assert-Same 'verified' (Get-LocaleScanVerdict $set.Own.Count $set.Probes.Count) "real catalog $($file.Name) ($($set.Probes.Count) probes of $($set.Own.Count) own texts)"
        }
    }

    if ($script:selfTestFailures.Count -gt 0) {
        foreach ($failure in $script:selfTestFailures) { Write-Host "FAIL  $failure" -ForegroundColor Red }
        Write-Host "build-release.ps1 self-test: $($script:selfTestFailures.Count) of $($script:selfTestCount) checks failed" -ForegroundColor Red
        exit 1
    }
    Write-Host "build-release.ps1 self-test: $($script:selfTestCount) checks passed" -ForegroundColor Green
    exit 0
}

# Dynamically locate Rust/Cargo toolchain (never hardcode user-specific paths)
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    $userCargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
    if (Test-Path (Join-Path $userCargoBin "cargo.exe")) {
        $env:PATH = "$userCargoBin;" + $env:PATH
    }
}
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    throw "Rust/Cargo toolchain not found in PATH or $env:USERPROFILE\.cargo\bin"
}

$repoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $repoRoot
$utf8NoBom = New-Object System.Text.UTF8Encoding($false)
# Things that do not stop the build but that the person releasing must see; repeated in the summary.
$buildWarnings = New-Object 'System.Collections.Generic.List[string]'

$version = Get-WorkspacePackageVersion ([System.IO.File]::ReadAllText((Join-Path $repoRoot "Cargo.toml"), [System.Text.Encoding]::UTF8))
if ([string]::IsNullOrWhiteSpace($version)) {
    throw "Could not read the release version: no `version = `"...`"` key in the [workspace.package] table of $repoRoot\Cargo.toml"
}

function Get-NormalizedDir([string]$path) {
    return ([System.IO.Path]::GetFullPath($path).TrimEnd('\') + '\').ToLowerInvariant()
}

# ---------------------------------------------------------------------------------------------
# Locale selection -> cargo features
# ---------------------------------------------------------------------------------------------
$localesDir = Join-Path $repoRoot "locales"
$availableTags = @(Get-ChildItem -Path $localesDir -Filter *.json -File | ForEach-Object { $_.BaseName } | Where-Object { $_ -ne "en" } | Sort-Object)

$universal = ($Locales.Trim().ToLowerInvariant() -eq "all")
$selectedTags = @()
if ($universal) {
    $selectedTags = $availableTags
} else {
    foreach ($raw in ($Locales -split ',')) {
        $want = $raw.Trim()
        if ($want -eq "" -or $want.ToLowerInvariant() -eq "en") { continue }
        $match = $availableTags | Where-Object { $_.ToLowerInvariant() -eq $want.ToLowerInvariant() } | Select-Object -First 1
        if (-not $match) {
            throw "Unknown locale '$want'. Available: en, $($availableTags -join ', ') (one locales\<tag>.json each)."
        }
        if ($selectedTags -notcontains $match) { $selectedTags += $match }
    }
}
$excludedTags = @($availableTags | Where-Object { $selectedTags -notcontains $_ })
$suffix = if ($universal) { "universal" } elseif ($selectedTags.Count -eq 0) { "en" } else { ($selectedTags | ForEach-Object { $_.ToLowerInvariant() }) -join "+" }

# `cargo ... --workspace` (clippy / test) and `cargo build -p winuse-cli` take the features differently.
$workspaceFeatureArgs = @()
$cliFeatureArgs = @()
if (-not $universal) {
    $workspaceFeatureArgs += "--no-default-features"
    $cliFeatureArgs += "--no-default-features"
    if ($selectedTags.Count -gt 0) {
        $workspaceFeatureArgs += @("--features", (($selectedTags | ForEach-Object { "winuse-common/locale-" + $_.ToLowerInvariant() }) -join ","))
        $cliFeatureArgs += @("--features", (($selectedTags | ForEach-Object { "locale-" + $_.ToLowerInvariant() }) -join ","))
    }
}

# ---------------------------------------------------------------------------------------------
# Output folder (never dist\ / dist-zh\, never a folder we did not create, never a live instance)
# ---------------------------------------------------------------------------------------------
if ([string]::IsNullOrWhiteSpace($OutDir)) {
    $OutDir = Join-Path $repoRoot ("release-artifacts\" + $suffix)
}
$OutDir = [System.IO.Path]::GetFullPath($OutDir)
$outNorm = Get-NormalizedDir $OutDir
$markerName = ".winuse-release-dir"

foreach ($legacy in @("dist", "dist-zh")) {
    $legacyNorm = Get-NormalizedDir (Join-Path $repoRoot $legacy)
    if ($outNorm.StartsWith($legacyNorm) -or $legacyNorm.StartsWith($outNorm)) {
        throw "Refusing to use '$OutDir': '$legacy\' may hold a running production instance. Pick another -OutDir (default: release-artifacts\$suffix)."
    }
}
foreach ($forbidden in @($repoRoot, (Join-Path $repoRoot "target"), (Join-Path $repoRoot "crates"), (Join-Path $repoRoot "locales"))) {
    if ($outNorm -eq (Get-NormalizedDir $forbidden)) {
        throw "Refusing to use '$OutDir' as the output folder."
    }
}

# Never stop anything: if a DeskUse process runs from the output folder, bail out.
foreach ($procName in @("deskuse", "deskuse-tsfunnel", "gemini-winuse", "winuse-tsfunnel")) {
    foreach ($proc in @(Get-Process -Name $procName -ErrorAction SilentlyContinue)) {
        $procPath = $null
        try { $procPath = $proc.Path } catch { $procPath = $null }
        if ([string]::IsNullOrWhiteSpace($procPath)) { continue }
        if ([System.IO.Path]::GetFullPath($procPath).ToLowerInvariant().StartsWith($outNorm)) {
            throw "A running instance uses the output folder ('$procPath', PID $($proc.Id)). Exit it from the system tray or choose another -OutDir; this script never stops processes."
        }
    }
}

if (Test-Path $OutDir) {
    $existing = @(Get-ChildItem -Path $OutDir -Force)
    if ($existing.Count -gt 0) {
        if (-not (Test-Path (Join-Path $OutDir $markerName))) {
            throw "Output folder '$OutDir' is not empty and was not created by this script (no $markerName marker). Refusing to delete its contents."
        }
        $existing | Remove-Item -Recurse -Force
    }
} else {
    New-Item -ItemType Directory -Path $OutDir -Force | Out-Null
}
[System.IO.File]::WriteAllText((Join-Path $OutDir $markerName), "Created by scripts/build-release.ps1. Safe to delete.`n", $utf8NoBom)

Write-Host "Locales : en$(if ($selectedTags.Count -gt 0) { ', ' + ($selectedTags -join ', ') })  ($suffix)" -ForegroundColor Cyan
Write-Host "Output  : $OutDir" -ForegroundColor Cyan

# ---------------------------------------------------------------------------------------------
# Environment for cargo (tests must never touch the live data folder)
# ---------------------------------------------------------------------------------------------
$workTmpDir = Join-Path ([System.IO.Path]::GetTempPath()) ("winuse_build_" + [System.Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $workTmpDir -Force | Out-Null
$skillTmpCfg = Join-Path $workTmpDir "skill\config.json"
$prevDeskuseDataDir = $env:DESKUSE_DATA_DIR
$prevDataDir = $env:GEMINI_WINUSE_DATA_DIR
$prevEncodedFlags = $env:CARGO_ENCODED_RUSTFLAGS
$prevCgo = $env:CGO_ENABLED
$testDataDir = Join-Path $workTmpDir "test-data"
$env:DESKUSE_DATA_DIR = $testDataDir
$env:GEMINI_WINUSE_DATA_DIR = $testDataDir
New-Item -ItemType Directory -Path $testDataDir -Force | Out-Null

function Read-Catalog([string]$tag) {
    $text = [System.IO.File]::ReadAllText((Join-Path $localesDir "$tag.json"), [System.Text.Encoding]::UTF8)
    return ($text | ConvertFrom-Json)
}

function Get-CatalogValues($catalog) {
    return @($catalog.PSObject.Properties | ForEach-Object { [string]$_.Value })
}

try {
    if (-not $SkipChecks) {
        Write-Host "[1/6] Running strict Clippy & tests ($suffix)..." -ForegroundColor Cyan
        cargo clippy --workspace --all-targets --locked @workspaceFeatureArgs -- -D warnings
        if ($LASTEXITCODE -ne 0) { throw "cargo clippy failed (exit $LASTEXITCODE)" }
        cargo test --workspace --locked @workspaceFeatureArgs
        if ($LASTEXITCODE -ne 0) { throw "cargo test failed (exit $LASTEXITCODE)" }
    } else {
        Write-Host "[1/6] Skipping Clippy & tests (-SkipChecks)" -ForegroundColor Yellow
    }

    $tsDst = Join-Path $OutDir "deskuse-tsfunnel.exe"
    $goCmd = $null
    if (-not [string]::IsNullOrWhiteSpace($SidecarExe)) {
        Write-Host "[2/6] Using prebuilt sidecar: $SidecarExe" -ForegroundColor Cyan
        if (-not (Test-Path $SidecarExe)) { throw "-SidecarExe not found: $SidecarExe" }
        Copy-Item $SidecarExe $tsDst -Force
    } else {
        Write-Host "[2/6] Building driverless embedded Tailscale Funnel sidecar (deskuse-tsfunnel.exe)..." -ForegroundColor Cyan
        $portableGo = Join-Path (Split-Path -Parent $repoRoot) ".toolchain\go\bin\go.exe"
        if (Get-Command go -ErrorAction SilentlyContinue) {
            $goCmd = "go"
        } elseif (Test-Path $portableGo) {
            $goCmd = $portableGo
        }
        if (-not $goCmd) {
            throw "Go toolchain not found in PATH or '$portableGo'; refusing to build incomplete release without deskuse-tsfunnel.exe (or pass -SidecarExe)."
        }
        Push-Location (Join-Path $repoRoot "sidecars\tsfunnel")
        try {
            $env:CGO_ENABLED = "0"
            & $goCmd vet ./...
            if ($LASTEXITCODE -ne 0) {
                throw "go vet failed for sidecars/tsfunnel (exit $LASTEXITCODE)"
            }
            $omitTags = "ts_omit_aws,ts_omit_ssh,ts_omit_webclient,ts_omit_taildrop,ts_omit_drive,ts_omit_bird,ts_omit_capture,ts_omit_kube,ts_omit_systray,ts_omit_tap,ts_omit_wakeonlan,ts_omit_tpm"
            & $goCmd build -buildvcs=false -trimpath -tags $omitTags -ldflags="-s -w" -o $tsDst .
            $goCode = $LASTEXITCODE
            if ($goCode -ne 0) {
                Write-Warning "Slim build tags failed; retrying default tsnet build..."
                & $goCmd build -buildvcs=false -trimpath -ldflags="-s -w" -o $tsDst .
                $goCode = $LASTEXITCODE
                if ($goCode -ne 0) {
                    throw "go build failed for deskuse-tsfunnel.exe (exit $goCode)"
                }
            }
        } finally {
            Pop-Location
        }
    }
    if (-not (Test-Path $tsDst)) {
        throw "Expected sidecar output missing: $tsDst"
    }

    # Remap local absolute paths & username out of compiled Rust release binaries
    $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE ".cargo" }
    $unitSep = [char]0x1f
    # CARGO_ENCODED_RUSTFLAGS replaces the rustflags of .cargo\config.toml instead of adding to
    # them, so the static C runtime flag from that file has to be repeated here. Without it the
    # executable needs VCRUNTIME140.dll, which is not part of Windows (checked in step 4).
    $releaseRustFlags = @(
        "-Ctarget-feature=+crt-static",
        "--remap-path-prefix=$repoRoot=/src",
        "--remap-path-prefix=$cargoHome=/cargo",
        "--remap-path-prefix=$($env:USERPROFILE)=/user"
    )
    $env:CARGO_ENCODED_RUSTFLAGS = ($releaseRustFlags -join $unitSep)

    $targetDir = if (-not [string]::IsNullOrWhiteSpace($env:CARGO_TARGET_DIR)) {
        $env:CARGO_TARGET_DIR
    } else {
        Join-Path $repoRoot "target"
    }
    $exeSrc = Join-Path $targetDir "release\deskuse.exe"

    $profileLeaf = Split-Path -Leaf $env:USERPROFILE
    # Folders of this machine that a build can write into a binary: the profile, the
    # repository, the folder the repository lives in (portable toolchains and work folders
    # are next to it), a cargo target folder outside the repository, and the Go toolchain,
    # workspace and module cache.
    $machinePaths = New-Object 'System.Collections.Generic.List[string]'
    $machinePaths.Add($repoRoot)
    $machinePaths.Add((Split-Path -Parent $repoRoot))
    $machinePaths.Add($targetDir)
    if ($goCmd) {
        foreach ($goVar in @("GOROOT", "GOPATH", "GOMODCACHE", "GOCACHE")) {
            $goValue = [string](& $goCmd env $goVar 2>$null)
            if (-not [string]::IsNullOrWhiteSpace($goValue)) { $machinePaths.Add($goValue.Trim()) }
        }
    }
    $pathLeakMarkers = @(
        "\Users\$($env:USERNAME)\",
        "/Users/$($env:USERNAME)/",
        "\Users\$profileLeaf\",
        "/Users/$profileLeaf/",
        "C:\Users\"
    )
    foreach ($machinePath in $machinePaths) {
        # A drive root or another very short path would match by accident.
        $trimmed = $machinePath.TrimEnd('\', '/')
        if ($trimmed.Length -ge 6) {
            $pathLeakMarkers += $trimmed
            $pathLeakMarkers += $trimmed.Replace('\', '/')
        }
    }
    $pathLeakMarkers = @($pathLeakMarkers | Where-Object { -not [string]::IsNullOrWhiteSpace($_) } | Select-Object -Unique)

    $tsLeak = Find-PathLeakMarker $tsDst $pathLeakMarkers
    if ($tsLeak) {
        throw "Sidecar binary '$tsDst' failed cleanliness check: found leaked host path marker '$tsLeak'"
    }
    Assert-NoNonSystemRuntimeImport $tsDst

    Write-Host "[3/6] Building release binary ($suffix)..." -ForegroundColor Cyan
    cargo build --release --locked -p winuse-cli @cliFeatureArgs
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed (exit $LASTEXITCODE)" }

    $exeDst = Join-Path $OutDir "deskuse.exe"
    Copy-Item $exeSrc $exeDst -Force

    Write-Host "[4/6] Verifying binary (no runtime DLL to install, embedded locales, no other locale's text, no user-path leaks)..." -ForegroundColor Cyan
    Assert-NoNonSystemRuntimeImport $exeDst
    $exeUtf8Text = [System.Text.Encoding]::UTF8.GetString([System.IO.File]::ReadAllBytes($exeDst))
    $exeLeak = Find-PathLeakMarker $exeDst $pathLeakMarkers
    if ($exeLeak) {
        throw "Release binary '$exeDst' failed cleanliness check: found leaked host path marker '$exeLeak'"
    }
    # Every embedded locale must really be there (its console title is a unique marker).
    foreach ($tag in (@("en") + $selectedTags)) {
        $title = [string](Read-Catalog $tag).'title.console'
        if ([string]::IsNullOrWhiteSpace($title) -or -not $exeUtf8Text.Contains($title)) {
            throw "Release binary '$exeDst' failed localization check: '$tag' console title is missing"
        }
    }
    # No text of a locale that was left out may be in the binary. Only texts that are the
    # catalog's own and specific enough are searched (see Get-LocaleProbeSet): not shared with
    # an embedded catalog, and not part of the multilingual default policy (its risk keywords
    # are deliberately in every build).
    if ($excludedTags.Count -gt 0) {
        $policyText = [System.IO.File]::ReadAllText((Join-Path $repoRoot "config\default_policy.yaml"), [System.Text.Encoding]::UTF8)
        $embeddedValues = @()
        foreach ($tag in (@("en") + $selectedTags)) {
            $embeddedValues += Get-CatalogValues (Read-Catalog $tag)
        }
        $embeddedText = ($embeddedValues -join "`n") + "`n" + $policyText
        # Text of this repository that is compiled into every build (sources, embedded web
        # assets, the skill): a plain-ASCII catalog text that also occurs here proves nothing.
        $sourceParts = New-Object 'System.Collections.Generic.List[string]'
        foreach ($dir in @("crates", "skill_template", "config")) {
            $full = Join-Path $repoRoot $dir
            if (-not (Test-Path $full)) { continue }
            foreach ($file in @(Get-ChildItem -Path $full -Recurse -File -Include *.rs, *.html, *.css, *.js, *.md, *.yaml, *.toml)) {
                $sourceParts.Add([System.IO.File]::ReadAllText($file.FullName, [System.Text.Encoding]::UTF8))
            }
        }
        $sourceText = $sourceParts -join "`n"
        foreach ($tag in $excludedTags) {
            # Exclude `meta.*` (e.g. `meta.native_name` = "简体中文", which also occurs verbatim
            # inside the RFC 7932 Brotli static dictionary compiled in by HTTP client crates);
            # every UI string in the excluded catalog is still scanned.
            $cat = Read-Catalog $tag
            $uiValues = @($cat.PSObject.Properties | Where-Object { $_.Name -notlike 'meta.*' } | ForEach-Object { [string]$_.Value })
            $set = Get-LocaleProbeSet -Values $uiValues -EmbeddedValues $embeddedValues -EmbeddedText $embeddedText -SourceText $sourceText
            foreach ($value in $set.Probes) {
                if ($exeUtf8Text.Contains($value)) {
                    throw "Release binary '$exeDst' failed cleanliness check: found text of excluded locale '$tag': '$value'"
                }
            }
            $own = $set.Own.Count
            $checked = $set.Probes.Count
            switch (Get-LocaleScanVerdict $own $checked) {
                'verified' {
                    Write-Host "  - no '$tag' catalog text in the binary ($checked of its $own own texts searched)" -ForegroundColor Green
                }
                'nothing' {
                    Write-Host "  - '$tag': every text equals an embedded catalog, nothing of its own to search for" -ForegroundColor Green
                }
                'unverified' {
                    $msg = "Locale '$tag' is left out of this build, but the binary scan could not confirm it: none of its $own own texts is specific enough to search for (4+ characters with a non-ASCII character, or 12+ plain-ASCII characters that occur nowhere else in the project)."
                    Write-Warning $msg
                    $buildWarnings.Add($msg)
                }
                default {
                    throw "Cleanliness check for excluded locale '$tag' found only $checked searchable texts among its $own own texts; refusing to trust it (check the catalog encoding and format)"
                }
            }
        }
    }

    Write-Host "[5/6] Assembling bundle..." -ForegroundColor Cyan
    Copy-Item (Join-Path $repoRoot "config\default_policy.yaml") (Join-Path $OutDir "policy.sample.yaml") -Force
    Copy-Item (Join-Path $repoRoot "scripts\start-deskuse.bat") (Join-Path $OutDir "start-deskuse.bat") -Force
    Copy-Item (Join-Path $repoRoot "scripts\start-deskuse-tray.vbs") (Join-Path $OutDir "start-deskuse-tray.vbs") -Force
    Copy-Item (Join-Path $repoRoot "scripts\start-deskuse-autostart.vbs") (Join-Path $OutDir "start-deskuse-autostart.vbs") -Force
    # End-user readme files: scripts\README_<LANG>.txt (EN, JA, ZH, ...). A single-locale bundle
    # carries English plus its own language; the universal bundle carries all of them.
    $readmeNames = @()
    foreach ($readme in @(Get-ChildItem -Path (Join-Path $repoRoot "scripts") -Filter "README_*.txt" -File)) {
        $lang = ($readme.BaseName -replace '^README_', '').ToLowerInvariant()
        $wanted = $universal -or $lang -eq "en" -or (@($selectedTags | Where-Object { ($_ -split '-')[0].ToLowerInvariant() -eq $lang }).Count -gt 0)
        if ($wanted) {
            Copy-Item $readme.FullName (Join-Path $OutDir $readme.Name) -Force
            $readmeNames += $readme.Name
        }
    }
    foreach ($expected in (Get-ExpectedReadmeNames $selectedTags)) {
        if ($readmeNames -notcontains $expected) {
            $msg = if ($expected -eq "README_EN.txt") {
                "scripts\README_EN.txt does not exist: this bundle ships WITHOUT an English readme, although English is the default language of the app. Add the file before publishing a release."
            } else {
                "scripts\$expected does not exist: this bundle has no readme for that language."
            }
            Write-Warning $msg
            $buildWarnings.Add($msg)
        }
    }
    if ($readmeNames.Count -eq 0) {
        $msg = "No scripts\README_*.txt matched this build; the bundle has no readme at all."
        Write-Warning $msg
        $buildWarnings.Add($msg)
    }
    & $exeDst --config $skillTmpCfg build-skill --output-dir $OutDir
    if ($LASTEXITCODE -ne 0) { throw "build-skill failed (exit $LASTEXITCODE)" }

    Write-Host "[6/6] Computing SHA256 checksums & creating distributable ZIP..." -ForegroundColor Cyan
    $manifest = @(
        "deskuse.exe",
        "deskuse-tsfunnel.exe",
        "start-deskuse-tray.vbs",
        "start-deskuse-autostart.vbs",
        "start-deskuse.bat",
        "policy.sample.yaml",
        "deskuse-computer-use.zip"
    ) + $readmeNames
    $sums = @()
    $bundleFiles = @()
    foreach ($fname in $manifest) {
        $fp = Join-Path $OutDir $fname
        if (-not (Test-Path $fp)) {
            throw "Required distribution artifact missing: $fp"
        }
        $h = Get-Sha256Lower $fp
        $sums += "$h  $fname"
        $bundleFiles += $fp
    }
    $sumsPath = Join-Path $OutDir "SHA256SUMS.txt"
    [System.IO.File]::WriteAllText($sumsPath, (($sums -join "`n") + "`n"), $utf8NoBom)
    $bundleFiles += $sumsPath

    $zipName = "DeskUse-v$version-win64-$suffix.zip"
    $zipOut = Join-Path $OutDir $zipName
    Compress-Archive -Path $bundleFiles -DestinationPath $zipOut -CompressionLevel Optimal
    $zipHash = Get-Sha256Lower $zipOut
    [System.IO.File]::WriteAllText("$zipOut.sha256", "$zipHash  $zipName`n", $utf8NoBom)
} finally {
    if (Test-Path $workTmpDir) {
        Remove-Item $workTmpDir -Recurse -Force -ErrorAction SilentlyContinue
    }
    if ($null -eq $prevEncodedFlags) {
        Remove-Item Env:CARGO_ENCODED_RUSTFLAGS -ErrorAction SilentlyContinue
    } else {
        $env:CARGO_ENCODED_RUSTFLAGS = $prevEncodedFlags
    }
    if ($null -eq $prevDeskuseDataDir) {
        Remove-Item Env:DESKUSE_DATA_DIR -ErrorAction SilentlyContinue
    } else {
        $env:DESKUSE_DATA_DIR = $prevDeskuseDataDir
    }
    if ($null -eq $prevDataDir) {
        Remove-Item Env:GEMINI_WINUSE_DATA_DIR -ErrorAction SilentlyContinue
    } else {
        $env:GEMINI_WINUSE_DATA_DIR = $prevDataDir
    }
    if ($null -eq $prevCgo) {
        Remove-Item Env:CGO_ENABLED -ErrorAction SilentlyContinue
    } else {
        $env:CGO_ENABLED = $prevCgo
    }
}

Write-Host "Build summary" -ForegroundColor Cyan
$exeMb = [math]::Round((Get-Item $exeDst).Length / 1MB, 2)
$tsMb = [math]::Round((Get-Item $tsDst).Length / 1MB, 2)
$zipMb = [math]::Round((Get-Item $zipOut).Length / 1MB, 2)
Write-Host "Distribution bundle       : $zipOut ($zipMb MB)" -ForegroundColor Green
Write-Host "  - deskuse.exe           : $exeMb MB (locales: en$(if ($selectedTags.Count -gt 0) { ', ' + ($selectedTags -join ', ') }))" -ForegroundColor Green
Write-Host "  - deskuse-tsfunnel.exe  : $tsMb MB" -ForegroundColor Green
if ($buildWarnings.Count -gt 0) {
    Write-Host "Warnings ($($buildWarnings.Count)) - read before publishing:" -ForegroundColor Yellow
    foreach ($warning in $buildWarnings) {
        Write-Host "  ! $warning" -ForegroundColor Yellow
    }
}
