[CmdletBinding()]
param(
    [ValidateSet("debug", "release")]
    [string]$Profile = "release",

    [switch]$Build,
    [switch]$Connect,
    [switch]$PackageZip,
    [int]$SampleSeconds = 0,
    [int]$SampleIntervalMs = 500,
    [int]$PrepareWaitMs = 0,
    [string]$DeviceId,
    [switch]$IncludeDeviceIds,
    [string]$ArtifactPath,
    [string]$OutputPath
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

. (Join-Path $PSScriptRoot "perf-audit.ps1")

function Invoke-PerfCommand {
    param(
        [string]$ExecutablePath,
        [bool]$ShouldConnect,
        [int]$PrepareWaitMs,
        [string]$RequestedDeviceId,
        [bool]$ShouldIncludeDeviceIds
    )

    $arguments = @("--perf-evaluate")
    if ($ShouldConnect) {
        $arguments += "--connect"
    }
    if ($PrepareWaitMs -gt 0) {
        $arguments += "--prepare-wait-ms"
        $arguments += $PrepareWaitMs.ToString()
    }
    if (-not [string]::IsNullOrWhiteSpace($RequestedDeviceId)) {
        $arguments += "--device-id"
        $arguments += $RequestedDeviceId
    }
    if ($ShouldIncludeDeviceIds) {
        $arguments += "--include-device-ids"
    }

    $stderrPath = Join-Path ([System.IO.Path]::GetTempPath()) (
        "bluetooth-receiver-perf-{0}.stderr.log" -f [Guid]::NewGuid()
    )

    $timer = [System.Diagnostics.Stopwatch]::StartNew()
    $stdoutLines = & $ExecutablePath @arguments 2> $stderrPath
    $exitCode = $LASTEXITCODE
    $timer.Stop()

    $stderrText = [string]""
    if (Test-Path -LiteralPath $stderrPath) {
        $stderrContent = Get-Content -LiteralPath $stderrPath -Raw
        if ($null -ne $stderrContent) {
            $stderrText = [string]$stderrContent
        }
        Remove-Item -LiteralPath $stderrPath -Force
    }

    return [ordered]@{
        exit_code = $exitCode
        total_ms = $timer.ElapsedMilliseconds
        stdout = ($stdoutLines -join [Environment]::NewLine)
        stderr = $stderrText
    }
}

function New-AuditWarnings {
    param(
        [object]$ArtifactAudit,
        [object]$PackageAudit,
        [object]$ResourceAudit
    )

    $warnings = New-Object System.Collections.Generic.List[object]
    if ($ArtifactAudit.runtime_bundle_mib -gt 150) {
        $warnings.Add([ordered]@{
            code = "runtime_bundle_large"
            message = "Runtime bundle is larger than 150 MiB."
        })
    }
    if ($ArtifactAudit.profile_directory_bytes -gt ($ArtifactAudit.runtime_bundle_bytes * 5)) {
        $warnings.Add([ordered]@{
            code = "profile_directory_contains_build_artifacts"
            message = "Profile directory is much larger than the runtime bundle."
        })
    }
    if ($ArtifactAudit.profile -eq "release" -and $ArtifactAudit.pdb_bytes -gt 0) {
        $warnings.Add([ordered]@{
            code = "release_pdb_present"
            message = "Release runtime bundle includes PDB debug symbols."
        })
    }
    if ($PackageAudit.zip_enabled -and $PackageAudit.zip_mib -gt 100) {
        $warnings.Add([ordered]@{
            code = "zip_package_large"
            message = "Compressed runtime package is larger than 100 MiB."
        })
    }
    if ($ResourceAudit.enabled -and $ResourceAudit.sample_count -eq 0) {
        $warnings.Add([ordered]@{
            code = "resource_sampling_no_samples"
            message = "Resource sampling was enabled but no process samples were captured."
        })
    }
    if ($ResourceAudit.enabled -and $ResourceAudit.exited_unexpectedly) {
        $warnings.Add([ordered]@{
            code = "process_exited_during_sampling"
            message = "The audited process exited before the observation window ended."
        })
    }
    if ($ResourceAudit.enabled -and $ResourceAudit.sample_count -gt 1) {
        Add-ResourceGrowthWarnings -Warnings $warnings -ResourceAudit $ResourceAudit
    }

    return @($warnings.ToArray())
}

function Add-ResourceGrowthWarnings {
    param(
        [System.Collections.Generic.List[object]]$Warnings,
        [object]$ResourceAudit
    )

    if ($ResourceAudit.handle_count_delta -gt 50) {
        $Warnings.Add([ordered]@{
            code = "handle_count_growth"
            message = "Handle count increased by more than 50 during sampling."
        })
    }
    if ($ResourceAudit.gdi_object_count_delta -gt 20) {
        $Warnings.Add([ordered]@{
            code = "gdi_object_growth"
            message = "GDI object count increased by more than 20 during sampling."
        })
    }
    if ($ResourceAudit.user_object_count_delta -gt 20) {
        $Warnings.Add([ordered]@{
            code = "user_object_growth"
            message = "USER object count increased by more than 20 during sampling."
        })
    }
}

function Assert-ValidParameters {
    if ($SampleSeconds -lt 0) {
        throw "-SampleSeconds must be greater than or equal to 0."
    }
    if ($SampleIntervalMs -lt 100) {
        throw "-SampleIntervalMs must be greater than or equal to 100."
    }
}

Assert-ValidParameters

$repoRoot = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot "..")).Path
Set-Location -LiteralPath $repoRoot

