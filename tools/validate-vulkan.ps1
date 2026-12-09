[CmdletBinding()]
param(
    [string]$EngineCli = 'target/release/engine-cli.exe',
    [string]$OutputDirectory = 'target/vulkan-validation',
    [ValidateSet('Core', 'Synchronization', 'GpuAssisted', 'BestPractices')]
    [string[]]$Modes = @('Core', 'Synchronization', 'GpuAssisted', 'BestPractices'),
    [ValidateRange(1, 120)]
    [int]$TimeoutMinutes = 20,
    [switch]$FullBenchmark
)

$ErrorActionPreference = 'Stop'
$executable = (Resolve-Path -LiteralPath $EngineCli).Path
$output = (New-Item -ItemType Directory -Force -Path $OutputDirectory).FullName
$vulkanInfo = Get-Command vulkaninfo -CommandType Application
$probe = Start-Process -FilePath $vulkanInfo.Source -ArgumentList '--summary' -WindowStyle Hidden -PassThru `
    -RedirectStandardOutput (Join-Path $output 'vulkaninfo.stdout.log') `
    -RedirectStandardError (Join-Path $output 'vulkaninfo.stderr.log')
$null = $probe.Handle
if (!$probe.WaitForExit(30000)) {
    Stop-Process -Id $probe.Id
    throw 'Timed out while probing Vulkan instance layers.'
}
if ($probe.ExitCode -ne 0) {
    throw "vulkaninfo failed with exit code $($probe.ExitCode). See $output."
}
if (!(Select-String -LiteralPath (Join-Path $output 'vulkaninfo.stdout.log') -Pattern '^VK_LAYER_KHRONOS_validation\s' -Quiet)) {
    throw 'VK_LAYER_KHRONOS_validation is absent from the Vulkan loader enumeration. Install the Vulkan SDK or configure VK_ADD_LAYER_PATH.'
}

$original = @{}
$settings = @('RDE_VK_VALIDATION', 'VK_LAYER_ENABLES', 'VK_LAYER_VALIDATE_SYNC',
    'VK_LAYER_GPUAV_ENABLE', 'VK_LAYER_VALIDATE_BEST_PRACTICES')
foreach ($key in $settings) {
    $original[$key] = [Environment]::GetEnvironmentVariable($key, 'Process')
}

$failures = [System.Collections.Generic.List[string]]::new()
try {
    $env:RDE_VK_VALIDATION = '1'
    foreach ($mode in $Modes) {
        $env:VK_LAYER_ENABLES = $null
        $env:VK_LAYER_VALIDATE_SYNC = if ($mode -eq 'Synchronization') { '1' } else { '0' }
        $env:VK_LAYER_GPUAV_ENABLE = if ($mode -eq 'GpuAssisted') { '1' } else { '0' }
        $env:VK_LAYER_VALIDATE_BEST_PRACTICES = if ($mode -eq 'BestPractices') { '1' } else { '0' }
        $banner = Join-Path $output "$mode.$([Guid]::NewGuid().ToString('N'))"
        $report = "$banner.json"
        $stdout = "$banner.stdout.log"
        $stderr = "$banner.stderr.log"
        $arguments = @('bench-vulkan', '--out', ('"{0}"' -f $report))
        if (!$FullBenchmark) {
            $arguments += '--validation-smoke'
        }
        $run = Start-Process -FilePath $executable -ArgumentList $arguments `
            -WindowStyle Hidden -PassThru -RedirectStandardOutput $stdout -RedirectStandardError $stderr
        $null = $run.Handle
        if (!$run.WaitForExit($TimeoutMinutes * 60000)) {
            Stop-Process -Id $run.Id
            $failures.Add("$mode timed out. Logs use $banner.")
            continue
        }
        if ($run.ExitCode -ne 0 -or !(Test-Path -LiteralPath $report)) {
            $failures.Add("$mode failed with exit code $($run.ExitCode). Logs use $banner.")
            continue
        }
        $result = Get-Content -Raw -LiteralPath $report | ConvertFrom-Json
        if (!$result.validation_layers_active) {
            $failures.Add("$mode did not activate the layer. Logs use $banner.")
            continue
        }
        $errors = @(Select-String -LiteralPath $stdout,$stderr -Pattern 'Validation Error|SYNC-HAZARD|\bVUID-\S+.*\bERROR\b')
        if ($errors.Count -gt 0) {
            $failures.Add("$mode generated $($errors.Count) validation error lines. Logs use $banner.")
        }
        Write-Output "$mode completed. Review all validation output in $stdout and $stderr."
    }
} finally {
    foreach ($key in $settings) {
        [Environment]::SetEnvironmentVariable($key, $original[$key], 'Process')
    }
}
if ($failures.Count -gt 0) {
    throw ($failures -join [Environment]::NewLine)
}
