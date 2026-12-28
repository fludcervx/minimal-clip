param([string]$Destination = (Join-Path $PSScriptRoot 'outputs/Developer'))
$ErrorActionPreference = 'Stop'
$pending = $null
Push-Location $PSScriptRoot
try {
    $repoRoot = git rev-parse --show-toplevel 2>$null
    if ($LASTEXITCODE -ne 0 -or [IO.Path]::GetFullPath($repoRoot).TrimEnd('\','/') -ne [IO.Path]::GetFullPath($PSScriptRoot).TrimEnd('\','/')) {
        throw 'Export requires a Git repository rooted in this Minimal Clip folder, not an enclosing private workspace.'
    }
    $sourceRevision = git rev-parse --verify HEAD 2>$null
    if ($LASTEXITCODE -ne 0) { throw 'Commit the public source before exporting.' }
    if (git status --porcelain --untracked-files=no) { throw 'Commit tracked changes before exporting the public snapshot.' }
    New-Item -ItemType Directory -Force -Path $Destination | Out-Null
    $pending = Join-Path $Destination ("Minimal Clip GitHub source.{0}.pending.zip" -f [Guid]::NewGuid().ToString('N'))
    $final = Join-Path $Destination 'Minimal Clip GitHub source.zip'
    git archive --format=zip --prefix=minimal-clip/ "--output=$pending" $sourceRevision.Trim()
    if ($LASTEXITCODE -ne 0) { throw 'Public source archive failed.' }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip = [IO.Compression.ZipFile]::OpenRead($pending)
    try {
        $required = @('LICENSE','CREDITS.md','THIRD_PARTY_NOTICES.md','README.md','Cargo.toml','Cargo.lock','src/main.rs','CONTRIBUTING.md','SECURITY.md')
        foreach ($name in $required) { if (-not $zip.GetEntry("minimal-clip/$name")) { throw "Public source missing $name" } }
        foreach ($entry in $zip.Entries) {
            if ($entry.FullName -ne 'minimal-clip/.cargo/config.toml' -and $entry.FullName -match '(^|/)(\.git|target|outputs|work)(/|$)|(^|/)\.env([./]|$)|(^|/)config\.toml$|\.(mp4|mkv|wav|log|part|pfx|p12|key|pem)$|(^|/)\.\./') {
                throw "Private/generated file excluded from public source: $($entry.FullName)"
            }
            if ($entry.FullName -match '\.(rs|md|toml|json|yml|ps1|hlsl)$|/LICENSE$') {
                $reader = [IO.StreamReader]::new($entry.Open())
                try { $text = $reader.ReadToEnd() } finally { $reader.Dispose() }
                $userSegment = [regex]::Escape([Environment]::UserName)
                if ($text -match "(?i)C:[/\\]Users[/\\]$userSegment([/\\]|\b)" -or
                    $text -match 'gh[pousr]_[A-Za-z0-9]{20,}|AKIA[A-Z0-9]{16}|-----BEGIN (RSA |OPENSSH |EC )?PRIVATE KEY-----') {
                    throw "Potential private data in $($entry.FullName); review before publishing."
                }
            }
        }
        $licenseReader = [IO.StreamReader]::new($zip.GetEntry('minimal-clip/LICENSE').Open())
        try { $license = $licenseReader.ReadToEnd() } finally { $licenseReader.Dispose() }
        if ($license -notmatch 'veyzyn' -or $license -notmatch 'Fludworks contributors') { throw 'Required copyright attribution missing.' }
    } finally { $zip.Dispose() }
    Move-Item -LiteralPath $pending -Destination $final -Force
    Write-Output "GitHub-ready source (no Git history): $final"
} finally {
    if ($pending -and (Test-Path -LiteralPath $pending)) { Remove-Item -LiteralPath $pending }
    Pop-Location
}
