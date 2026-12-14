<#
.SYNOPSIS
Installs official open-source SVG icon packs (Lucide, Heroicons, Bootstrap Icons, Iconoir, Tabler)
into assets/icons/packs/ from the official npm registry, preserving LICENSE files.
#>
$ErrorActionPreference = "Stop"
$packsDir = Join-Path $PSScriptRoot "..\assets\icons\packs"
New-Item -ItemType Directory -Force -Path $packsDir | Out-Null

$pkgs = @(
    @{ id = "lucide"; npm = "lucide-static" },
    @{ id = "heroicons"; npm = "heroicons" },
    @{ id = "bootstrap-icons"; npm = "bootstrap-icons" },
    @{ id = "iconoir"; npm = "iconoir" },
    @{ id = "tabler"; npm = "@tabler/icons" }
)

foreach ($p in $pkgs) {
    $dest = Join-Path $packsDir $p.id
    if ((Test-Path $dest) -and ((Get-ChildItem $dest -Filter *.svg -Recurse).Count -gt 50)) {
        Write-Host "$($p.id): already installed"
        continue
    }
    New-Item -ItemType Directory -Force -Path $dest | Out-Null
    $meta = Invoke-RestMethod -Uri ("https://registry.npmjs.org/" + $p.npm + "/latest") -TimeoutSec 15
    $tgz = Join-Path $env:TEMP ($p.id + ".tgz")
    Invoke-WebRequest -Uri $meta.dist.tarball -OutFile $tgz -UseBasicParsing -TimeoutSec 60
    tar -xzf $tgz -C $dest --strip-components=1
    $cnt = (Get-ChildItem $dest -Filter *.svg -Recurse).Count
    Write-Host "$($p.id) v$($meta.version) license=$($meta.license) svgs=$cnt"
}
