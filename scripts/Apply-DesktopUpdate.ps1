# Run only after the editor has verified a GitHub package's SHA-256.
[CmdletBinding()]
param([Parameter(Mandatory=$true)][string]$Plan, [switch]$NoRestart)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$planData = Get-Content -LiteralPath $Plan -Raw -Encoding UTF8 | ConvertFrom-Json
$stage = [IO.Path]::GetFullPath($planData.stage).TrimEnd('\')
$target = [IO.Path]::GetFullPath($planData.target).TrimEnd('\')
$stagePrefix = $stage + '\'
$targetPrefix = $target + '\'
if ($stage -ine [IO.Path]::GetFullPath($PSScriptRoot).TrimEnd('\') -or
    !(Split-Path $stage -Leaf).StartsWith('pixelforge-update-') -or
    $target -ieq [IO.Path]::GetPathRoot($target).TrimEnd('\') -or
    $target.StartsWith($stagePrefix, [StringComparison]::OrdinalIgnoreCase) -or $target -ieq $stage) { throw 'Unsafe update directory.' }
foreach ($path in $planData.ready, $planData.package, $planData.payload) {
    if (![IO.Path]::GetFullPath($path).StartsWith($stagePrefix, [StringComparison]::OrdinalIgnoreCase)) { throw 'Update files must stay in the staging directory.' }
}
if ([IO.Path]::GetFullPath($planData.executable) -ine (Join-Path $target 'pixelforge.exe') -or
    $planData.mode -notin 'portable','msi' -or [int]$planData.pid -le 0) { throw 'Invalid update plan.' }
[IO.File]::WriteAllText($planData.ready, 'ready')
$changes = New-Object 'System.Collections.Generic.List[object]'
$backup = Join-Path $target ('.pixelforge-backup-' + [guid]::NewGuid().ToString('N'))
$applied = $false
$processExited = $false
try {
    $running = Get-Process -Id $planData.pid -ErrorAction SilentlyContinue
    if ($running) { Wait-Process -Id $planData.pid -Timeout 120 }
    $processExited = $true
    if ($planData.mode -eq 'msi') {
        # Same UpgradeCode plus AllowSameVersionUpgrades also upgrades 0.0.1 betas.
        $argsList = @('/i', ('"' + $planData.package + '"'), '/passive', '/norestart')
        $process = Start-Process -FilePath msiexec.exe -ArgumentList $argsList -Verb RunAs -WindowStyle Hidden -Wait -PassThru
        if ($process.ExitCode -notin 0,3010,1641) { throw "Windows Installer returned $($process.ExitCode). Your previous installation is retained." }
        if (!(Test-Path -LiteralPath $planData.executable -PathType Leaf)) { throw 'The installed application could not be found.' }
    } else {
        if (!(Test-Path -LiteralPath (Join-Path $target 'pixelforge.exe') -PathType Leaf) -or
            !(Test-Path -LiteralPath (Join-Path $planData.payload 'pixelforge.exe') -PathType Leaf)) { throw 'Application executable is missing.' }
        $files = @(Get-ChildItem -LiteralPath $planData.payload -Recurse -File | Sort-Object Name)
        if (!$files.Count) { throw 'The update is empty.' }
        foreach ($file in $files) {
            $relative = $file.FullName.Substring($planData.payload.TrimEnd('\').Length + 1)
            $destination = [IO.Path]::GetFullPath((Join-Path $target $relative))
            if (!$destination.StartsWith($targetPrefix, [StringComparison]::OrdinalIgnoreCase)) { throw 'Unsafe update payload.' }
            $ancestor = Split-Path $destination -Parent
            while ($ancestor.Length -ge $target.Length) {
                if ((Test-Path -LiteralPath $ancestor) -and ((Get-Item -LiteralPath $ancestor -Force).Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw 'Update destination contains a link or junction.' }
                $ancestor = Split-Path $ancestor -Parent
            }
            if ((Test-Path -LiteralPath $destination) -and ((Get-Item -LiteralPath $destination -Force).Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw 'Update destination contains a link.' }
            $previous = Join-Path $backup $relative
            if (Test-Path -LiteralPath $destination -PathType Container) { throw 'A folder conflicts with an application file.' }
            $change = [pscustomobject]@{ Destination = $destination; Previous = $previous; Moved = $false; Copied = $false }
            $changes.Add($change)
            if (Test-Path -LiteralPath $destination -PathType Leaf) {
                $null = New-Item -ItemType Directory -Path (Split-Path $previous -Parent) -Force
                Move-Item -LiteralPath $destination -Destination $previous
                $change.Moved = $true
            }
            $null = New-Item -ItemType Directory -Path (Split-Path $destination -Parent) -Force
            $change.Copied = $true
            Copy-Item -LiteralPath $file.FullName -Destination $destination
        }
    }
    $applied = $true
} catch {
    $message = 'The update could not be applied. ' + $_.Exception.Message
    for ($i = $changes.Count - 1; $i -ge 0; $i--) {
        $change = $changes[$i]
        try {
            if ($change.Copied -and (Test-Path -LiteralPath $change.Destination -PathType Leaf)) { Remove-Item -LiteralPath $change.Destination -Force }
            if ($change.Moved) { Move-Item -LiteralPath $change.Previous -Destination $change.Destination -Force }
        } catch { $message += " Recovery copy retained at $($change.Previous)." }
    }
    $null = New-Item -ItemType Directory -Path (Split-Path $planData.error_file -Parent) -Force
    [IO.File]::WriteAllText($planData.error_file, $message)
}
$restart = if ($applied) { $planData.executable } else { $planData.previous_executable }
if ($processExited -and !$NoRestart -and (Test-Path -LiteralPath $restart -PathType Leaf)) {
    Start-Process -FilePath $restart -WorkingDirectory (Split-Path $restart -Parent)
}
if ($applied) {
    if ($backup.StartsWith($targetPrefix, [StringComparison]::OrdinalIgnoreCase) -and
        (Split-Path $backup -Leaf).StartsWith('.pixelforge-backup-') -and (Test-Path -LiteralPath $backup)) {
        Remove-Item -LiteralPath $backup -Recurse -Force -ErrorAction SilentlyContinue
    }
    # The absolute stage was checked against this script's uniquely named directory.
    Remove-Item -LiteralPath $stage -Recurse -Force -ErrorAction SilentlyContinue
    exit 0
}
exit 1

