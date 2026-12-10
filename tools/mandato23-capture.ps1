param(
    [Parameter(Mandatory = $true)][string]$Executable,
    [Parameter(Mandatory = $true)][string]$Output,
    [int]$Width = 1920,
    [int]$Height = 1080,
    [int]$Frames = 2000,
    [int]$Repetitions = 3,
    [int]$GeometryTriangles = 0,
    [ValidateSet('aggregate','separate','instanced')][string]$GeometryLayout = 'aggregate'
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'capture-window.ps1')
$executablePath = (Resolve-Path -LiteralPath $Executable).Path
$outputPath = (New-Item -ItemType Directory -Force -Path $Output).FullName
$repository = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$reports = @()
$binaryHash = (Get-FileHash -LiteralPath $executablePath -Algorithm SHA256).Hash
$powerScheme = (powercfg.exe /getactivescheme | Out-String).Trim()
for ($run = 1; $run -le $Repetitions; $run++) {
    $capturePath = if ($run -eq 1) {
        $outputPath
    } else {
        (New-Item -ItemType Directory -Force -Path (Join-Path $repository "target/mandato23/repetition-$run")).FullName
    }
    $arguments = "--mandato23 `"$capturePath`" $Width $Height $Frames"
    if ($GeometryTriangles -gt 0) {
        $arguments += " geometry $GeometryTriangles $GeometryLayout"
    }
    $startUtc = [DateTime]::UtcNow
    $process = Start-Process -FilePath $executablePath -ArgumentList $arguments -WorkingDirectory $repository -WindowStyle Hidden -PassThru
    $null = $process.Handle
    $placement = $null
    $peakWorkingSet = 0L
    $gpuPeak = @{}
    $systemSamples = @()
    $nextGpuSample = [DateTime]::UtcNow
    $gpuCounters = '\GPU Process Memory(*)\Dedicated Usage', '\GPU Process Memory(*)\Shared Usage',
        '\Processor Information(_Total)\Processor Frequency', '\Processor(_Total)\% Processor Time',
        '\GPU Engine(*)\Utilization Percentage'
    while (-not $process.HasExited) {
        $process.Refresh()
        if (-not $process.HasExited) {
            $peakWorkingSet = [Math]::Max($peakWorkingSet, $process.PeakWorkingSet64)
            if ($null -eq $placement) {
                $placement = Set-CaptureWindowPlacement $process -WaitSeconds 0 -PassThru
            }
            if ([DateTime]::UtcNow -ge $nextGpuSample) {
                $nextGpuSample = [DateTime]::UtcNow.AddSeconds(1)
                $samples = Get-Counter -Counter $gpuCounters -ErrorAction SilentlyContinue
                $instances = $samples.CounterSamples | Where-Object { $_.InstanceName -like "pid_$($process.Id)_*" }
                $frequency = $samples.CounterSamples | Where-Object Path -like '*\processor frequency' | Select-Object -First 1
                $cpuLoad = $samples.CounterSamples | Where-Object Path -like '*\% processor time' | Select-Object -First 1
                $engines = @($instances | Where-Object Path -like '*\utilization percentage')
                $systemSamples += [ordered]@{
                    elapsed_ms = ([DateTime]::UtcNow - $startUtc).TotalMilliseconds
                    cpu_frequency_mhz = $frequency.CookedValue
                    system_cpu_percent = $cpuLoad.CookedValue
                    process_busiest_gpu_engine_percent = ($engines | Measure-Object -Property CookedValue -Maximum).Maximum
                }
                foreach ($kind in @('dedicated', 'shared')) {
                    $matching = @($instances | Where-Object { $_.Path -like "*\$kind usage" })
                    if ($matching.Count -gt 0) {
                        $total = ($matching | Measure-Object -Property CookedValue -Sum).Sum
                        $gpuPeak[$kind] = [Math]::Max([long]$total, [long]$gpuPeak[$kind])
                    }
                }
            }
        }
        Start-Sleep -Milliseconds 250
    }
    $process.WaitForExit()
    if ($process.ExitCode -ne 0) {
        throw "Renderer process exited with code $($process.ExitCode) on run $run"
    }
    $report = Get-Content -Raw -Encoding UTF8 -LiteralPath (Join-Path $capturePath 'render.json') | ConvertFrom-Json
    if ($Frames -gt 0 -and $report.benchmark.measured_frames -ne $Frames) {
        throw "Renderer reported an unexpected frame count on run $run"
    }
    $reports += [ordered]@{
        repetition = $run
        started_utc = $startUtc.ToString('o')
        process_lifetime_ms = ($process.ExitTime - $process.StartTime).TotalMilliseconds
        executable_sha256 = $binaryHash
        windows_power_scheme = $powerScheme
        system_samples = $systemSamples
        window_placement = $placement
        device_name = $report.gpu.device_name
        driver_version_raw = $report.gpu.driver_version_raw
        present_mode = $report.present_mode
        startup_to_first_render_return_ms = $report.startup_to_first_render_return_ms
        internal_resolution = $report.internal_resolution
        output_resolution = $report.output_resolution
        process_peak_working_set_bytes = if ($peakWorkingSet -gt 0) { $peakWorkingSet } else { $null }
        process_gpu_dedicated_bytes_sampled_peak = $gpuPeak['dedicated']
        process_gpu_shared_bytes_sampled_peak = $gpuPeak['shared']
        benchmark = $report.benchmark
    }
}
$reports | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath (Join-Path $outputPath 'benchmark.json') -Encoding UTF8
