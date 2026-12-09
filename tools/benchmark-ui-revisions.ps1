param(
    [string[]]$Revisions = @('79ac001', '563e17e', '347776e', 'HEAD'),
    [ValidateRange(1, 100)]
    [int]$Runs = 10,
    [string]$OutputDirectory = 'target/ui-history'
)

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
if (![System.IO.Path]::IsPathRooted($OutputDirectory)) {
    $OutputDirectory = Join-Path $repo $OutputDirectory
}
$output = [System.IO.Path]::GetFullPath($OutputDirectory)
$session = Join-Path $output (Get-Date -Format 'yyyyMMdd-HHmmss-fff')
$build = Join-Path $output 'build'
New-Item -ItemType Directory -Path $session | Out-Null

foreach ($revision in $Revisions) {
    $commit = git -C $repo rev-parse --verify --end-of-options "$revision^{commit}"
    if ($LASTEXITCODE -ne 0) { throw "Unable to resolve revision $revision" }

    $case = Join-Path $session $commit
    $source = Join-Path $case 'source'
    $archive = Join-Path $case 'source.tar'
    New-Item -ItemType Directory -Path $source | Out-Null
    git -C $repo archive --format=tar --output=$archive $commit
    if ($LASTEXITCODE -ne 0) { throw "Unable to archive $commit" }
    tar.exe -xf $archive -C $source
    if ($LASTEXITCODE -ne 0) { throw "Unable to extract $commit" }

    # Archives preserve commit-time timestamps. Refresh the snapshot's inputs so Cargo
    # rebuilds the relocated workspace crates while reusing downloaded dependencies.
    $snapshotTime = [DateTime]::UtcNow
    Get-ChildItem -LiteralPath $source -File -Recurse | ForEach-Object {
        $_.LastWriteTimeUtc = $snapshotTime
    }

    cargo build --locked --release --manifest-path (Join-Path $source 'Cargo.toml') --target-dir $build -p engine_cli
    if ($LASTEXITCODE -ne 0) { throw "Unable to build $commit" }
    $binary = Join-Path $case 'engine-cli.exe'
    Copy-Item -LiteralPath (Join-Path $build 'release/engine-cli.exe') -Destination $binary
    $metadata = [ordered]@{
        commit = $commit
        binary_sha256 = (Get-FileHash -LiteralPath $binary -Algorithm SHA256).Hash
        runs = $Runs
    }
    $metadata | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $case 'build.json') -Encoding UTF8
    for ($run = 1; $run -le $Runs; $run++) {
        $report = Join-Path $case ("run-{0:D2}.json" -f $run)
        $process = Start-Process -FilePath $binary -WorkingDirectory $source -WindowStyle Hidden `
            -ArgumentList @('bench-ui', '--out', ('"{0}"' -f $report)) -PassThru -Wait
        if ($process.ExitCode -ne 0 -or !(Test-Path -LiteralPath $report)) {
            throw "Benchmark failed for $commit, run $run, exit $($process.ExitCode)"
        }
    }
}

Write-Output $session
