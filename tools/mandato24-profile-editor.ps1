param(
    [Parameter(Mandatory = $true)][string]$Executable,
    [Parameter(Mandatory = $true)][string]$Project,
    [Parameter(Mandatory = $true)][string]$Output,
    [string]$CameraViews,
    [switch]$CheckMinimized,
    [switch]$CompareDaylight,
    [switch]$ExercisePlayer,
    [switch]$ViewsOnly
)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'capture-window.ps1')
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
    Set-CaptureWindowPlacement $process
    $end = [DateTime]::UtcNow.AddSeconds(120)
    while (-not (Select-String -Quiet -Pattern 'Initialized Vulkan' -LiteralPath $stderr)) {
        if ($process.HasExited -or [DateTime]::UtcNow -gt $end) { throw 'Editor Vulkan initialization timed out.' }
        Start-Sleep -Milliseconds 250
    }
    $placement = Set-CaptureWindowPlacement $process -PassThru
    $health = Invoke-RestMethod -Uri "$bridge/health" -TimeoutSec 5
    if ($health.level -ne 'Palermo_LaNoce_VerticalSlice') { throw 'Unexpected level. This capture requires Palermo La Noce.' }
    $snapshot = Invoke-EditorTool 'engine.get_scene_snapshot' @{}
    $bindings = @($snapshot.actors | Where-Object { $_.mesh } | Select-Object name,mesh,material | Sort-Object name,mesh)
    [System.IO.File]::WriteAllText((Join-Path $out 'scene-materials.json'), (ConvertTo-Json -InputObject $bindings -Depth 4))
    $environmentLights = @($snapshot.lights | Where-Object { $_.kind -in 'Directional','SkyLight' } | Sort-Object name)
    [System.IO.File]::WriteAllText((Join-Path $out 'environment-lights.json'), (ConvertTo-Json -InputObject $environmentLights -Depth 5))
    function Invoke-CapturePerformancePhases {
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
            if ($null -ne $profiled[0].raster_resolve_ms) {
                $result.mean_resolve_ms = ($profiled.raster_resolve_ms | Measure-Object -Average).Average
                $result.mean_shadow_triangles = ($profiled.shadow_triangles | Measure-Object -Average).Average
                $result.mean_shadow_draw_calls = ($profiled.shadow_draw_calls | Measure-Object -Average).Average
            }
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
    }
    if (-not $ViewsOnly) { Invoke-CapturePerformancePhases }
    if ($CameraViews) {
        if ($CheckMinimized) { Set-CaptureWindowPlacement $process -Minimize }
        Start-Sleep -Seconds 1
        foreach ($view in (Get-Content -Raw -LiteralPath $CameraViews | ConvertFrom-Json)) {
            Invoke-EditorTool 'engine.set_camera' @{position=$view.position;target=$view.target;fov=$view.fov} | Out-Null
            Start-Sleep -Seconds 2
            $viewPath = Join-Path $out ($view.name + '.png')
            Invoke-EditorTool 'engine.capture_screenshot' @{path=$viewPath} | Out-Null
            $end = [DateTime]::UtcNow.AddSeconds(12)
            while (-not (Test-Path -LiteralPath $viewPath) -and [DateTime]::UtcNow -lt $end) {
                Start-Sleep -Milliseconds 100
            }
            if (-not (Test-Path -LiteralPath $viewPath)) { throw "Missing capture $viewPath" }
        }
        $process.Refresh()
        $hashes=@(foreach($view in (Get-Content -Raw -LiteralPath $CameraViews | ConvertFrom-Json)) {
            (Get-FileHash -LiteralPath (Join-Path $out ($view.name+'.png'))).Hash
        })
        [ordered]@{
            minimized=[CaptureWindowPlacement]::IsIconic($process.MainWindowHandle)
            monitor=[Windows.Forms.Screen]::FromHandle($process.MainWindowHandle).DeviceName
            placement=$placement
            executable_sha256=(Get-FileHash -LiteralPath $binary).Hash
            different_images=@($hashes | Select-Object -Unique).Count
        } | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $out 'window-state.json')
        if ($CompareDaylight) {
            $view = (Get-Content -Raw -LiteralPath $CameraViews | ConvertFrom-Json) | Where-Object name -eq 'bar-luna' | Select-Object -First 1
            if (-not $view) { throw 'Daylight comparison requires a bar-luna camera view.' }
            Invoke-EditorTool 'engine.set_camera' @{position=$view.position;target=$view.target;fov=$view.fov} | Out-Null
            $sun = @{name='Capture_DaySun';kind='Directional';color=@(1.0,0.89,0.75);intensity=3.0;rotation_deg=@(55,-50,0);cast_shadows=$true}
            $sky = @{name='Capture_DaySky';kind='Sky';color=@(0.65,0.78,1.0);intensity=0.85;cast_shadows=$false}
            $gi = @{exposure=1.05;bounce_intensity=1.05;ao_strength=0.70}
            $projectScene = Get-Content -Raw -LiteralPath (Join-Path (Split-Path $manifest -Parent) 'Saved/main.scene.json') | ConvertFrom-Json
            $lights = @($projectScene.entities.PSObject.Properties.Value | Where-Object { $_.active -and $_.light })
            $createdLights = @()
            try {
                foreach ($light in $lights) { Invoke-EditorTool 'engine.modify_entity' @{name=$light.name;active=$false} | Out-Null }
                foreach ($lamp in @($sun,$sky)) {
                    Invoke-EditorTool 'engine.spawn_light' $lamp | Out-Null
                    $createdLights += $lamp.name
                }
                Invoke-EditorTool 'engine.set_gi_settings' $gi | Out-Null
                Start-Sleep -Seconds 3
                $shot = Join-Path $out 'bar-luna-daylight.png'
                Invoke-EditorTool 'engine.capture_screenshot' @{path=$shot} | Out-Null
                $deadline = [DateTime]::UtcNow.AddSeconds(12)
                while (-not (Test-Path -LiteralPath $shot) -and [DateTime]::UtcNow -lt $deadline) { Start-Sleep -Milliseconds 100 }
                if (-not (Test-Path -LiteralPath $shot)) { throw 'Missing daylight comparison capture.' }
                foreach ($name in $createdLights) { Invoke-EditorTool 'engine.delete_entity' @{name=$name} | Out-Null }
                $createdLights = @()
                $moon = @{name='Capture_Moon';kind='Directional';color=@(0.35,0.43,0.75);intensity=0.28;rotation_deg=@(25,70,0);cast_shadows=$true}
                $lantern = @{name='Capture_Streetlamp';kind='Point';position=@(-24.4,4.0,-11.2);color=@(1.0,0.64,0.31);intensity=3.0;range=7.5;cast_shadows=$true}
                $nightGi = @{exposure=0.32;bounce_intensity=0.22;ao_strength=0.80}
                foreach ($lamp in @($moon,$lantern)) {
                    Invoke-EditorTool 'engine.spawn_light' $lamp | Out-Null
                    $createdLights += $lamp.name
                }
                Invoke-EditorTool 'engine.set_gi_settings' $nightGi | Out-Null
                Start-Sleep -Seconds 3
                $nightShot = Join-Path $out 'bar-luna-night.png'
                Invoke-EditorTool 'engine.capture_screenshot' @{path=$nightShot} | Out-Null
                $deadline = [DateTime]::UtcNow.AddSeconds(12)
                while (-not (Test-Path -LiteralPath $nightShot) -and [DateTime]::UtcNow -lt $deadline) { Start-Sleep -Milliseconds 100 }
                if (-not (Test-Path -LiteralPath $nightShot)) { throw 'Missing night comparison capture.' }
                [ordered]@{camera=$view;authored='bar-luna.png';night='bar-luna-night.png';day='bar-luna-daylight.png';sun=$sun;sky=$sky;gi=$gi;moon=$moon;streetlamp=$lantern;night_gi=$nightGi;disabled_for_day=@($lights.name)} |
                    ConvertTo-Json -Depth 6 | Set-Content -LiteralPath (Join-Path $out 'lighting.json')
            } finally {
                foreach ($name in $createdLights) { Invoke-EditorTool 'engine.delete_entity' @{name=$name} | Out-Null }
                foreach ($light in $lights) { Invoke-EditorTool 'engine.modify_entity' @{name=$light.name;active=$true} | Out-Null }
            }
        }
    }
    if ($ExercisePlayer) {
        Invoke-EditorTool 'engine.pie_control' @{pie_active=$true;playing=$true} | Out-Null
        Start-Sleep -Seconds 2
        $player = { (Invoke-EditorTool 'engine.get_scene_snapshot' @{}).actors | Where-Object name -eq 'Remy_Player' | Select-Object -First 1 }
        $startPlayer = & $player
        $process.Refresh()
        $hwnd = $process.MainWindowHandle
        try {
            Invoke-EditorTool 'engine.input_inject_synthetic' @{key='KeyW';value=1.0} | Out-Null
            $null = [CaptureWindowPlacement]::PostMessage($hwnd,0x100,[IntPtr]0x57,[IntPtr]0x00110001)
            $deadline = [DateTime]::UtcNow.AddSeconds(4)
            do {
                Start-Sleep -Milliseconds 200
                $endPlayer = & $player
                $dx = $endPlayer.position[0] - $startPlayer.position[0]
                $dz = $endPlayer.position[2] - $startPlayer.position[2]
            } until ($dx*$dx + $dz*$dz -gt 0.25 -or [DateTime]::UtcNow -gt $deadline)
            $motionShot = Join-Path $out 'remy-movimento.png'
            Invoke-EditorTool 'engine.capture_screenshot' @{path=$motionShot} | Out-Null
            $deadline = [DateTime]::UtcNow.AddSeconds(12)
            while (-not (Test-Path -LiteralPath $motionShot) -and [DateTime]::UtcNow -lt $deadline) { Start-Sleep -Milliseconds 100 }
        } finally {
            $null = [CaptureWindowPlacement]::PostMessage($hwnd,0x101,[IntPtr]0x57,[IntPtr](-1072627711))
            Invoke-EditorTool 'engine.input_inject_synthetic' @{key='KeyW';value=0.0} | Out-Null
            Invoke-EditorTool 'engine.pie_control' @{pie_active=$false;playing=$true} | Out-Null
        }
        [ordered]@{actor='Remy_Player';before=$startPlayer.position;after=$endPlayer.position;input='KeyW'} |
            ConvertTo-Json | Set-Content -LiteralPath (Join-Path $out 'player-motion.json')
    }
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
