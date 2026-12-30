param([Parameter(Mandatory)][string]$Tag)
$ErrorActionPreference = 'Stop'
if ($Tag -cnotmatch '\Av(0|[1-9][0-9]{0,4})\.(0|[1-9][0-9]{0,4})\.(0|[1-9][0-9]{0,4})\z') {
    throw 'Expected a stable tag such as v1.2.3.'
}
$version = $Tag.Substring(1)
foreach ($part in $version.Split('.')) {
    if ([int]$part -gt 65535) { throw 'Windows version components must fit in 16 bits.' }
}
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    # Only replace the root package. Preserve dependency versions and checksums.
    $pattern = [regex]'(?m)(^name = "batuss"\r?\nversion = ")[0-9]+\.[0-9]+\.[0-9]+(?=")'
    $changes = @{}
    foreach ($file in 'Cargo.toml', 'Cargo.lock') {
        $path = (Resolve-Path $file).Path
        $text = [IO.File]::ReadAllText($path)
        if ($pattern.Matches($text).Count -ne 1) { throw "Expected one batuss package in $file." }
        $changes[$path] = $pattern.Replace($text, { param($m) $m.Groups[1].Value + $version })
    }
    foreach ($path in $changes.Keys) { [IO.File]::WriteAllText($path, $changes[$path]) }
    Write-Host "Building Batuss $version from $Tag"
} finally {
    Pop-Location
}
