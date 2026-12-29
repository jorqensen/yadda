# Builds what we ship, in target\dist: the portable zip and, if Inno Setup is installed, the installer.
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$root = Split-Path $PSScriptRoot
$dist = Join-Path $root 'target\dist'
Push-Location $root
try {
    cargo build --release --locked
    $version = (cargo metadata --no-deps --format-version 1 | ConvertFrom-Json).packages.Where({ $_.name -eq 'yadda-app' }).version

    if (Test-Path $dist) { Remove-Item $dist -Recurse }
    $files = Join-Path $dist 'files'
    New-Item $files -ItemType Directory | Out-Null
    Copy-Item target\release\yadda.exe, target\release\yadda-mcp.exe $files
    Copy-Item LICENSE (Join-Path $files 'LICENSE.txt')
    Copy-Item crates\app\assets\LICENSE-LUCIDE (Join-Path $files 'LICENSE-LUCIDE.txt')

    # In a folder of its own. Has no `data` folder, so unzipping a new version over it keeps the snippets.
    $portable = Join-Path $dist 'portable\Yadda'
    Copy-Item $files $portable -Recurse -Container
    New-Item (Join-Path $portable 'portable') -ItemType File | Out-Null
    Compress-Archive $portable (Join-Path $dist 'Yadda-Portable.zip')

    $iscc = @(
        (Get-Command iscc -ErrorAction Ignore).Source
        "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
        "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
    ).Where({ $_ -and (Test-Path $_) }, 'First')
    if ($iscc) {
        & $iscc[0] /Qp "/DVersion=$version" "/DFiles=$files" "/O$dist" installer\yadda.iss
    } elseif ($env:CI) {
        throw 'Inno Setup is missing.'
    } else {
        Write-Warning 'Inno Setup 6 is missing, so there is no installer.'
    }
    Get-ChildItem $dist -File | Format-Table Name, Length
} finally {
    Pop-Location
}
