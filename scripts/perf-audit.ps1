Set-StrictMode -Version Latest

function Convert-BytesToMiB {
    param([long]$Bytes)

    return [Math]::Round($Bytes / 1MB, 3)
}

function Resolve-ArtifactPath {
    param(
        [string]$RepositoryRoot,
        [string]$RequestedArtifactPath,
        [string]$RequestedProfile
    )

    if (-not [string]::IsNullOrWhiteSpace($RequestedArtifactPath)) {
        return (Resolve-Path -LiteralPath $RequestedArtifactPath).Path
    }

    $profileDirectory = if ($RequestedProfile -eq "release") { "release" } else { "debug" }
    return Join-Path $RepositoryRoot "target\$profileDirectory\bluetooth_receiver.exe"
}

function Get-DirectoryFileSize {
    param([string]$Path)

    $sum = Get-ChildItem -LiteralPath $Path -Recurse -File -ErrorAction Stop |
        Measure-Object -Property Length -Sum
    if ($null -eq $sum -or $null -eq $sum.Sum) {
        return 0
    }

    return [long]$sum.Sum
}

function Get-RuntimeFiles {
    param([string]$ArtifactDirectory)

    $runtimeExtensions = @(".exe", ".dll", ".pdb")
    return @(Get-ChildItem -LiteralPath $ArtifactDirectory -File -ErrorAction Stop |
        Where-Object { $runtimeExtensions -contains $_.Extension.ToLowerInvariant() })
}

function Measure-FileLengthSum {
    param([object[]]$Files)

    $sum = $Files | Measure-Object -Property Length -Sum
    if ($null -eq $sum -or $null -eq $sum.Sum) {
        return 0
    }

    return [long]$sum.Sum
}

function New-FileMetric {
    param([System.IO.FileInfo]$File)

    return [ordered]@{
        name = $File.Name
        path = $File.FullName
        extension = $File.Extension
        bytes = $File.Length
        mib = Convert-BytesToMiB -Bytes $File.Length
    }
}

function New-ArtifactAudit {
    param(
        [System.IO.FileInfo]$Artifact,
        [string]$Profile
    )

    $artifactDirectory = Split-Path -Parent $Artifact.FullName
    $runtimeFiles = @(Get-RuntimeFiles -ArtifactDirectory $artifactDirectory)
    $runtimeBytes = Measure-FileLengthSum -Files $runtimeFiles
    $dllFiles = @($runtimeFiles | Where-Object { $_.Extension.ToLowerInvariant() -eq ".dll" })
    $dllBytes = Measure-FileLengthSum -Files $dllFiles
    $pdbFiles = @($runtimeFiles | Where-Object { $_.Extension.ToLowerInvariant() -eq ".pdb" })
    $pdbBytes = Measure-FileLengthSum -Files $pdbFiles
    $profileDirectoryBytes = Get-DirectoryFileSize -Path $artifactDirectory
    $largestFiles = @($runtimeFiles | Sort-Object Length -Descending | Select-Object -First 10 |
        ForEach-Object { New-FileMetric -File $_ })

    return [ordered]@{
        path = $Artifact.FullName
        profile = $Profile
        last_write_time_utc = $Artifact.LastWriteTimeUtc.ToString("o")
        exe_bytes = $Artifact.Length
        exe_mib = Convert-BytesToMiB -Bytes $Artifact.Length
        pdb_bytes = $pdbBytes
        pdb_mib = Convert-BytesToMiB -Bytes $pdbBytes
        dll_total_bytes = $dllBytes
        dll_total_mib = Convert-BytesToMiB -Bytes $dllBytes
        runtime_file_count = $runtimeFiles.Count
        runtime_bundle_bytes = $runtimeBytes
        runtime_bundle_mib = Convert-BytesToMiB -Bytes $runtimeBytes
        profile_directory_bytes = $profileDirectoryBytes
        profile_directory_mib = Convert-BytesToMiB -Bytes $profileDirectoryBytes
        largest_files = $largestFiles
    }
}

function New-PackageAudit {
    param(
        [System.IO.FileInfo]$Artifact,
        [bool]$Enabled,
        [string]$OutputDirectory
    )

    $artifactDirectory = Split-Path -Parent $Artifact.FullName
    $runtimeFiles = @(Get-RuntimeFiles -ArtifactDirectory $artifactDirectory)
    $includedFiles = @($runtimeFiles | ForEach-Object { $_.Name })
    if (-not $Enabled) {
        return [ordered]@{
            zip_enabled = $false
            zip_path = $null
            zip_bytes = $null
            zip_mib = $null
            compression_ratio = $null
            included_files = $includedFiles
        }
    }

    New-Item -ItemType Directory -Path $OutputDirectory -Force | Out-Null
    $timestamp = Get-Date -Format "yyyyMMdd-HHmmss"
    $zipPath = Join-Path $OutputDirectory "bluetooth-receiver-runtime-$timestamp.zip"
    Compress-Archive -LiteralPath $runtimeFiles.FullName -DestinationPath $zipPath -Force
    $zip = Get-Item -LiteralPath $zipPath
    $runtimeBytes = Measure-FileLengthSum -Files $runtimeFiles
    $ratio = if ($runtimeBytes -gt 0) {
        [Math]::Round($zip.Length / $runtimeBytes, 4)
    } else {
        $null
    }

    return [ordered]@{
        zip_enabled = $true
        zip_path = $zip.FullName
        zip_bytes = $zip.Length
        zip_mib = Convert-BytesToMiB -Bytes $zip.Length
        compression_ratio = $ratio
        included_files = $includedFiles
    }
}

