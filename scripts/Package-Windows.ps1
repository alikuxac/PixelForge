# Run from the source tree using Windows PowerShell 5.1 or PowerShell 7.
[CmdletBinding()]
param(
    [ValidateSet('x64','x86','both')][string]$Architecture = 'x64',
    [ValidateSet('development','stable')][string]$Channel = 'development',
    [switch]$Offline,
    [switch]$PortableOnly
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$Channel = $Channel.ToLowerInvariant()
if ($env:OS -ne 'Windows_NT') { throw 'Build this release on Windows.' }
Add-Type -AssemblyName System.IO.Compression.FileSystem
Add-Type -AssemblyName System.IO.Compression

function New-PixelForgeZip([string]$Directory) {
    $zipPath = "$Directory.zip"
    $zip = [IO.Compression.ZipFile]::Open($zipPath, [IO.Compression.ZipArchiveMode]::Create)
    try {
        $prefix = (Split-Path $Directory -Parent).Length + 1
        foreach ($file in Get-ChildItem -LiteralPath $Directory -Recurse -File -Force) {
            $entry = $file.FullName.Substring($prefix).Replace('\','/')
            $null = [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $file.FullName, $entry)
        }
    } finally { $zip.Dispose() }
    return $zipPath
}

function Get-PixelForgeChecksum([string]$Path) {
    $hash = [Security.Cryptography.SHA256]::Create()
    $stream = [IO.File]::OpenRead($Path)
    try {
        $hex = [BitConverter]::ToString($hash.ComputeHash($stream)).Replace('-', '').ToLowerInvariant()
        return "$hex  $(Split-Path $Path -Leaf)"
    } finally {
        $stream.Dispose()
        $hash.Dispose()
    }
}

function Expand-PixelForgeWiX {
    # Cache only the archive. Verify it before every extraction, including offline.
    $archive = Join-Path $build 'wix314-binaries.zip'
    $digest = '6ac824e1642d6f7277d0ed7ea09411a508f6116ba6fae0aa5f2c7daa2ff43d31'
    if (!(Test-Path -LiteralPath $archive)) {
        if ($Offline) { throw "Missing $archive. Run online once or specify -PortableOnly." }
        $url = 'https://github.com/wixtoolset/wix3/releases/download/wix3141rtm/wix314-binaries.zip'
        Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $archive
    }
    if ((Get-PixelForgeChecksum $archive).Split(' ')[0] -ne $digest) {
        throw "WiX 3.14.1 SHA-256 mismatch. Verify or replace $archive."
    }
    [IO.Compression.ZipFile]::ExtractToDirectory($archive, (Join-Path $stage 'wix'))
}

function New-PixelForgeInstaller([string]$Payload, [string]$Arch) {
    $productName = if ($Channel -eq 'stable') { 'PixelForge' } else { 'PixelForge Development' }
    $installDirectory = if ($Channel -eq 'stable') { 'PixelForge' } else { 'PixelForge Development' }
    $upgradeCode = if ($Channel -eq 'stable') { '5BB8F6A2-D64A-4059-8F74-C2DDE77804FB' } else { 'D8B7670E-7294-44DE-9215-1101B9790701' }
    $definitions = @("-dVersion=$version", "-dPayload=$Payload", "-dIcon=$root/assets/pixelforge.ico", "-dProductName=$productName", "-dInstallDirectory=$installDirectory", "-dUpgradeCode=$upgradeCode")
    if (Test-Path -LiteralPath (Join-Path $Payload 'COPYRIGHT-library.html')) {
        $definitions += '-dIncludeRustDocs=yes'
    }
    & "$stage/wix/candle.exe" -nologo -arch $Arch @definitions -out "$Payload.wixobj" "$PSScriptRoot/PixelForge.wxs"
    if ($LASTEXITCODE) { throw "WiX compiler failed for $Arch." }
    & "$stage/wix/light.exe" -nologo -ext WixUIExtension -cultures:en-us -spdb -out "$Payload.msi" "$Payload.wixobj"
    if ($LASTEXITCODE) { throw "WiX linker failed for $Arch." }
    # Read the embedded cabinet back without installing anything. Dark's
    # standard-dialog reconstruction warnings do not concern the extracted files.
    $check = Join-Path $stage "check-$Arch"
    & "$stage/wix/dark.exe" -nologo -sw1059 -x $check "$Payload.msi" -o "$check.wxs"
    if ($LASTEXITCODE) { throw "Cannot extract the $Arch installer." }
    $product = ([xml](Get-Content -LiteralPath "$check.wxs" -Raw -Encoding UTF8)).Wix.Product
    if ($product.Version -ne $version) { throw "Wrong MSI product version for $Arch." }
    if ($product.GetAttribute('Name') -cne $productName -or [guid]$product.UpgradeCode -ne [guid]$upgradeCode) {
        throw "Wrong MSI build channel for $Arch."
    }
    $installedDirectory = $product.SelectSingleNode(".//*[local-name()='Directory' and @Id='INSTALLDIR']")
    $startMenu = $product.SelectSingleNode(".//*[local-name()='Shortcut' and @Id='StartMenu']")
    if (!$installedDirectory -or $installedDirectory.GetAttribute('Name') -cne $installDirectory -or
        !$startMenu -or $startMenu.GetAttribute('Name') -cne $productName) {
        throw "Wrong MSI install location or shortcut for $Arch."
    }
    $files = @{
        EditorExe = 'pixelforge.exe'
        'pixelforge_mcp.exe' = 'pixelforge-mcp.exe'
        'README.md' = 'README.md'
        'THIRD_PARTY_NOTICES.txt' = 'THIRD-PARTY-NOTICES.txt'
    }
    if (Test-Path -LiteralPath (Join-Path $Payload 'COPYRIGHT-library.html')) {
        $files['COPYRIGHT_library.html'] = 'COPYRIGHT-library.html'
    }
    foreach ($entry in $files.GetEnumerator()) {
        $original = Get-PixelForgeChecksum (Join-Path $Payload $entry.Value)
        $installed = Get-PixelForgeChecksum (Join-Path $check "File/$($entry.Key)")
        if ($original.Split(' ')[0] -ne $installed.Split(' ')[0]) { throw "Bad installer payload for $($entry.Value)." }
    }
    Write-Output "$Arch installer matches the portable binaries, README and license notices."
}

$root = Split-Path $PSScriptRoot -Parent
$build = Join-Path $root 'target'
$stage = Join-Path $build ('package-' + [guid]::NewGuid().ToString('N'))
$dist = Join-Path $root 'dist'
$oldFlags = $env:RUSTFLAGS
$oldEncodedFlags = $env:CARGO_ENCODED_RUSTFLAGS
$oldChannel = $env:PIXELFORGE_CHANNEL
Push-Location -LiteralPath $root
try {
    $json = cargo metadata --no-deps --format-version 1 --locked --offline
    if ($LASTEXITCODE) { throw 'Cannot read workspace version.' }
    $version = (($json | ConvertFrom-Json).packages | Where-Object name -eq pixelforge).version
    $env:PIXELFORGE_CHANNEL = $Channel
    $channelSuffix = if ($Channel -eq 'stable') { '' } else { '-development' }
    $name = "PixelForge-$version$channelSuffix"
    $source = Join-Path $stage "$name-source"
    $null = [IO.Directory]::CreateDirectory($source)
    if (!$PortableOnly) { Expand-PixelForgeWiX }

    # Keep build scripts and proc macros on the host CRT. Only the explicit
    # Windows target needs a static CRT to run without the VC redistributable.
    $env:CARGO_ENCODED_RUSTFLAGS = $null
    $env:RUSTFLAGS = '-C target-feature=+crt-static'
    $artifacts = @()
    $architectures = if ($Architecture -eq 'both') { 'x64','x86' } else { $Architecture }
    foreach ($arch in $architectures) {
        $target = if ($arch -eq 'x86') { 'i686-pc-windows-msvc' } else { 'x86_64-pc-windows-msvc' }
        $portable = Join-Path $stage "$name-windows-$arch"
        $null = [IO.Directory]::CreateDirectory($portable)
        if (!$Offline) {
            cargo fetch --locked --target $target
            if ($LASTEXITCODE) { throw 'Could not fetch locked dependencies.' }
        }
    cargo build --workspace --bins --no-default-features --features builtin-ai --release --locked --offline --target $target --target-dir $build
        if ($LASTEXITCODE) { throw "Windows $arch release build failed." }
        foreach ($binary in 'pixelforge.exe','pixelforge-mcp.exe') {
            Copy-Item -LiteralPath (Join-Path $build "$target/release/$binary") -Destination $portable
        }
        Copy-Item -LiteralPath 'README.md','PLAN.md','scripts/Test-Portable.ps1' -Destination $portable
        & "$PSScriptRoot/Write-Notices.ps1" -Destination $portable -Target $target
        $appZip = New-PixelForgeZip $portable
        & "$PSScriptRoot/Test-Portable.ps1" -Archive $appZip -Architecture $arch -ExpectedVersion $version -Channel $Channel
        $artifacts += $appZip
        if (!$PortableOnly) {
            New-PixelForgeInstaller $portable $arch
            $artifacts += "$portable.msi"
        }
    }

    # Ship source and test fixtures without copying build products or local settings.
    Copy-Item -LiteralPath 'Cargo.toml','Cargo.lock','.gitignore','PLAN.md','README.md' -Destination $source
    foreach ($file in Get-ChildItem -LiteralPath 'crates','scripts','assets','.github/workflows' -File -Recurse) {
        $relative = $file.FullName.Substring($root.Length + 1).Replace('\','/')
        if ($relative -match '^crates/[^/]+/(Cargo\.toml|build\.rs|(src|examples|tests)/.+\.rs|tests/fixtures/.+\.pxo)$' -or
            $relative -match '^(scripts/[^/]+\.(ps1|sh|wxs|txt)|assets/pixelforge\.(ico|png)|\.github/workflows/package\.yml)$') {
            $path = Join-Path $source $relative
            $null = [IO.Directory]::CreateDirectory((Split-Path $path -Parent))
            Copy-Item -LiteralPath $file.FullName -Destination $path
        }
    }
    $sourceZip = New-PixelForgeZip $source
    # Catch a new module or embedded resource left out by the source allowlist.
    $archive = [IO.Compression.ZipFile]::OpenRead($sourceZip)
    try {
        $required = @(Get-Item -LiteralPath 'Cargo.toml','Cargo.lock','README.md','PLAN.md','.gitignore',
            'assets/pixelforge.png','assets/pixelforge.ico','.github/workflows/package.yml',
            'crates/formats/tests/fixtures/glider.pxo','scripts/Apple-bindings-MIT.txt','scripts/PixelForge.wxs',
            'scripts/Apply-DesktopUpdate.sh')
        $required += Get-ChildItem -LiteralPath 'scripts' -Filter '*.ps1' -File
        $required += Get-ChildItem -LiteralPath 'crates' -Recurse -File | Where-Object { $_.Extension -eq '.rs' -or $_.Name -eq 'Cargo.toml' }
        foreach ($file in $required) {
            $relative = $file.FullName.Substring($root.Length + 1).Replace('\','/')
            $entry = $archive.GetEntry("$name-source/$relative")
            if (!$entry -or $entry.Length -ne $file.Length) { throw "Missing or incomplete source file $relative." }
        }
    } finally { $archive.Dispose() }
    $artifacts += $sourceZip
    $sumsName = if ($Channel -eq 'stable') { 'SHA256SUMS.txt' } else { 'SHA256SUMS-development.txt' }
    $sums = Join-Path $stage $sumsName
    $artifacts | ForEach-Object { Get-PixelForgeChecksum $_ } | Set-Content -LiteralPath $sums -Encoding ASCII
    $null = [IO.Directory]::CreateDirectory($dist)
    Copy-Item -LiteralPath ($artifacts + $sums) -Destination $dist -Force
    Write-Output "Release files in $dist"
    Get-Content -LiteralPath $sums
} finally {
    $env:RUSTFLAGS = $oldFlags
    $env:CARGO_ENCODED_RUSTFLAGS = $oldEncodedFlags
    $env:PIXELFORGE_CHANNEL = $oldChannel
    Pop-Location
    if (Test-Path -LiteralPath $stage) {
        $resolved = (Resolve-Path -LiteralPath $stage).Path
        if ($resolved -eq $stage -and (Split-Path $resolved -Parent) -eq $build -and
            (Split-Path $resolved -Leaf) -match '^package-[0-9a-f]{32}$') {
            Remove-Item -LiteralPath $resolved -Recurse -Force
        }
    }
}
