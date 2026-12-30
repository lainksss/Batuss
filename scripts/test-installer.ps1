$ErrorActionPreference = 'Stop'
$dir = "$env:LOCALAPPDATA\Programs\Batuss"
$data = "$env:APPDATA\Batuss"
$link = Join-Path ([Environment]::GetFolderPath('Programs')) 'Batuss.lnk'
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
function Get-BatussStartup {
    if (Test-Path -LiteralPath $run) {
        # The value is absent before installation and after startup is disabled.
        return (Get-Item -LiteralPath $run).GetValue('Batuss', $null)
    }
}
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or
    (Test-Path $dir) -or (Test-Path $data) -or (Test-Path $link) -or
    (Test-Path 'HKCU:\Software\Batuss') -or (Get-BatussStartup)) {
    throw 'This test requires a clean GitHub-hosted runner.'
}
function Invoke-SetupTest($exe, $options) {
    $argsList = @('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART') + $options
    $p = Start-Process -FilePath $exe -ArgumentList $argsList -Wait -PassThru -WindowStyle Hidden
    if ($p.ExitCode) { throw "$exe failed ($($p.ExitCode))" }
}
$setup = "$PSScriptRoot\..\dist\Batuss-Setup.exe"
Invoke-SetupTest $setup @('/LANG=english','/TASKS=startup,!updates')
if (!(Test-Path "$dir\Batuss.exe") -or (Test-Path "$dir\Batuss-Dev.exe") -or
    !(Test-Path $link) -or (Get-BatussStartup) -ne ('"' + $dir + '\Batuss.exe" --startup')) {
    throw 'Unexpected installation layout or startup command.'
}
New-Item -ItemType Directory -Force $data | Out-Null
'{}' | Set-Content "$data\config.json" -Encoding ascii
Remove-ItemProperty -LiteralPath $run -Name Batuss
Invoke-SetupTest $setup @('/LANG=french')
if ((Get-BatussStartup) -or (Get-Content "$data\config.json") -ne '{}' -or
    (Get-ItemPropertyValue HKCU:\Software\Batuss NoAutoUpdates) -ne 1) {
    throw 'Reinstallation changed preferences.'
}
Invoke-SetupTest "$dir\unins000.exe" @()
if ((Test-Path "$dir\Batuss.exe") -or (Test-Path $link) -or (Get-BatussStartup) -or
    (Test-Path HKCU:\Software\Batuss) -or (Get-Content "$data\config.json") -ne '{}') {
    throw 'Uninstall failed or removed user preferences.'
}
