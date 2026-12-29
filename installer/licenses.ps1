# Writes the licenses of everything in our exes that others made, which most of them ask for.
# Fails if one has no license we can include.
param([Parameter(Mandatory)] [string] $Out)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$root = Split-Path $PSScriptRoot
$target = 'x86_64-pc-windows-msvc'

$mit = @'
MIT License

Copyright (c) {0}

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
'@

Push-Location $root
try {
    $metadata = cargo metadata --format-version 1 --locked --filter-platform $target | ConvertFrom-Json -AsHashtable
} finally {
    Pop-Location
}
$packages = @{}
$metadata.packages.ForEach({ $packages[$_.id] = $_ })
$nodes = @{}
$metadata.resolve.nodes.ForEach({ $nodes[$_.id] = $_ })

# What the exes are built from: not what's only for tests or build scripts.
$used = [Collections.Generic.HashSet[string]]::new()
$todo = [Collections.Generic.Stack[string]]::new()
$metadata.packages.Where({ $_.name -in 'yadda-app', 'yadda-mcp' }).ForEach({ $todo.Push($_.id) })
while ($todo.Count) {
    $id = $todo.Pop()
    if (-not $used.Add($id)) { continue }
    foreach ($dependency in $nodes[$id].deps) {
        if ($dependency.dep_kinds.Where({ $null -eq $_.kind })) { $todo.Push($dependency.pkg) }
    }
}

# Many share a text, so each is written once, with who it's for. Compared without the line breaks.
$texts = [ordered]@{}
function Add-Text([string] $name, [string] $text) {
    $key = ($text -replace '\s+', ' ').Trim()
    if (-not $texts.Contains($key)) {
        $texts[$key] = @{ names = [Collections.Generic.List[string]]::new(); text = $text.Trim() }
    }
    if (-not $texts[$key].names.Contains($name)) { $texts[$key].names.Add($name) }
}

Add-Text 'Lucide icons' (Get-Content (Join-Path $root 'crates\app\assets\LICENSE-LUCIDE') -Raw)
Add-Text 'Rust standard library' ($mit -f 'The Rust Project contributors')
$theirs = $used.ForEach({ $packages[$_] }).Where({ $_.source }) | Sort-Object { $_.name }, { $_.version }
foreach ($package in $theirs) {
    $name = "$($package.name) $($package.version)"
    $files = Get-ChildItem (Split-Path $package.manifest_path) |
        Where-Object Name -Match '^(licen[sc]e|copying|copyright|notice|unlicense)' |
        ForEach-Object { if ($_.PSIsContainer) { Get-ChildItem $_ -File -Recurse } else { $_ } } |
        Where-Object { $_.Extension -ne '.rs' -and $_.Length }
    foreach ($file in $files) { Add-Text $name (Get-Content $file -Raw) }
    if ($files) { continue }
    if ($package.license -notmatch '\bMIT\b(?!-)' -or $package.license -match '\bAND\b') {
        throw "$name ($($package.license)) has no license text. Add it to licenses.ps1."
    }
    # It says it's MIT, but the text isn't in the package.
    Add-Text $name ($mit -f "The $($package.name) authors")
}

$line = '=' * 80
$parts = @("Yadda is made with the work of others. These are their licenses. Yadda's own is in LICENSE.txt.")
$parts += $texts.Values.ForEach({ "$line`n$($_.names -join ', ')`n$line`n`n$($_.text -replace "`r", '')" })
Set-Content $Out ($parts -join "`n`n")
Write-Host "Licenses of $(@($theirs).Count) libraries, $($texts.Count) texts"