if ($Build) {
    $buildArgs = @("build")
    if ($Profile -eq "release") {
        $buildArgs += "--release"
    }
    & cargo @buildArgs
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build failed with exit code $LASTEXITCODE"
    }
}

$resolvedArtifactPath = Resolve-ArtifactPath `
    -RepositoryRoot $repoRoot `
    -RequestedArtifactPath $ArtifactPath `
    -RequestedProfile $Profile

if (-not (Test-Path -LiteralPath $resolvedArtifactPath -PathType Leaf)) {
    throw "Artifact not found: $resolvedArtifactPath. Run with -Build or build it first."
}

$artifact = Get-Item -LiteralPath $resolvedArtifactPath
$outputRoot = Join-Path $repoRoot "target\perf"
$artifactAudit = New-ArtifactAudit -Artifact $artifact -Profile $Profile
$packageAudit = New-PackageAudit `
    -Artifact $artifact `
    -Enabled ([bool]$PackageZip) `
    -OutputDirectory $outputRoot

$perfCommand = Invoke-PerfCommand `
    -ExecutablePath $artifact.FullName `
    -ShouldConnect ([bool]$Connect) `
    -PrepareWaitMs $PrepareWaitMs `
    -RequestedDeviceId $DeviceId `
    -ShouldIncludeDeviceIds ([bool]$IncludeDeviceIds)

if ($perfCommand.exit_code -ne 0) {
    throw "Performance command failed with exit code $($perfCommand.exit_code): $($perfCommand.stderr)"
}
if ([string]::IsNullOrWhiteSpace($perfCommand.stdout)) {
    throw "Performance command did not emit JSON."
}

$runtimeMetrics = $perfCommand.stdout | ConvertFrom-Json
$resourceAudit = Measure-ProcessResources `
    -ExecutablePath $artifact.FullName `
    -SampleSeconds $SampleSeconds `
    -SampleIntervalMs $SampleIntervalMs
$warnings = New-AuditWarnings `
    -ArtifactAudit $artifactAudit `
    -PackageAudit $packageAudit `
    -ResourceAudit $resourceAudit

$report = [ordered]@{
    generated_at = (Get-Date).ToUniversalTime().ToString("o")
    repository = $repoRoot
    artifact = $artifactAudit
    package = $packageAudit
    process = [ordered]@{
        perf_command_total_ms = $perfCommand.total_ms
        process_start_to_perf_entry_ms = $runtimeMetrics.process_start_to_perf_entry_ms
    }
    resources = $resourceAudit
    metrics = $runtimeMetrics
    warnings = $warnings
    logs = [ordered]@{
        stderr = $perfCommand.stderr
    }
}

if ([string]::IsNullOrWhiteSpace($OutputPath)) {
    $timestamp = Get-Date -Format "yyyyMMdd-HHmmss"
    $OutputPath = Join-Path $outputRoot "performance-$timestamp.json"
}

$outputDirectory = Split-Path -Parent $OutputPath
if (-not [string]::IsNullOrWhiteSpace($outputDirectory)) {
    New-Item -ItemType Directory -Path $outputDirectory -Force | Out-Null
}

$report | ConvertTo-Json -Depth 12 | Set-Content -LiteralPath $OutputPath -Encoding UTF8

Write-Host "Performance report written: $OutputPath"
Write-Host ("Artifact size: {0} MiB ({1} bytes)" -f $artifactAudit.exe_mib, $artifactAudit.exe_bytes)
Write-Host ("Runtime bundle size: {0} MiB ({1} bytes)" -f $artifactAudit.runtime_bundle_mib, $artifactAudit.runtime_bundle_bytes)
Write-Host ("Profile directory size: {0} MiB ({1} bytes)" -f $artifactAudit.profile_directory_mib, $artifactAudit.profile_directory_bytes)
if ($packageAudit.zip_enabled) {
    Write-Host ("Zip package size: {0} MiB ({1} bytes)" -f $packageAudit.zip_mib, $packageAudit.zip_bytes)
}
Write-Host ("Startup probe: {0} ms" -f $runtimeMetrics.startup_probe_ms)
Write-Host ("Perf command total: {0} ms" -f $perfCommand.total_ms)
Write-Host ("Bluetooth candidates: {0}" -f $runtimeMetrics.probe.candidate_count)
Write-Host ("Connection status: {0}" -f $runtimeMetrics.connection.status)
if ($resourceAudit.enabled) {
    Write-Host ("Resource samples: {0}" -f $resourceAudit.sample_count)
}
Write-Host ("Warnings: {0}" -f $warnings.Count)
