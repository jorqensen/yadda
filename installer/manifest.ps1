# Writes latest.json, which Yadda reads to find updates: the version and the installer's hash,
# signed. The private key (PEM) is in UPDATE_SIGNING_KEY. Read by crates\app\src\update.rs.
param(
    [Parameter(Mandatory)] [string] $Version,
    [Parameter(Mandatory)] [string] $Installer,
    [Parameter(Mandatory)] [string] $Url,
    [Parameter(Mandatory)] [string] $Out,
    # What the installed Yaddas have. Another key than theirs would leave them without updates.
    [string] $PublicKey = (Join-Path $PSScriptRoot 'update-key.pub')
)
$ErrorActionPreference = 'Stop'
$key = [Security.Cryptography.ECDsa]::Create()
$key.ImportFromPem($env:UPDATE_SIGNING_KEY)
$point = $key.ExportParameters($false).Q
$public = [Convert]::ToHexString($point.X + $point.Y).ToLower()
if ($key.KeySize -ne 256 -or $public -ne "$(Get-Content $PublicKey -Raw)".Trim()) {
    throw "The signing key doesn't belong to $PublicKey."
}

$hash = (Get-FileHash $Installer -Algorithm SHA256).Hash.ToLower()
$release = [ordered]@{ version = $Version; url = $Url; sha256 = $hash } | ConvertTo-Json -Compress
# As text, so what's signed is exactly what's read.
$signature = $key.SignData([Text.Encoding]::UTF8.GetBytes($release), 'SHA256')
[ordered]@{ release = $release; signature = [Convert]::ToHexString($signature).ToLower() } |
    ConvertTo-Json | Set-Content $Out
