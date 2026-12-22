#Requires -Version 7.4
# Build on a Mac with the Xcode command line tools. The app and MCP bridge
# must both run on this host so that the release checks exercise the payload.
[CmdletBinding()]
param(
    [ValidateSet('development','stable')][string]$Channel = 'development',
    [switch]$Offline
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$Channel = $Channel.ToLowerInvariant()
$PSNativeCommandUseErrorActionPreference = $true
if (!$IsMacOS) { throw 'Build this release on macOS.' }
$arch = uname -m
switch ($arch) {
    'arm64'  { $target = 'aarch64-apple-darwin'; $label = 'arm64' }
    'x86_64' { $target = 'x86_64-apple-darwin'; $label = 'x64' }
    default  { throw "Unsupported Mac architecture $arch." }
}

$root = Split-Path $PSScriptRoot -Parent
$build = Join-Path $root 'target'
$stage = Join-Path $build ('package-' + [guid]::NewGuid().ToString('N'))
$dist = Join-Path $root 'dist'
$oldDeploymentTarget = $env:MACOSX_DEPLOYMENT_TARGET
$oldChannel = $env:PIXELFORGE_CHANNEL
Push-Location -LiteralPath $root
try {
    $env:MACOSX_DEPLOYMENT_TARGET = '11.0'
    $env:PIXELFORGE_CHANNEL = $Channel
    $json = cargo metadata --no-deps --format-version 1 --locked --offline
    $version = (($json | ConvertFrom-Json).packages | Where-Object name -eq pixelforge).version
    $channelSuffix = if ($Channel -eq 'stable') { '' } else { '-development' }
    $name = "PixelForge-$version$channelSuffix-macos-$label"
    $displayName = if ($Channel -eq 'stable') { 'PixelForge' } else { 'PixelForge Development' }
    $appName = if ($Channel -eq 'stable') { 'PixelForge.app' } else { 'PixelForge Development.app' }
    if (!$Offline) { cargo fetch --locked --target $target }
    cargo build --workspace --bins --no-default-features --features builtin-ai --release --locked --offline --target $target --target-dir $build

    $app = Join-Path $stage $appName
    $bin = Join-Path $app 'Contents/MacOS'
    $resources = Join-Path $app 'Contents/Resources'
    $icons = Join-Path $stage 'PixelForge.iconset'
    foreach ($dir in $bin,$resources,$icons) { $null = [IO.Directory]::CreateDirectory($dir) }
    foreach ($binary in 'pixelforge','pixelforge-mcp') {
        Copy-Item -LiteralPath "$build/$target/release/$binary" -Destination $bin
        chmod 755 "$bin/$binary"
        lipo "$bin/$binary" -verify_arch $arch
    }
    Copy-Item -LiteralPath 'README.md' -Destination $resources
    & "$PSScriptRoot/Write-Notices.ps1" -Destination $resources -Target $target

    foreach ($size in 16,32,128,256,512) {
        $icon = "$icons/icon_" + $size + 'x' + $size
        $double = 2 * $size
        sips -z $size $size assets/pixelforge.png --out "$icon.png" | Out-Null
        sips -z $double $double assets/pixelforge.png --out "$icon@2x.png" | Out-Null
    }
    iconutil -c icns $icons -o "$resources/PixelForge.icns"
    @"
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key><string>en</string>
    <key>CFBundleExecutable</key><string>pixelforge</string>
    <key>CFBundleIconFile</key><string>PixelForge.icns</string>
    <key>CFBundleIdentifier</key><string>$(if ($Channel -eq 'stable') { 'app.pixelforge.editor' } else { 'app.pixelforge.editor.development' })</string>
    <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
    <key>CFBundleName</key><string>$displayName</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>LSMinimumSystemVersion</key><string>$env:MACOSX_DEPLOYMENT_TARGET</string>
    <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
"@ | Set-Content -LiteralPath "$app/Contents/Info.plist" -Encoding utf8NoBOM
    plutil -lint "$app/Contents/Info.plist"
    # Ad hoc signatures support local builds, without publishing credentials.
    codesign --force --sign - "$bin/pixelforge-mcp"
    codesign --force --sign - $app
    ditto -c -k --keepParent $app "$stage/$name.zip"
    ditto -x -k "$stage/$name.zip" "$stage/extracted"
    $extracted = "$stage/extracted/$appName"
    codesign --verify --deep --strict $extracted
    & "$PSScriptRoot/Test-Portable.ps1" -AppBundle $extracted -ExpectedVersion $version -Channel $Channel

    $pkgIdentifier = if ($Channel -eq 'stable') { 'app.pixelforge.editor.pkg' } else { 'app.pixelforge.editor.development.pkg' }
    pkgbuild --component $app --install-location /Applications --identifier $pkgIdentifier --version $version "$stage/$name.pkg"
    $payload = pkgutil --payload-files "$stage/$name.pkg"
    foreach ($binary in 'pixelforge','pixelforge-mcp') {
        if (!($payload -match "$([regex]::Escape($appName))/Contents/MacOS/$binary$")) { throw "Missing $binary in installer." }
    }
    foreach ($resource in Get-ChildItem -LiteralPath $resources -File) {
        $suffix = [regex]::Escape("$appName/Contents/Resources/$($resource.Name)")
        if (!($payload -cmatch "$suffix$")) { throw "Missing $($resource.Name) in installer." }
    }
    $null = [IO.Directory]::CreateDirectory($dist)
    $artifacts = "$stage/$name.zip","$stage/$name.pkg"
    $sums = $artifacts | ForEach-Object { (Get-FileHash -LiteralPath $_ -Algorithm SHA256).Hash.ToLowerInvariant() + '  ' + (Split-Path $_ -Leaf) }
    Copy-Item -LiteralPath $artifacts -Destination $dist -Force
    $sumsName = if ($Channel -eq 'stable') { 'SHA256SUMS.txt' } else { 'SHA256SUMS-development.txt' }
    $sums | Set-Content -LiteralPath "$dist/$sumsName" -Encoding ascii
    $sums
} finally {
    $env:MACOSX_DEPLOYMENT_TARGET = $oldDeploymentTarget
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
