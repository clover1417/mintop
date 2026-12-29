param([Parameter(Mandatory)][string]$Arch, [int]$Client = 0)
$ErrorActionPreference = 'Stop'
$os = Get-CimInstance Win32_OperatingSystem
Write-Host $os.Caption $os.BuildNumber
if ($Client -and ($os.ProductType -ne 1 -or $os.Caption -notmatch "Windows $Client\b")) {
    throw "Expected Windows $Client client"
}

function Test-Mintop([string]$Directory) {
    $exe = Join-Path $Directory 'mintop.exe'
    if (!(Test-Path "$Directory\THIRD-PARTY.txt")) { throw 'Missing notices' }
    $report = & $exe --once
    if ($LASTEXITCODE -or !($report -match 'CPU  ')) { throw 'Failed --once' }
    node tests/terminal.cjs $exe
    if ($LASTEXITCODE) { throw 'Terminal check failed' }
}

function Invoke-Setup([string]$File) {
    $proc = Start-Process -FilePath $File -ArgumentList '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART' -PassThru -Wait
    if ($proc.ExitCode) { throw "Installer exit code: $($proc.ExitCode)" }
}

npm install --no-save --no-audit --no-fund node-pty@1.1.0
if ($LASTEXITCODE) { throw 'ConPTY dependency unavailable' }
$portable = Join-Path $env:RUNNER_TEMP ([guid]::NewGuid().ToString())
$dir = Join-Path $env:LOCALAPPDATA 'Programs\mintop'
$before = [Environment]::GetEnvironmentVariable('Path', 'User')
if (Test-Path $dir) { throw 'Run on a clean machine' }
Expand-Archive "packages\*-$Arch.zip" $portable
Test-Mintop $portable
Invoke-Setup (Get-Item "packages\*-$Arch-setup.exe").FullName
try {
    if ([Environment]::GetEnvironmentVariable('Path', 'User').Split(';') -notcontains $dir) {
        throw 'Missing user PATH entry'
    }
    foreach ($name in 'mintop.exe', 'THIRD-PARTY.txt') {
        if ((Get-FileHash "$portable\$name").Hash -ne (Get-FileHash "$dir\$name").Hash) {
            throw "Installed file differs: $name"
        }
    }
    Test-Mintop $dir
} finally {
    Invoke-Setup "$dir\unins000.exe"
}
if ((Test-Path "$dir\mintop.exe") -or (Test-Path "$dir\THIRD-PARTY.txt") -or
    ([string][Environment]::GetEnvironmentVariable('Path', 'User')).TrimEnd(';') -ne ([string]$before).TrimEnd(';')) {
    throw 'Uninstall did not restore the machine'
}
Remove-Item -LiteralPath $portable -Recurse
