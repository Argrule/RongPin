# Run with PowerShell 7 after cargo build --locked --release.
$ErrorActionPreference = 'Stop'
Push-Location (Join-Path $PSScriptRoot '..')
try {
    $exe = Get-Item -LiteralPath 'target/release/RongPin.exe'
    $version = $exe.VersionInfo.FileVersion
    if (!$version) { throw 'Missing version resource on RongPin.exe' }
    $out = Join-Path $PWD "target/RongPin-$version-windows-x64.zip"
    $files = [ordered]@{
        'RongPin.exe' = $exe.FullName
        'README.md' = 'README.md'
        'assets/banner.svg' = 'assets/banner.svg'
        'assets/features.svg' = 'assets/features.svg'
        'assets/workflow.svg' = 'assets/workflow.svg'
    }
    foreach ($dll in 'onnxruntime.dll', 'onnxruntime_providers_shared.dll') {
        $name = "runtime/win-x64/$dll"
        $files[$name] = "target/release/$name"
        if ((Get-FileHash $files[$name]).Hash -ne (Get-FileHash $name).Hash) {
            throw "Runtime mismatch: $dll"
        }
    }
    foreach ($license in Get-ChildItem -LiteralPath licenses -File) {
        $files["licenses/$($license.Name)"] = $license.FullName
    }
    $zip = [IO.Compression.ZipArchive]::new([IO.File]::Create($out), 'Create')
    try {
        foreach ($entry in $files.GetEnumerator()) {
            $source = (Resolve-Path -LiteralPath $entry.Value).Path
            [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $source, $entry.Key)
        }
    } finally { $zip.Dispose() }

    $zip = [IO.Compression.ZipFile]::OpenRead($out)
    try {
        foreach ($entry in $files.GetEnumerator()) {
            $stream = $zip.GetEntry($entry.Key).Open()
            try {
                if ((Get-FileHash -InputStream $stream).Hash -ne (Get-FileHash -LiteralPath $entry.Value).Hash) {
                    throw "Archive verification failed: $($entry.Key)"
                }
            } finally { $stream.Dispose() }
        }
    } finally { $zip.Dispose() }
    Get-FileHash -LiteralPath $out | Format-List
} finally { Pop-Location }
