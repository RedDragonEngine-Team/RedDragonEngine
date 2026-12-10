param(
    [Parameter(Mandatory = $true)][string]$Baseline,
    [Parameter(Mandatory = $true)][string]$Candidate,
    [Parameter(Mandatory = $true)][string]$Project,
    [Parameter(Mandatory = $true)][string]$Output,
    [ValidateRange(1, 100)][int]$Pairs = 5,
    [switch]$Resume
)

$ErrorActionPreference = 'Stop'
$paths = @{ before = $Baseline; after = $Candidate }
$outputPath = (New-Item -ItemType Directory -Force -Path $Output).FullName
$report = @()
$reportPath = Join-Path $outputPath 'comparison.json'
if ($Resume) {
    $report = @(Get-Content -Raw -Encoding UTF8 $reportPath | ConvertFrom-Json | ForEach-Object { $_ })
}
$previousMode = $env:RDE_PROFILE_GPU_PASSES
try {
    $env:RDE_PROFILE_GPU_PASSES = '1'
    for ($pair = 1; $pair -le $Pairs; $pair++) {
        $order = if ($pair % 2 -eq 1) { 'before','after' } else { 'after','before' }
        foreach ($variant in $order) {
            if ($Resume -and @($report | Where-Object { $_.pair -eq $pair -and $_.variant -eq $variant }).Count -eq 3) { continue }
            $directory = Join-Path $outputPath "$variant-$pair"
            & "$PSScriptRoot/mandato24-profile-editor.ps1" -Executable $paths[$variant] -Project $Project -Output $directory
            foreach ($mode in 'idle','camera','pie') {
                $data = Get-Content -Raw -Encoding UTF8 (Join-Path $directory "$mode.json") | ConvertFrom-Json
                if ($data.raster_pass_sample_count -lt 10) { throw "Missing GPU samples in $directory/$mode" }
                $report += [ordered]@{
                    variant = $variant
                    pair = $pair
                    mode = $mode
                    frames = $data.sample_count
                    frame_ms = $data.mean_frame_ms
                    p99_ms = $data.p99_ms
                    gpu_ms = $data.mean_gpu_ms
                    gpu_pass_ms = $data.raster_pass_avg_ms
                    triangles = $data.mean_triangles
                    draw_calls = $data.mean_draw_calls
                    peak_working_set_bytes = $data.peak_process_working_set_bytes
                }
            }
            [IO.File]::WriteAllText((Join-Path $outputPath 'comparison.json'), (ConvertTo-Json -InputObject $report -Depth 8))
            Write-Output "Captured $variant, pair $pair"
        }
    }
} finally {
    $env:RDE_PROFILE_GPU_PASSES = $previousMode
}
