param([switch]$SkipBuild, [switch]$NoDesktopShortcut, [string]$OutputRoot)
$ErrorActionPreference = 'Stop'
$repoRoot = git -C $PSScriptRoot rev-parse --show-toplevel 2>$null
if ($LASTEXITCODE -ne 0 -or [IO.Path]::GetFullPath($repoRoot).TrimEnd('\','/') -ne [IO.Path]::GetFullPath($PSScriptRoot).TrimEnd('\','/')) {
    throw 'Initialize and commit a Git repository in the Minimal Clip folder before publishing. An enclosing workspace repository is not accepted.'
}
$sourceRevision = git -C $PSScriptRoot rev-parse --verify HEAD 2>$null
if ($LASTEXITCODE -ne 0) { throw 'Commit the source before publishing.' }
$sourceRevision = $sourceRevision.Trim()
if (git -C $PSScriptRoot status --porcelain --untracked-files=no) { throw 'Commit tracked source changes before publishing.' }
$workspace = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$outputs = if ($OutputRoot) { [IO.Path]::GetFullPath($OutputRoot) }
    elseif ((Split-Path (Split-Path $PSScriptRoot -Parent) -Leaf) -eq 'work' -and (Test-Path (Join-Path $workspace 'AGENTS.md'))) { Join-Path $workspace 'outputs' }
    else { Join-Path $PSScriptRoot 'outputs' }
$live = Join-Path $outputs 'Minimal Clip'
$share = Join-Path $outputs 'Share'
$developer = Join-Path $outputs 'Developer'
$liveExe = Join-Path $live 'minimal-clip.exe'

# Never interrupt recording or silently publish a different executable.
if (Test-Path -LiteralPath $liveExe) {
    try {
        $probe = [IO.File]::Open($liveExe, 'Open', 'ReadWrite', 'None')
        $probe.Dispose()
    } catch { throw 'Quit Minimal Clip from its tray menu, then run Publish.ps1 again. The current app was left intact.' }
}
Push-Location $PSScriptRoot
try {
    if (-not $SkipBuild) {
        if ($env:RUSTFLAGS -or $env:CARGO_ENCODED_RUSTFLAGS) {
            throw 'Release path remapping needs an environment without overriding RUSTFLAGS/CARGO_ENCODED_RUSTFLAGS.'
        }
        # Cargo merges this array with the checked-in target flags, retaining
        # the native CRT/linker setup. Remap home first, more-specific repo last.
        $buildHome = [Environment]::GetFolderPath('UserProfile')
        $releaseFlags = @("--remap-path-prefix=$buildHome=/developer", "--remap-path-prefix=$PSScriptRoot=/minimal-clip")
        $encodedFlags = @($releaseFlags | ForEach-Object { ConvertTo-Json -InputObject $_ -Compress }) -join ','
        $releaseConfig = "target.x86_64-pc-windows-msvc.rustflags=[$encodedFlags]"
        cargo --config $releaseConfig test --release --locked
        if ($LASTEXITCODE -ne 0) { throw 'Tests failed; current release was not changed.' }
        cargo --config $releaseConfig build --release --locked
        if ($LASTEXITCODE -ne 0) { throw 'Build failed; current release was not changed.' }
    }
    $builtExe = Join-Path $PSScriptRoot 'target/release/minimal-clip.exe'
    if ((git rev-parse HEAD).Trim() -ne $sourceRevision -or (git status --porcelain --untracked-files=no)) {
        throw 'Source changed during the build. No release was replaced; rerun after committing.'
    }
    if (-not (Test-Path -LiteralPath $builtExe)) { throw 'Build executable is missing.' }
    $buildHome = [Environment]::GetFolderPath('UserProfile')
    $binaryText = [Text.Encoding]::UTF8.GetString([IO.File]::ReadAllBytes($builtExe))
    if ($buildHome -and ($binaryText.IndexOf($buildHome,[StringComparison]::OrdinalIgnoreCase) -ge 0 -or
        $binaryText.IndexOf($buildHome.Replace('\','/'),[StringComparison]::OrdinalIgnoreCase) -ge 0)) {
        throw 'Build contains the local home path. Rebuild with release remapping before publishing.'
    }
    foreach ($dir in @($live, $share, $developer)) { New-Item -ItemType Directory -Force -Path $dir | Out-Null }
    Copy-Item -LiteralPath $builtExe -Destination $liveExe -Force
    foreach ($name in @('LICENSE','THIRD_PARTY_NOTICES.md','dependency-licenses.json','README.md','VALIDATION.md')) {
        Copy-Item -LiteralPath (Join-Path $PSScriptRoot $name) -Destination (Join-Path $live $name) -Force
    }
    $hash = (Get-FileHash -LiteralPath $liveExe -Algorithm SHA256).Hash
    $revision = $sourceRevision
    @("Executable SHA256: $hash", "Source base commit: $revision", "Published: $([DateTimeOffset]::Now.ToString('o'))") |
        Set-Content -LiteralPath (Join-Path $live 'BUILD_INFO.txt')
    # The portable ZIP and desktop shortcut always use the SAME release file.
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    # Package only these release files, never a user's settings, logs or clips
    # accidentally placed beside the portable executable.
    $releaseNames = @('minimal-clip.exe','BUILD_INFO.txt','LICENSE','THIRD_PARTY_NOTICES.md','dependency-licenses.json','README.md','VALIDATION.md')
    $pendingZip = Join-Path $share 'Minimal Clip.pending.zip'
    if (Test-Path -LiteralPath $pendingZip) { Remove-Item -LiteralPath $pendingZip }
    $package = [IO.Compression.ZipFile]::Open($pendingZip, [IO.Compression.ZipArchiveMode]::Create)
    try {
        foreach ($name in $releaseNames) {
            [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($package,(Join-Path $live $name),"Minimal Clip/$name",[IO.Compression.CompressionLevel]::Optimal) | Out-Null
        }
    } finally { $package.Dispose() }
    $zip = [IO.Compression.ZipFile]::OpenRead($pendingZip)
    try {
        if ($zip.Entries.Count -ne $releaseNames.Count) { throw 'Unexpected files in share ZIP.' }
        foreach ($entry in $zip.Entries) {
            if ($entry.FullName -cnotin @($releaseNames | ForEach-Object { "Minimal Clip/$_" })) { throw 'Unexpected share ZIP entry.' }
        }
        $entry = @($zip.Entries | Where-Object Name -eq 'minimal-clip.exe')
        if ($entry.Count -ne 1) { throw 'Share ZIP must contain exactly one executable.' }
        $stream = $entry[0].Open()
        $sha = [Security.Cryptography.SHA256]::Create()
        try { $zipHash = [BitConverter]::ToString($sha.ComputeHash($stream)).Replace('-', '') }
        finally { $stream.Dispose(); $sha.Dispose() }
        if ($zipHash -ne $hash) { throw 'Share ZIP executable differs from the desktop app.' }
    } finally { $zip.Dispose() }
    Move-Item -LiteralPath $pendingZip -Destination (Join-Path $share 'Minimal Clip.zip') -Force
    git archive --format=zip "--output=$(Join-Path $developer 'Minimal Clip source.zip')" $sourceRevision
    if ($LASTEXITCODE -ne 0) { throw 'Source archive failed.' }
    & (Join-Path $PSScriptRoot 'Export-OpenSource.ps1') -Destination $developer
    if (-not $NoDesktopShortcut) {
        $desktop = [Environment]::GetFolderPath('Desktop')
        $shell = New-Object -ComObject WScript.Shell
        $link = $shell.CreateShortcut((Join-Path $desktop 'Minimal Clip.lnk'))
        $link.TargetPath = $liveExe
        $link.WorkingDirectory = $live
        $link.IconLocation = "$liveExe,0"
        $link.Description = 'Minimal Clip — current version and settings'
        $link.Save()
        $saved = $shell.CreateShortcut((Join-Path $desktop 'Minimal Clip.lnk'))
        if ($saved.TargetPath -ne $liveExe) { throw 'Desktop shortcut points to the wrong executable.' }
    }
    Write-Output "Ready: $liveExe"
    Write-Output "Share: $(Join-Path $share 'Minimal Clip.zip')"
} finally { Pop-Location }
