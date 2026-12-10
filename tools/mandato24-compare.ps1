param(
    [Parameter(Mandatory = $true)][string]$Baseline,
    [Parameter(Mandatory = $true)][string]$Candidate,
    [Parameter(Mandatory = $true)][string]$Output,
    [ValidateRange(1, 100)][int]$Pairs = 5
)

$ErrorActionPreference = 'Stop'
$paths = @{
    before = (Resolve-Path -LiteralPath $Baseline).Path
    after = (Resolve-Path -LiteralPath $Candidate).Path
}
$outputPath = (New-Item -ItemType Directory -Force -Path $Output).FullName
$scratch = (New-Item -ItemType Directory -Force -Path (Join-Path $PSScriptRoot '../target/mandato24/pairs')).FullName
$capture = Join-Path $PSScriptRoot 'mandato23-capture.ps1'
$results = @{before = @(); after = @()}
for ($pair = 1; $pair -le $Pairs; $pair++) {
    $order = if ($pair % 2 -eq 1) { 'before', 'after' } else { 'after', 'before' }
    foreach ($phase in $order) {
        $directory = if ($pair -eq 1) {
            Join-Path $outputPath $phase
        } else {
            Join-Path $scratch "$phase-$pair"
        }
        & $capture -Executable $paths[$phase] -Output $directory -Width 960 -Height 540 -Repetitions 1
        $run = Get-Content -Raw -Encoding UTF8 (Join-Path $directory 'benchmark.json') | ConvertFrom-Json
        $run.repetition = $pair
        $results[$phase] += $run
        Write-Output "Captured $phase, pair $pair"
    }
}
foreach ($phase in @('before', 'after')) {
    $report = Join-Path (Join-Path $outputPath $phase) 'benchmark.json'
    [System.IO.File]::WriteAllText($report, (ConvertTo-Json -InputObject $results[$phase] -Depth 20))
}
