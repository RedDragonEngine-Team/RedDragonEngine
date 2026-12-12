$ErrorActionPreference = 'Stop'
Set-Location (Resolve-Path "$PSScriptRoot/../..")
$root = 'D:/rde-m48-evidence'
$exe = 'D:/rde-m42-target/release/examples/dragon_graphics_production_showcase.exe'
$sha = (Get-FileHash -LiteralPath $exe).Hash
$expected = Get-Content "$root/pi_after/run.json" -Raw | ConvertFrom-Json
if ($sha -ne $expected.sha256) { throw 'Binary differs from measured release' }
git diff --quiet $expected.commit -- crates ':(exclude)crates/engine_editor/**'
if ($LASTEXITCODE) { throw 'Source differs from measured release' }
$dir = New-Item -ItemType Directory -Path "$root/pi_soak"
Get-ChildItem Env: | Where-Object Name -Like 'RDE_*' | ForEach-Object { Remove-Item -LiteralPath "Env:$($_.Name)" }
$env:RDE_OUTPUT = $dir.FullName
$env:RDE_WIDTH = '1920'
$env:RDE_SOAK_SECONDS = '7200'
$env:RDE_VK_VALIDATION = '1'
$env:VK_LAYER_PATH = 'D:/rde-m42-evidence/vvl'
$start = [DateTime]::UtcNow
$meta = [ordered]@{source=$expected.commit; sha256=$sha; start=$start.ToString("o"); seconds=7200; width=1920; validation=$true}
$meta | ConvertTo-Json | Set-Content "$dir/run.json"
$process = Start-Process -FilePath $exe -WindowStyle Hidden -PassThru -RedirectStandardOutput "$dir/console.log" -RedirectStandardError "$dir/errors.log"
'seconds,working_set_bytes,private_bytes,device_total_used_MiB' | Set-Content "$dir/memory.csv"
while (-not $process.HasExited) {
    $process.Refresh()
    $gpu = nvidia-smi --query-gpu=memory.used --format=csv,noheader,nounits -i 0
    $sec = [int]([DateTime]::UtcNow-$start).TotalSeconds
    "$sec,$($process.WorkingSet64),$($process.PrivateMemorySize64),$gpu" | Add-Content "$dir/memory.csv"
    $null = $process.WaitForExit(30000)
}
$process.WaitForExit()
$meta.elapsed = ([DateTime]::UtcNow-$start).TotalSeconds
$meta.exitCode = $process.ExitCode
$meta | ConvertTo-Json | Set-Content "$dir/run.json"
if ($process.ExitCode -ne 0 -or $meta.elapsed -lt 7200) { throw 'Incomplete soak' }
Get-Content "$dir/console.log" -Tail 2
