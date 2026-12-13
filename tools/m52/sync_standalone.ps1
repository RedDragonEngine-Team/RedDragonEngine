param(
    [string]$OutDir = "D:\rde-m52-evidence\STANDALONE\MetallariVsTruzzi"
)
$proj = "C:\Users\Marco\RedDragonEngine\projects\MetallariVsTruzzi"
$engineAssets = "C:\Users\Marco\RedDragonEngine\assets"
$prevStand = "D:\rde-m51-evidence\STANDALONE\MetallariVsTruzzi"
$exe = "D:\rde-m42-target\release\engine-runtime.exe"

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

# Seed baked scene meshes/materials/manifest once if OutDir doesn't have game.meshes.json yet
if (-not (Test-Path "$OutDir\game.meshes.json") -and (Test-Path "$prevStand\game.meshes.json")) {
    robocopy $prevStand $OutDir /E /MT:8 /NFL /NDL /NJH /NJS | Out-Null
}

# Sync latest project configs & Content & shared engine assets (zero repo refs)
Copy-Item -Force "$exe" "$OutDir\MetallariVsTruzzi.exe"
foreach ($gf in @("game.blueprints.json","game.config.json","game.inventory_ui.json","game.materials.json","game.material_interactions.json","game.scene.json","game.ui.json","game.urban.json","COMANDI.md")) {
    if (Test-Path "$proj\$gf") { Copy-Item -Force "$proj\$gf" "$OutDir\$gf" }
}
robocopy "$proj\Content" "$OutDir\Content" /E /MT:8 /NFL /NDL /NJH /NJS | Out-Null
robocopy "$engineAssets" "$OutDir\assets" /E /MT:8 /NFL /NDL /NJH /NJS | Out-Null

Write-Host "SYNCED_M52_STANDALONE -> $OutDir"
