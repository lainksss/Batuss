param([string]$Tag, [switch]$PublicReleases)
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    $metadata = cargo metadata --format-version 1 --no-deps --locked | ConvertFrom-Json
    if ($LASTEXITCODE) { throw 'Cargo metadata failed.' }
    $version = ($metadata.packages | Where-Object name -eq 'batuss').version
    if ($version -notmatch '^\d+\.\d+\.\d+$' -or ($Tag -and $Tag -cne "v$version")) {
        throw "Expected stable tag v$version, got $Tag."
    }
    $compiler = @(
        "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
        "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
        (Get-Command ISCC.exe -ErrorAction SilentlyContinue).Source
    ) | Where-Object { $_ -and (Test-Path -LiteralPath $_) } | Select-Object -First 1
    if (!$compiler) { throw 'Install Inno Setup 6 with French language support.' }
    $extra = @()
    if ($PublicReleases) { $extra += '--features','public-releases' }
    cargo build --locked --release --bin Batuss @extra
    if ($LASTEXITCODE) { throw 'Stable build failed.' }
    & $compiler /Qp "/DAppVersion=$version" installer\Batuss.iss
    if ($LASTEXITCODE) { throw 'Installer build failed.' }
    $hash = (Get-FileHash dist\Batuss-Setup.exe -Algorithm SHA256).Hash.ToLowerInvariant()
    "$hash  Batuss-Setup.exe" | Set-Content dist\Batuss-Setup.exe.sha256 -Encoding ascii
    Get-Item dist\Batuss-Setup.exe | Select-Object Name, Length
    Write-Output $hash
} finally {
    Pop-Location
}
