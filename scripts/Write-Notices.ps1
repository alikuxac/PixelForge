param(
    [Parameter(Mandatory)][string]$Destination,
    [string]$Target = 'x86_64-pc-windows-msvc'
)

$ErrorActionPreference = 'Stop'
$encoding = [Console]::OutputEncoding
try {
    [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
    $json = cargo metadata --locked --offline --filter-platform $Target --format-version 1
    if ($LASTEXITCODE) { throw "Could not read locked dependencies for $Target." }
    $metadata = $json | ConvertFrom-Json
} finally {
    [Console]::OutputEncoding = $encoding
}
$packages = $metadata.packages | Where-Object source | Sort-Object name, version
if (!$packages) { throw 'No external dependencies found.' }

$sysroot = rustc --print sysroot
if ($LASTEXITCODE) { throw 'Could not locate the Rust toolchain.' }
$rust = rustc --version
$library = Join-Path $sysroot 'share/doc/rust/COPYRIGHT-library.html'
if (Test-Path -LiteralPath $library) {
    Copy-Item -LiteralPath $library -Destination $Destination
    $libraryNotice = 'See COPYRIGHT-library.html for the Rust standard library notices.'
} else {
    Write-Warning 'Rust library notices unavailable. Install rust-docs to include them offline.'
    $libraryNotice = "Rust standard library sources and licenses at https://github.com/rust-lang/rust/tree/$(($rust -split ' ')[1])/library"
}

# Several published crates omit their repository's license files. Reuse the
# matching standard texts from dependencies in this same locked resolution.
$apache = Join-Path (Split-Path ($packages | Where-Object name -eq anyhow).manifest_path) 'LICENSE-APACHE'
$texts = [Collections.Generic.Dictionary[string,int]]::new()
$index = foreach ($package in $packages) {
    $dir = Split-Path $package.manifest_path
    $name = $package.name
    "`r`n=== $name $($package.version) ==="
    $package.license
    $package.authors -join ', '
    $package.repository
    $files = @(Get-ChildItem -LiteralPath $dir -File | Where-Object Name -Match '^(licen[cs]e|copying|copyright|notice)')
    if (!$files.Count) {
        switch -Regex ($package.license) {
            'Apache-2.0' { $files += Get-Item -LiteralPath $apache }
            '^BSL-1.0$' {
                $boost = Join-Path (Split-Path ($packages | Where-Object name -eq error-code).manifest_path) 'LICENSE'
                $files += Get-Item -LiteralPath $boost
            }
            '^MIT$' {
                if ($package.repository -notmatch '^https?://github.com/(madsmtm/objc2|SSheldon/(rust-block|rust-dispatch|malloc_buf))$') {
                    throw "Review missing MIT license text for $name."
                }
                $files += Get-Item -LiteralPath (Join-Path $PSScriptRoot 'Apple-bindings-MIT.txt')
            }
            '^CC0-1.0$' { 'https://creativecommons.org/publicdomain/zero/1.0/legalcode' }
            default { throw "Review missing license texts for $name." }
        }
    }
    if ($name -eq 'epaint_default_fonts') {
        'Embedded fonts: Hack Regular, Noto Emoji, Ubuntu Light and emoji-icon-font'
        $files += Get-ChildItem -LiteralPath (Join-Path $dir 'fonts') -Filter '*.txt' -File
    }
    if ($name -eq 'ring') {
        $files += Get-ChildItem -LiteralPath (Join-Path $dir 'src/polyfill/once_cell') -Filter 'LICENSE-*' -File
    }
    foreach ($file in $files) {
        $body = [IO.File]::ReadAllText($file.FullName)
        if (!$texts.ContainsKey($body)) { $texts.Add($body, $texts.Count + 1) }
        "[$($texts[$body])] $($file.Name)"
    }
}

& {
    "PixelForge third-party notices for $Target"
    'Includes build, test and optional dependencies. Numbers refer to the texts below.'
    $rust
    $libraryNotice
    $index
    foreach ($item in ($texts.GetEnumerator() | Sort-Object Value)) {
        "`r`n[$($item.Value)]"
        $item.Key
    }
} | Set-Content -LiteralPath (Join-Path $Destination 'THIRD-PARTY-NOTICES.txt') -Encoding UTF8
