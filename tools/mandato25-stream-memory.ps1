param(
    [Parameter(Mandatory=$true)][string]$Executable,
    [Parameter(Mandatory=$true)][string]$Project,
    [string]$Output='target/mandato25/stream-memory',
    [ValidateRange(1,100)][int]$Laps=20
)
$ErrorActionPreference='Stop'
$exe=(Resolve-Path -LiteralPath $Executable).Path
$projectPath=(Resolve-Path -LiteralPath $Project).Path
$dir=(New-Item -ItemType Directory -Force $Output).FullName
$route=Join-Path $dir 'route.json'
$stderr=Join-Path $dir 'errors.log'
$process=Start-Process -FilePath $exe -ArgumentList "`"$projectPath`" background $Laps" -WindowStyle Hidden -RedirectStandardOutput $route -RedirectStandardError $stderr -PassThru
# Keep the process handle open so ExitCode remains queryable after Refresh.
$null=$process.Handle
$samples=[System.Collections.Generic.List[object]]::new()
$clock=[Diagnostics.Stopwatch]::StartNew()
while (-not $process.HasExited) {
    $process.Refresh()
    if (-not $process.HasExited) {
        $samples.Add([ordered]@{
            elapsed_ms=$clock.Elapsed.TotalMilliseconds
            working_set_bytes=$process.WorkingSet64
            private_bytes=$process.PrivateMemorySize64
        })
    }
    Start-Sleep -Milliseconds 250
}
$process.WaitForExit()
[ordered]@{executable_sha256=(Get-FileHash -LiteralPath $exe).Hash;laps=$Laps;exit_code=$process.ExitCode;memory=$samples} |
    ConvertTo-Json -Depth 5 | Set-Content -Encoding UTF8 -LiteralPath (Join-Path $dir 'memory.json')
if ($process.ExitCode -ne 0) { throw "Urban streaming failed ($($process.ExitCode)); see $stderr" }
$result=Get-Content -Raw -LiteralPath $route | ConvertFrom-Json
if ($result.samples.Count -ne ($Laps*5)) { throw 'Incomplete urban route.' }