function Initialize-GuiResourceReader {
    if ("GuiResourceReader" -as [type]) {
        return
    }

    Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;

public static class GuiResourceReader {
    [DllImport("user32.dll")]
    public static extern int GetGuiResources(IntPtr hProcess, int uiFlags);
}
"@
}

function Get-ProcessSnapshot {
    param([System.Diagnostics.Process]$Process)

    Initialize-GuiResourceReader
    $Process.Refresh()
    $gdiCount = [GuiResourceReader]::GetGuiResources($Process.Handle, 0)
    $userCount = [GuiResourceReader]::GetGuiResources($Process.Handle, 1)

    return [ordered]@{
        timestamp_utc = (Get-Date).ToUniversalTime().ToString("o")
        working_set_bytes = $Process.WorkingSet64
        private_memory_bytes = $Process.PrivateMemorySize64
        cpu_total_ms = [long]$Process.TotalProcessorTime.TotalMilliseconds
        handle_count = $Process.HandleCount
        thread_count = $Process.Threads.Count
        responding = $Process.Responding
        gdi_object_count = $gdiCount
        user_object_count = $userCount
    }
}

function Measure-ProcessResources {
    param(
        [string]$ExecutablePath,
        [int]$SampleSeconds,
        [int]$SampleIntervalMs
    )

    if ($SampleSeconds -le 0) {
        return [ordered]@{
            enabled = $false
            sample_count = 0
            samples = @()
        }
    }

    $process = Start-Process -FilePath $ExecutablePath -PassThru -WindowStyle Hidden
    $samples = New-Object System.Collections.Generic.List[object]
    $deadline = (Get-Date).AddSeconds($SampleSeconds)
    $exitedUnexpectedly = $false

    try {
        do {
            if ($process.HasExited) {
                $exitedUnexpectedly = $true
                break
            }
            $samples.Add((Get-ProcessSnapshot -Process $process))
            Start-Sleep -Milliseconds $SampleIntervalMs
        } while ((Get-Date) -lt $deadline)
    } finally {
        if (-not $process.HasExited) {
            [void]$process.CloseMainWindow()
            if (-not $process.WaitForExit(2000)) {
                Stop-Process -Id $process.Id -Force
                $process.WaitForExit()
            }
        }
    }

    $exitCode = $null
    if ($process.HasExited) {
        $exitCode = $process.ExitCode
    }

    return New-ResourceSummary `
        -Samples @($samples.ToArray()) `
        -ObservationSeconds $SampleSeconds `
        -ExitedUnexpectedly $exitedUnexpectedly `
        -ExitCode $exitCode
}

function New-ResourceSummary {
    param(
        [object[]]$Samples,
        [int]$ObservationSeconds,
        [bool]$ExitedUnexpectedly,
        $ExitCode
    )

    if ($Samples.Count -eq 0) {
        return [ordered]@{
            enabled = $true
            observation_seconds = $ObservationSeconds
            sample_count = 0
            exited_unexpectedly = $ExitedUnexpectedly
            exit_code = $ExitCode
            samples = @()
        }
    }

    $first = $Samples[0]
    $last = $Samples[$Samples.Count - 1]
    $workingSet = @($Samples | ForEach-Object { $_["working_set_bytes"] })
    $privateMemory = @($Samples | ForEach-Object { $_["private_memory_bytes"] })
    return [ordered]@{
        enabled = $true
        observation_seconds = $ObservationSeconds
        sample_count = $Samples.Count
        exited_unexpectedly = $ExitedUnexpectedly
        exit_code = $ExitCode
        peak_working_set_bytes = ($workingSet | Measure-Object -Maximum).Maximum
        average_working_set_bytes = [long]($workingSet | Measure-Object -Average).Average
        peak_private_memory_bytes = ($privateMemory | Measure-Object -Maximum).Maximum
        average_private_memory_bytes = [long]($privateMemory | Measure-Object -Average).Average
        cpu_total_ms = $last["cpu_total_ms"]
        handle_count_start = $first["handle_count"]
        handle_count_end = $last["handle_count"]
        handle_count_delta = $last["handle_count"] - $first["handle_count"]
        thread_count_start = $first["thread_count"]
        thread_count_end = $last["thread_count"]
        gdi_object_count_start = $first["gdi_object_count"]
        gdi_object_count_end = $last["gdi_object_count"]
        gdi_object_count_delta = $last["gdi_object_count"] - $first["gdi_object_count"]
        user_object_count_start = $first["user_object_count"]
        user_object_count_end = $last["user_object_count"]
        user_object_count_delta = $last["user_object_count"] - $first["user_object_count"]
        samples = $Samples
    }
}
