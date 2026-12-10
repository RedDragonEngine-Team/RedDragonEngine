param(
    [Parameter(Mandatory = $true)][string]$Executable,
    [Parameter(Mandatory = $true)][string]$Output,
    [int]$Width = 1920,
    [int]$Height = 1080,
    [int]$Frames = 2000,
    [int]$Repetitions = 3
)

$ErrorActionPreference = 'Stop'
$executablePath = (Resolve-Path -LiteralPath $Executable).Path
$outputPath = (New-Item -ItemType Directory -Force -Path $Output).FullName
$repository = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$reports = @()
for ($run = 1; $run -le $Repetitions; $run++) {
    $capturePath = if ($run -eq 1) {
        $outputPath
    } else {
        (New-Item -ItemType Directory -Force -Path (Join-Path $repository "target/mandato23/repetition-$run")).FullName
    }
    $arguments = "--mandato23 `"$capturePath`" $Width $Height $Frames"
    $process = Start-Process -FilePath $executablePath -ArgumentList $arguments -WorkingDirectory $repository -WindowStyle Hidden -PassThru
    $peakWorkingSet = 0L
    $gpuPeak = @{}
    $nextGpuSample = [DateTime]::UtcNow
    $gpuCounters = '\GPU Process Memory(*)\Dedicated Usage', '\GPU Process Memory(*)\Shared Usage'
    while (-not $process.HasExited) {
        $process.Refresh()
        if (-not $process.HasExited) {
            $peakWorkingSet = [Math]::Max($peakWorkingSet, $process.PeakWorkingSet64)
            if ([DateTime]::UtcNow -ge $nextGpuSample) {
                $nextGpuSample = [DateTime]::UtcNow.AddSeconds(1)
                $samples = Get-Counter -Counter $gpuCounters -ErrorAction SilentlyContinue
                $instances = $samples.CounterSamples | Where-Object { $_.InstanceName -like "pid_$($process.Id)_*" }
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
        process_peak_working_set_bytes = if ($peakWorkingSet -gt 0) { $peakWorkingSet } else { $null }
        process_gpu_dedicated_bytes_sampled_peak = $gpuPeak['dedicated']
        process_gpu_shared_bytes_sampled_peak = $gpuPeak['shared']
        benchmark = $report.benchmark
    }
}
$reports | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath (Join-Path $outputPath 'benchmark.json') -Encoding UTF8
