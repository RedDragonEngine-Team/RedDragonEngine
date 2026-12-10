param(
    [Parameter(Mandatory=$true)][string]$Executable,
    [string]$Output='target/mandato25/geometry',
    [int]$Frames=120
)
$ErrorActionPreference='Stop'
$executablePath=(Resolve-Path -LiteralPath $Executable).Path
$hash=(Get-FileHash -LiteralPath $executablePath).Hash
$root=(New-Item -ItemType Directory -Force $Output).FullName
$oldProfile=$env:RDE_PROFILE_GPU_PASSES
$results=@()
try {
    $env:RDE_PROFILE_GPU_PASSES='1'
    foreach($count in 10000,100000,500000,1000000,2500000,5000000,10000000) {
        foreach($layout in 'aggregate','separate','instanced') {
            $dest=Join-Path $root "$count-$layout"
            $file=Join-Path $dest 'benchmark.json'
            $report=if(Test-Path -LiteralPath $file){Get-Content -Raw -LiteralPath $file | ConvertFrom-Json}
            if($null -eq $report -or $report.executable_sha256 -ne $hash -or
                $report.benchmark.measured_frames -ne $Frames -or $report.benchmark.geometry_case.input_triangles -ne $count -or
                $report.benchmark.geometry_case.layout -ne $layout) {
                & (Join-Path $PSScriptRoot 'mandato23-capture.ps1') -Executable $executablePath -Output $dest -Width 960 -Height 540 -Frames $Frames -Repetitions 1 -GeometryTriangles $count -GeometryLayout $layout
                $report=Get-Content -Raw -LiteralPath $file | ConvertFrom-Json
            }
            $b=$report.benchmark
            if($b.geometry_case.layout -ne $layout -or $b.geometry_case.input_triangles -ne $count -or $b.triangles_avg -lt 1) {
                throw "Unexpected rendered geometry for $layout / $count"
            }
            $results+=[ordered]@{
                input_triangles=$count;layout=$layout;submitted_triangles=$b.triangles_avg
                draw_calls=$b.draw_calls_avg;gpu_ms=$b.gpu_timestamp_avg_ms;cpu_ms=$b.cpu_active_avg_ms
                fps=$b.avg_fps;one_percent_low=$b.one_percent_low_fps;p99_ms=$b.frame_p99_ms
                tracked_device_local_bytes=$b.tracked_device_local_bytes_peak;working_set_bytes=$report.process_peak_working_set_bytes
                executable_sha256=$hash;frames=$Frames;device=$report.device_name
            }
            ConvertTo-Json -Depth 4 -InputObject $results | Set-Content -Encoding utf8 -LiteralPath (Join-Path $root 'summary.json')
        }
    }
} finally {
    $env:RDE_PROFILE_GPU_PASSES=$oldProfile
}
