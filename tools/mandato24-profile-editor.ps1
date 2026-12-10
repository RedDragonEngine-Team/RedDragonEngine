param(
    [Parameter(Mandatory = $true)][string]$Executable,
    [Parameter(Mandatory = $true)][string]$Project,
    [Parameter(Mandatory = $true)][string]$Output
)
$ErrorActionPreference = 'Stop'
if (Get-Process -Name 'engine-editor','baseline-editor' -ErrorAction SilentlyContinue) {
    throw 'Close the active test editor before capturing.'
}
$binary = (Resolve-Path -LiteralPath $Executable).Path
$manifest = (Resolve-Path -LiteralPath $Project).Path
$workingDirectory = (Get-Location).Path
$out = (New-Item -ItemType Directory -Force -Path $Output).FullName
$logs = $out
$capture = [System.IO.Path]::GetFileName($out)
$stdout = Join-Path $logs "editor-$capture-stdout.log"
$stderr = Join-Path $logs "editor-$capture-stderr.log"
$bridge = 'http://127.0.0.1:7777'
function Invoke-EditorTool($tool, $arguments) {
    (Invoke-RestMethod -Uri "$bridge/tools/$tool" -Method Post -ContentType 'application/json' -Body (ConvertTo-Json -InputObject $arguments -Compress) -TimeoutSec 5).result
}
$process = Start-Process -FilePath $binary -ArgumentList "--project `"$manifest`"" -WorkingDirectory $workingDirectory -WindowStyle Hidden -RedirectStandardOutput $stdout -RedirectStandardError $stderr -PassThru
try {
    $end = [DateTime]::UtcNow.AddSeconds(35)
    while (-not (Select-String -Quiet -Pattern 'Initialized Vulkan' -LiteralPath $stderr)) {
        if ($process.HasExited -or [DateTime]::UtcNow -gt $end) { throw 'Editor Vulkan initialization timed out.' }
        Start-Sleep -Milliseconds 250
    }
    $health = Invoke-RestMethod -Uri "$bridge/health" -TimeoutSec 5
    if ($health.level -ne 'Palermo_LaNoce_VerticalSlice') { throw 'Unexpected level. This capture requires Palermo La Noce.' }
    $snapshot = Invoke-EditorTool 'engine.get_scene_snapshot' @{}
    $environmentLights = @($snapshot.lights | Where-Object { $_.kind -in 'Directional','SkyLight' } | Sort-Object name)
    [System.IO.File]::WriteAllText((Join-Path $out 'environment-lights.json'), (ConvertTo-Json -InputObject $environmentLights -Depth 5))
    Start-Sleep -Seconds 4
    Invoke-EditorTool 'engine.get_profiler' @{flight_recorder='enable';max_frames=180} | Out-Null
    Start-Sleep -Seconds 5
    $idle = Invoke-EditorTool 'engine.get_profiler' @{flight_recorder='export'}
    Invoke-EditorTool 'engine.get_profiler' @{flight_recorder='clear'} | Out-Null
    for ($step = 0; $step -lt 24; $step++) {
        $shift = [Math]::Sin($step / 4.0)
        Invoke-EditorTool 'engine.set_camera' @{position=@((2*$shift),4.2,11.5);target=@(($shift/2),2.2,-12);fov=60} | Out-Null
        Start-Sleep -Milliseconds 200
    }
    $motion = Invoke-EditorTool 'engine.get_profiler' @{flight_recorder='export'}
    Invoke-EditorTool 'engine.pie_control' @{pie_active=$true;playing=$true} | Out-Null
    Start-Sleep -Seconds 4
    Invoke-EditorTool 'engine.get_profiler' @{flight_recorder='clear'} | Out-Null
    Start-Sleep -Seconds 5
    $pie = Invoke-EditorTool 'engine.get_profiler' @{flight_recorder='export'}
    $process.Refresh()
    foreach ($phase in @{idle=$idle;camera=$motion;pie=$pie}.GetEnumerator()) {
        $chronological = @($phase.Value.flight_recorder_frames | Sort-Object frame_index)
        $frames = @($chronological | Sort-Object total_frame_ms)
        if ($frames.Count -lt 10) { throw "Too few editor frames in $($phase.Key)." }
        $result = @{
            level = $health.level; sample_count = $frames.Count;
            frame_times_ms = @($chronological.total_frame_ms);
            gpu_times_ms = @($chronological.gpu_frame_ms);
            mean_draw_calls = ($frames.draw_calls | Measure-Object -Average).Average;
            mean_triangles = ($frames.triangles | Measure-Object -Average).Average;
            mean_frame_ms = ($frames.total_frame_ms | Measure-Object -Average).Average;
            p99_ms = $frames[[Math]::Ceiling($frames.Count * .99) - 1].total_frame_ms;
            mean_cpu_active_ms = ($frames.cpu_active_ms | Measure-Object -Average).Average;
            mean_gpu_ms = ($frames.gpu_frame_ms | Measure-Object -Average).Average;
            mean_fence_wait_ms = ($frames.fence_wait_ms | Measure-Object -Average).Average;
            mean_acquire_wait_ms = ($frames.acquire_wait_ms | Measure-Object -Average).Average;
            peak_process_working_set_bytes = $process.PeakWorkingSet64;
            cpu_scopes_avg_ms = @($frames.scopes | Group-Object name | ForEach-Object {
                @{name=$_.Name;average_ms=($_.Group.duration_ms | Measure-Object -Sum).Sum / $frames.Count}
            });
            slowest_frames = @($frames | Select-Object -Last 12)
        }
        $profiled = @($frames | Where-Object { $_.raster_pass_ms.Count -eq 5 })
        if ($profiled.Count -gt 0) {
            $names = 'setup_culling','shadows','sky','geometry','particles'
            $result.raster_pass_sample_count = $profiled.Count
            $result.raster_pass_avg_ms = @{}
            for ($i = 0; $i -lt $names.Count; $i++) {
                $result.raster_pass_avg_ms[$names[$i]] = ($profiled | ForEach-Object { $_.raster_pass_ms[$i] } | Measure-Object -Average).Average
            }
        }
        [System.IO.File]::WriteAllText((Join-Path $out "$($phase.Key).json"), (ConvertTo-Json -InputObject $result -Depth 15))
    }
    $screenshot = Join-Path $out 'pie.png'
    Invoke-EditorTool 'engine.capture_screenshot' @{path=$screenshot} | Out-Null
    $end = [DateTime]::UtcNow.AddSeconds(8)
    while (-not (Test-Path -LiteralPath $screenshot) -and [DateTime]::UtcNow -lt $end) {
        Start-Sleep -Milliseconds 250
    }
    Invoke-EditorTool 'engine.pie_control' @{pie_active=$false;playing=$true} | Out-Null
} finally {
    $process.Refresh()
    if (-not $process.HasExited) {
        $null = $process.CloseMainWindow()
        if (-not $process.WaitForExit(3000)) {
            $process.Kill()
            $process.WaitForExit()
        }
    }
}
