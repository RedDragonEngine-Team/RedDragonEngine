<#
.SYNOPSIS
DragonBuild Accelerator CLI (Mandato 62-BIS Addendum B44-B47)
Lightweight build, check, test, and packaging orchestrator without compiling the whole engine first.
#>
param(
    [Parameter(Position=0)][ValidateSet(
        "quick-check","build-dev","build-headless","build-playtest","build-production",
        "test-changed","test-workspace","build-report","cache-status","package-project"
    )][string]$Command = "quick-check",
    [ValidateSet("auto","iris_xe","rtx3060","rtx5060ti")][string]$Workstation = "auto",
    [string]$Project = "projects/MetallariVsTruzzi",
    [string]$OutDir = "target/standalone/MetallariVsTruzzi",
    [switch]$UseLld,
    [switch]$Timings
)

$ErrorActionPreference = "Stop"

# Adaptive parallelism (B44)
$threads = [Environment]::ProcessorCount
if ($Workstation -eq "auto") {
    if ($threads -le 8) { $Workstation = "iris_xe" }
    elseif ($threads -le 12) { $Workstation = "rtx3060" }
    else { $Workstation = "rtx5060ti" }
}
$jobs = switch ($Workstation) {
    "iris_xe"   { 4 }
    "rtx3060"   { 8 }
    "rtx5060ti" { 16 }
}

# Initialize MSVC environment if link.exe is not in PATH
if (-not (Get-Command link.exe -ErrorAction SilentlyContinue)) {
    $vcvars = "C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools\VC\Auxiliary\Build\vcvars64.bat"
    if (Test-Path $vcvars) {
        $envDump = cmd /c "`"$vcvars`" >nul && set"
        foreach ($line in $envDump) {
            if ($line -match "^([^=]+)=(.*)$") {
                [Environment]::SetEnvironmentVariable($matches[1], $matches[2], "Process")
            }
        }
    }
}

if ($UseLld) {
    $sysroot = (rustc --print sysroot).Trim()
    $lld = Join-Path $sysroot "lib\rustlib\x86_64-pc-windows-msvc\bin\rust-lld.exe"
    if (Test-Path $lld) {
        $env:RUSTFLAGS = "-C linker=$lld -C linker-flavor=lld-link"
    }
}

$timingsArg = if ($Timings) { "--timings" } else { "" }
$sw = [Diagnostics.Stopwatch]::StartNew()

switch ($Command) {
    "quick-check" {
        cargo check --workspace -j $jobs $timingsArg
    }
    "build-dev" {
        cargo build --profile fast-dev -j $jobs -p engine_cli -p engine_runtime $timingsArg
    }
    "build-headless" {
        cargo build --profile fast-dev -j $jobs -p engine_cli $timingsArg
    }
    "build-playtest" {
        cargo build --profile playtest -j $jobs -p engine_runtime -p engine_cli $timingsArg
    }
    "build-production" {
        cargo build --release -j $jobs -p engine_editor -p engine_runtime -p engine_cli $timingsArg
    }
    "test-changed" {
        $changed = git diff --name-only HEAD
        $crates = @()
        foreach ($f in $changed) {
            if ($f -match "^crates/([^/]+)/") { $crates += $matches[1] }
        }
        $crates = $crates | Select-Object -Unique
        if ($crates.Count -eq 0) { $crates = @("engine_animation", "engine_assets") }
        foreach ($c in $crates) {
            cargo test -p $c -j $jobs
        }
    }
    "test-workspace" {
        cargo test --workspace --no-fail-fast -j $jobs
    }
    "build-report" {
        cargo check -p engine_cli --timings -j $jobs
    }
    "cache-status" {
        Get-ChildItem target -Directory -ErrorAction SilentlyContinue | ForEach-Object {
            $sz = (Get-ChildItem $_.FullName -Recurse -File -ErrorAction SilentlyContinue | Measure-Object -Property Length -Sum).Sum
            "{0,-20} {1,8:N2} GB" -f $_.Name, ($sz / 1GB)
        }
    }
    "package-project" {
        & "target\release\engine-cli.exe" package-world --project $Project --out $OutDir --exe-name (Split-Path $Project -Leaf)
    }
}

$sw.Stop()
Write-Output ("DragonBuild [{0}] workstation={1} jobs={2} elapsed_s={3:N2}" -f $Command, $Workstation, $jobs, $sw.Elapsed.TotalSeconds)
