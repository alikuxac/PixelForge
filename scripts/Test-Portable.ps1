# Test a Windows portable directory or release ZIP, or an extracted macOS app.
[CmdletBinding()]
param(
    [string]$Archive,
    [switch]$LaunchEditor,
    [ValidateSet('x64','x86')][string]$Architecture,
    [string]$AppBundle,
    [string]$ExpectedVersion,
    [ValidateSet('development','stable')][string]$Channel = 'stable',
    [string]$InstalledDirectory
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if ($AppBundle) {
    if ($PSVersionTable.PSEdition -ne 'Core' -or !$IsMacOS) { throw 'Test an app bundle on macOS.' }
    if ($Archive -or $LaunchEditor -or $Architecture -or $InstalledDirectory) { throw 'Use -AppBundle for a Mac package.' }
} elseif ($env:OS -ne 'Windows_NT') { throw 'Supply -AppBundle on macOS.' }
if ($Archive -and $InstalledDirectory) { throw 'Specify one Windows package to test.' }

function Start-PixelForgeCheck([string]$Binary, [string]$Arguments = '') {
    $start = [Diagnostics.ProcessStartInfo]::new((Join-Path $appDir $Binary), $Arguments)
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.RedirectStandardInput = $true
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    $start.WorkingDirectory = $scratch
    # Never inherit a developer PATH, provider settings or the user's recovery folder.
    $vars = $start.EnvironmentVariables
    $vars.Clear()
    if ($AppBundle) {
        $vars['HOME'] = $scratch
        $vars['TMPDIR'] = $scratch
        $vars['PATH'] = '/usr/bin:/bin'
    } else {
        $vars['SystemRoot'] = $env:SystemRoot
        $vars['WINDIR'] = $env:SystemRoot
        $vars['PATH'] = "$env:SystemRoot\System32;$env:SystemRoot"
        foreach ($key in 'TEMP','TMP','USERPROFILE','LOCALAPPDATA','APPDATA') {
            $vars[$key] = $scratch
        }
    }
    $vars['PIXELFORGE_MCP_INSTANCE'] = [guid]::NewGuid().ToString('N')
    return [Diagnostics.Process]::Start($start)
}

function Read-PixelForgeReply([Diagnostics.Process]$Bridge, [int]$Id) {
    $line = $Bridge.StandardOutput.ReadLineAsync()
    if (!$line.Wait(15000) -or !$line.Result) { throw "Missing MCP reply $Id" }
    $reply = $line.Result | ConvertFrom-Json
    if ($reply.id -ne $Id -or $reply.jsonrpc -ne '2.0') { throw "Unexpected MCP reply $Id" }
    return $reply.result
}

function Close-PixelForgeCheck([Diagnostics.Process]$Process) {
    if (!$Process.HasExited) {
        $Process.Kill()
        $Process.WaitForExit()
    }
    $Process.Dispose()
}

function Test-PixelForgeWindowsPayload {
    foreach ($file in 'pixelforge.exe','pixelforge-mcp.exe') {
        $reader = [IO.BinaryReader]::new([IO.File]::OpenRead((Join-Path $appDir $file)))
        try {
            $reader.BaseStream.Position = 0x3C
            $reader.BaseStream.Position = $reader.ReadUInt32()
            if ($reader.ReadUInt32() -ne 0x4550) { throw "Invalid PE file $file" }
            $actual = switch ($reader.ReadUInt16()) {
                0x014C { 'x86' }
                0x8664 { 'x64' }
                default { throw "Unsupported architecture in $file" }
            }
            if (!$Architecture) { $Architecture = $actual }
            if ($actual -ne $Architecture) { throw "Expected $Architecture but $file contains $actual." }
        } finally { $reader.Dispose() }
    }
    if ($Architecture -eq 'x64' -and ![Environment]::Is64BitOperatingSystem) {
        throw 'Extract the x86 build for 32-bit Windows.'
    }
    $files = 'pixelforge.exe','pixelforge-mcp.exe','README.md','THIRD-PARTY-NOTICES.txt'
    if (!$InstalledDirectory) { $files += 'PLAN.md','Test-Portable.ps1' }
    foreach ($file in $files) {
        if (!(Test-Path -LiteralPath (Join-Path $appDir $file) -PathType Leaf)) { throw "Missing $file" }
    }
}

$tempRoot = [IO.Path]::GetTempPath()
$scratch = Join-Path $tempRoot ("PixelForge test " + [guid]::NewGuid().ToString('N'))
$null = [IO.Directory]::CreateDirectory($scratch)
try {
    $appDir = $PSScriptRoot
    if ($InstalledDirectory) { $appDir = (Resolve-Path -LiteralPath $InstalledDirectory).Path }
    if ($Archive) {
        Add-Type -AssemblyName System.IO.Compression.FileSystem
        $extracted = Join-Path $scratch 'Extracted'
        [IO.Compression.ZipFile]::ExtractToDirectory((Resolve-Path -LiteralPath $Archive).Path, $extracted)
        $folders = @(Get-ChildItem -LiteralPath $extracted -Directory)
        if ($folders.Count -ne 1) { throw 'Expected one portable folder in the ZIP.' }
        $appDir = $folders[0].FullName
        if (!$Architecture -and $folders[0].Name -match '-windows-(x64|x86)$') { $Architecture = $Matches[1] }
        $channelSuffix = if ($Channel -eq 'stable') { '' } else { '-development' }
        if ($ExpectedVersion -and $folders[0].Name -ne "PixelForge-$ExpectedVersion$channelSuffix-windows-$Architecture") {
            throw 'Unexpected version or architecture in the portable folder name.'
        }
    }
    if ($AppBundle) {
        $expectedBundleName = if ($Channel -eq 'stable') { 'PixelForge.app' } else { 'PixelForge Development.app' }
        if ((Split-Path $AppBundle -Leaf) -ne $expectedBundleName) { throw "Expected $expectedBundleName." }
        $appDir = Join-Path $AppBundle 'Contents/MacOS'
        $suffix = ''
        $resources = Join-Path $AppBundle 'Contents/Resources'
        $plist = Join-Path $AppBundle 'Contents/Info.plist'
        $editorVersion = plutil -extract CFBundleShortVersionString raw -o - $plist
        if ($LASTEXITCODE -or !$editorVersion) { throw 'Cannot read the app version.' }
        $bundleVersion = plutil -extract CFBundleVersion raw -o - $plist
        if ($LASTEXITCODE -or $bundleVersion -ne $editorVersion) { throw 'Inconsistent bundle version.' }
        $expectedIdentifier = if ($Channel -eq 'stable') { 'app.pixelforge.editor' } else { 'app.pixelforge.editor.development' }
        $identifier = plutil -extract CFBundleIdentifier raw -o - $plist
        if ($LASTEXITCODE -or $identifier -ne $expectedIdentifier) { throw 'Unexpected app build channel.' }
        foreach ($file in 'README.md','PixelForge.icns','THIRD-PARTY-NOTICES.txt') {
            if (!(Test-Path -LiteralPath (Join-Path $resources $file) -PathType Leaf)) { throw "Missing $file" }
        }
    } else {
        Test-PixelForgeWindowsPayload
        $suffix = '.exe'
        $info = [Diagnostics.FileVersionInfo]::GetVersionInfo((Join-Path $appDir 'pixelforge.exe'))
        $expectedProduct = if ($Channel -eq 'stable') { 'PixelForge' } else { 'PixelForge Development' }
        if ($info.ProductName -ne $expectedProduct) { throw 'Unexpected editor build channel.' }
        $editorVersion = $info.ProductVersion
        if (!$editorVersion -or $info.FileVersion -ne $editorVersion) { throw 'Inconsistent editor version.' }
        $resources = $appDir
    }
    if ($ExpectedVersion -and $ExpectedVersion -ne $editorVersion) { throw "Expected $ExpectedVersion, found $editorVersion." }
    $heading = Get-Content -LiteralPath (Join-Path $resources 'README.md') -TotalCount 1 -Encoding UTF8
    if ($heading -ne "# PixelForge $editorVersion") { throw 'README version does not match the editor.' }

    $editor = Start-PixelForgeCheck "pixelforge$suffix" '--smoke-test'
    try {
        $errors = $editor.StandardError.ReadToEndAsync()
        if (!$editor.WaitForExit(30000)) { throw 'Offline editor check timed out.' }
        if ($editor.ExitCode -ne 0) { throw "Offline editor check failed ($($editor.ExitCode)). $($errors.Result)" }
        Write-Output 'Offline edit, undo, redo, animation, save, reopen and PNG round trip passed.'
    } finally { Close-PixelForgeCheck $editor }

    $bridge = Start-PixelForgeCheck "pixelforge-mcp$suffix"
    try {
        $bridge.StandardInput.WriteLine('{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"portable-test","version":"1"}}}')
        $hello = Read-PixelForgeReply $bridge 1
        if ($hello.serverInfo.name -ne 'pixelforge-mcp') { throw 'Unexpected MCP server.' }
        if ($hello.serverInfo.version -ne $editorVersion) { throw 'MCP version does not match the editor.' }
        Write-Output "Editor, documentation and MCP versions match $editorVersion."
        $bridge.StandardInput.WriteLine('{"jsonrpc":"2.0","method":"notifications/initialized"}')
        $bridge.StandardInput.WriteLine('{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}')
        $tools = (Read-PixelForgeReply $bridge 2).tools
        $expected = 'export_custom','get_selection','inspect_document','list_documents','proposal_status','propose_edits','render_preview'
        if (Compare-Object $expected $tools.name) { throw 'Unexpected MCP tool list.' }
        $bridge.StandardInput.WriteLine('{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"list_documents","arguments":{}}}')
        $listing = Read-PixelForgeReply $bridge 3
        if ($listing.isError -or $listing.structuredContent.documents.Count) { throw 'Expected no shared projects.' }
        $bridge.StandardInput.Close()
        if (!$bridge.WaitForExit(10000) -or $bridge.ExitCode -ne 0) { throw 'MCP bridge failed to shut down.' }
        Write-Output 'MCP startup, seven tools and empty document list passed.'
    } finally { Close-PixelForgeCheck $bridge }

    if ($LaunchEditor) {
        $editor = Start-PixelForgeCheck 'pixelforge.exe'
        try {
            $timer = [Diagnostics.Stopwatch]::StartNew()
            do {
                Start-Sleep -Milliseconds 200
                $editor.Refresh()
                if ($editor.HasExited) { throw "Editor exited during startup. $($editor.StandardError.ReadToEnd())" }
                if ($timer.Elapsed.TotalSeconds -ge 45) { throw "No editor canvas. Window title was $($editor.MainWindowTitle)" }
            } until ($editor.MainWindowTitle -like "Untitled*$expectedProduct" -and $editor.Responding)
            if (!$editor.CloseMainWindow() -or !$editor.WaitForExit(10000) -or $editor.ExitCode -ne 0) {
                throw 'Editor did not close cleanly.'
            }
            Write-Output 'Native editor window opened and closed cleanly.'
        } finally { Close-PixelForgeCheck $editor }
    }
} finally {
    $resolved = (Resolve-Path -LiteralPath $scratch).Path
    if ($resolved -eq $scratch -and (Split-Path $resolved -Leaf) -match '^PixelForge test [0-9a-f]{32}$') {
        Remove-Item -LiteralPath $resolved -Recurse -Force
    }
}
