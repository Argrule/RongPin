# Build and install only on a disposable GitHub-hosted Windows runner.
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw 'This installer test requires a GitHub-hosted runner.'
}
$version = (Get-Item 'target/release/RongPin.exe').VersionInfo.FileVersion
$base = "target/RongPin-$version-windows-x64"
$compiler = Join-Path ${env:ProgramFiles(x86)} 'NSIS/makensis.exe'
if (!(Test-Path -LiteralPath $compiler)) {
    $compiler = (Get-Command makensis.exe).Source
}
& $compiler /V2 /NOCD /INPUTCHARSET UTF8 "/DVERSION=$version" scripts/windows.nsi
if ($LASTEXITCODE) { throw 'NSIS compilation failed' }

function Invoke-PackageCheck([string]$File, [string]$Argument) {
    $process = Start-Process -FilePath $File -ArgumentList $Argument -WorkingDirectory $env:RUNNER_TEMP -WindowStyle Hidden -PassThru
    if (!$process.WaitForExit(90000) -or $process.ExitCode -ne 0) {
        throw "Package check failed for $File"
    }
}

$portable = Join-Path $env:RUNNER_TEMP 'RongPin-portable'
Expand-Archive -LiteralPath "$base.zip" -DestinationPath $portable
Invoke-PackageCheck (Join-Path $portable 'RongPin.exe') '--check-ocr'
Invoke-PackageCheck (Resolve-Path "$base-setup.exe").Path '/S'
$installed = Join-Path $env:LOCALAPPDATA 'Programs/RongPin'
foreach ($file in Get-ChildItem -LiteralPath $portable -Recurse -File) {
    $relative = [IO.Path]::GetRelativePath($portable, $file.FullName)
    $copy = Join-Path $installed $relative
    if ((Get-FileHash -LiteralPath $copy).Hash -ne (Get-FileHash -LiteralPath $file.FullName).Hash) {
        throw "Installer mismatch on $relative"
    }
}
Invoke-PackageCheck (Join-Path $installed 'RongPin.exe') '--check-ocr'
Get-FileHash "$base-setup.exe"
