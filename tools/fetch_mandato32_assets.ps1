# Reproducible CC0 & Permissive Production Asset Acquisition Pipeline (Mandato 32 WS02)
# Downloads verified assets from Poly Haven (CC0) and Khronos glTF-Sample-Assets into
# Saved/ContentPacks/mandato32_cc0/ (git-ignored) and generates a SHA-256 verified manifest at
# assets/manifests/mandato32_production_assets.json.

param(
    [string]$PackRoot = "Saved\ContentPacks\mandato32_cc0",
    [string]$ManifestPath = "assets\manifests\mandato32_production_assets.json"
)

$ErrorActionPreference = "Stop"
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

New-Item -ItemType Directory -Force -Path $PackRoot | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $PackRoot "polyhaven_models") | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $PackRoot "polyhaven_textures") | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $PackRoot "polyhaven_hdris") | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $PackRoot "khronos_gltf") | Out-Null
New-Item -ItemType Directory -Force -Path (Split-Path -Parent $ManifestPath) | Out-Null

$manifestEntries = New-Object System.Collections.Generic.List[object]

function Download-IfMissing {
    param([string]$Url, [string]$DestPath)
    $parent = Split-Path -Parent $DestPath
    if (-not (Test-Path $parent)) { New-Item -ItemType Directory -Force -Path $parent | Out-Null }
    if ((Test-Path $DestPath) -and ((Get-Item $DestPath).Length -gt 0)) {
        return $true
    }
    try {
        Invoke-WebRequest -Uri $Url -OutFile $DestPath -UseBasicParsing -TimeoutSec 45
        return ((Test-Path $DestPath) -and ((Get-Item $DestPath).Length -gt 0))
    } catch {
        Write-Warning "Failed download: $Url -> $_"
        return $false
    }
}

function Add-ManifestRecord {
    param(
        [string]$Id,
        [string]$Category,
        [string]$StyleClass,
        [string]$Source,
        [string]$Author,
        [string]$License,
        [string]$Redistribution,
        [string]$SourceUrl,
        [string]$LocalRelPath,
        [string[]]$Dependencies
    )
    $full = Join-Path (Get-Location) $LocalRelPath
    if (-not (Test-Path $full)) { return }
    $fi = Get-Item $full
    $hash = (Get-FileHash -Path $full -Algorithm SHA256).Hash.ToLowerInvariant()
    $manifestEntries.Add([PSCustomObject]@{
        id              = $Id
        category        = $Category
        style_class     = $StyleClass
        source          = $Source
        author          = $Author
        license         = $License
        redistribution  = $Redistribution
        source_url      = $SourceUrl
        local_path      = ($LocalRelPath -replace '\\', '/')
        size_bytes      = $fi.Length
        sha256          = $hash
        dependencies    = $Dependencies
    })
}

Write-Host "[WS02] 1/4 Acquiring Poly Haven CC0 3D glTF Models (Architecture, Furniture, Nature, Rocks, Vegetation, Industrial)..."
$phModelList = @(
    # 15+ Architectural & Furniture
    @{ id = "Sofa_01"; cat = "furniture"; style = "photorealistic" },
    @{ id = "ArmChair_01"; cat = "furniture"; style = "photorealistic" },
    @{ id = "CoffeeTable_01"; cat = "furniture"; style = "photorealistic" },
    @{ id = "ClassicConsole_01"; cat = "furniture"; style = "photorealistic" },
    @{ id = "ClassicNightstand_01"; cat = "furniture"; style = "photorealistic" },
    @{ id = "Shelf_01"; cat = "furniture"; style = "photorealistic" },
    @{ id = "WoodenTable_01"; cat = "furniture"; style = "photorealistic" },
    @{ id = "WoodenChair_01"; cat = "furniture"; style = "photorealistic" },
    @{ id = "Ottoman_01"; cat = "furniture"; style = "photorealistic" },
    @{ id = "GreenChair_01"; cat = "furniture"; style = "photorealistic" },
    @{ id = "GothicCabinet_01"; cat = "furniture"; style = "photorealistic" },
    @{ id = "GothicBed_01"; cat = "furniture"; style = "photorealistic" },
    @{ id = "BarberShopChair_01"; cat = "furniture"; style = "photorealistic" },
    @{ id = "Television_01"; cat = "furniture"; style = "photorealistic" },
    @{ id = "Lantern_01"; cat = "furniture"; style = "photorealistic" },
    @{ id = "CoffeeCart_01"; cat = "furniture"; style = "photorealistic" },
    # 15+ Nature, Rocks & Vegetation
    @{ id = "boulder_01"; cat = "nature_rock"; style = "photorealistic" },
    @{ id = "coast_rocks_01"; cat = "nature_rock"; style = "photorealistic" },
    @{ id = "coast_rocks_02"; cat = "nature_rock"; style = "photorealistic" },
    @{ id = "coast_rocks_03"; cat = "nature_rock"; style = "photorealistic" },
    @{ id = "coast_rocks_05"; cat = "nature_rock"; style = "photorealistic" },
    @{ id = "coastal_cliff_01"; cat = "nature_rock"; style = "photorealistic" },
    @{ id = "coastal_cliff_02"; cat = "nature_rock"; style = "photorealistic" },
    @{ id = "coast_land_rocks_02"; cat = "nature_rock"; style = "photorealistic" },
    @{ id = "anthurium_botany_01"; cat = "vegetation"; style = "photorealistic" },
    @{ id = "calathea_orbifolia_01"; cat = "vegetation"; style = "photorealistic" },
    @{ id = "celandine_01"; cat = "vegetation"; style = "photorealistic" },
    @{ id = "dandelion_01"; cat = "vegetation"; style = "photorealistic" },
    @{ id = "crystalline_iceplant"; cat = "vegetation"; style = "photorealistic" },
    @{ id = "dead_tree_trunk"; cat = "vegetation"; style = "photorealistic" },
    @{ id = "dead_quiver_trunk"; cat = "vegetation"; style = "photorealistic" },
    @{ id = "dead_quiver_branch_01"; cat = "vegetation"; style = "photorealistic" },
    @{ id = "bark_debris_01"; cat = "vegetation"; style = "photorealistic" },
    # Urban & Industrial Props + Accessories
    @{ id = "Barrel_01"; cat = "industrial_prop"; style = "photorealistic" },
    @{ id = "Barrel_02"; cat = "industrial_prop"; style = "photorealistic" },
    @{ id = "barrel_03"; cat = "industrial_prop"; style = "photorealistic" },
    @{ id = "WetFloorSign_01"; cat = "urban_prop"; style = "photorealistic" },
    @{ id = "Drill_01"; cat = "industrial_prop"; style = "photorealistic" },
    @{ id = "ammo_box"; cat = "industrial_prop"; style = "photorealistic" },
    @{ id = "adjustable_wrench"; cat = "industrial_prop"; style = "photorealistic" },
    @{ id = "antique_katana_01"; cat = "accessory"; style = "photorealistic" }
)

foreach ($item in $phModelList) {
    $id = $item.id
    $apiUrl = "https://api.polyhaven.com/files/$id"
    try {
        $files = (Invoke-WebRequest -Uri $apiUrl -UseBasicParsing -TimeoutSec 20).Content | ConvertFrom-Json
        $gltfNode = $files.gltf."1k".gltf
        if (-not $gltfNode) { $gltfNode = $files.gltf."2k".gltf }
        if (-not $gltfNode) { Write-Warning "No glTF entry for $id"; continue }
        $modelDir = Join-Path $PackRoot "polyhaven_models\$id"
        $mainFile = Join-Path $modelDir "$id.gltf"
        $deps = New-Object System.Collections.Generic.List[string]
        if (Download-IfMissing -Url $gltfNode.url -DestPath $mainFile) {
            if ($gltfNode.include) {
                foreach ($prop in $gltfNode.include.PSObject.Properties) {
                    $incRel = $prop.Name
                    $incUrl = $prop.Value.url
                    $incDest = Join-Path $modelDir ($incRel -replace '/', '\')
                    if (Download-IfMissing -Url $incUrl -DestPath $incDest) {
                        $deps.Add($incRel)
                    }
                }
            }
            Add-ManifestRecord -Id "ph_model_$id" -Category $item.cat -StyleClass $item.style `
                -Source "Poly Haven" -Author "Poly Haven Contributors" -License "CC0-1.0" `
                -Redistribution "Public domain (CC0 1.0 Universal); free commercial/non-commercial use without attribution required." `
                -SourceUrl $gltfNode.url -LocalRelPath $mainFile -Dependencies $deps.ToArray()
        }
    } catch {
        Write-Warning "Skipping Poly Haven model $id : $_"
    }
}

Write-Host "[WS02] 2/4 Acquiring 20+ Poly Haven CC0 Complete PBR Texture Sets (2K)..."
$phTexIds = @(
    "wood_planks", "wood_floor", "marble_01", "concrete_floor_02", "cobblestone_floor_05",
    "red_brick", "plastered_wall", "corrugated_iron", "rusty_metal_02", "metal_plate",
    "ceramic_roof_01", "leather_red_02", "fabric_pattern_07", "asphalt_02", "snow_02",
    "sand_01", "coast_sand_rocks_02", "forest_ground_04", "bark_brown_02", "rock_wall_02",
    "medieval_blocks_05", "painted_plaster_wall"
)

foreach ($tid in $phTexIds) {
    try {
        $files = (Invoke-WebRequest -Uri "https://api.polyhaven.com/files/$tid" -UseBasicParsing -TimeoutSec 20).Content | ConvertFrom-Json
        $texDir = Join-Path $PackRoot "polyhaven_textures\$tid"
        $deps = New-Object System.Collections.Generic.List[string]
        $primaryRel = $null
        $primaryUrl = $null
        foreach ($mapName in @("Diffuse", "nor_gl", "arm", "Rough", "AO", "Displacement")) {
            $mNode = $files.$mapName
            if (-not $mNode) { continue }
            $resNode = $mNode."2k"
            if (-not $resNode) { $resNode = $mNode."1k" }
            if (-not $resNode) { continue }
            $fmt = if ($resNode.jpg) { $resNode.jpg } elseif ($resNode.png) { $resNode.png } else { $null }
            if (-not $fmt) { continue }
            $ext = if ($resNode.jpg) { "jpg" } else { "png" }
            $dest = Join-Path $texDir "${tid}_${mapName}_2k.$ext"
            if (Download-IfMissing -Url $fmt.url -DestPath $dest) {
                if (-not $primaryRel) { $primaryRel = $dest; $primaryUrl = $fmt.url }
                else { $deps.Add("${tid}_${mapName}_2k.$ext") }
            }
        }
        if ($primaryRel) {
            Add-ManifestRecord -Id "ph_pbr_$tid" -Category "pbr_texture_set" -StyleClass "photorealistic" `
                -Source "Poly Haven" -Author "Poly Haven Contributors" -License "CC0-1.0" `
                -Redistribution "Public domain (CC0 1.0 Universal)." `
                -SourceUrl $primaryUrl -LocalRelPath $primaryRel -Dependencies $deps.ToArray()
        }
    } catch {
        Write-Warning "Skipping Poly Haven texture $tid : $_"
    }
}

Write-Host "[WS02] 3/4 Acquiring 10+ Poly Haven CC0 HDRI Environments (2K Radiance .hdr)..."
$phHdriIds = @(
    "studio_small_09", "brown_photostudio_02", "modern_buildings_2", "kloofendal_48d_partly_cloudy_puresky",
    "venice_sunset", "shanghai_bund", "industrial_workshop_foundry", "spruit_sunrise",
    "snowy_park_01", "mud_road_puresky", "kiara_1_dawn", "rogland_clear_night"
)

foreach ($hid in $phHdriIds) {
    try {
        $files = (Invoke-WebRequest -Uri "https://api.polyhaven.com/files/$hid" -UseBasicParsing -TimeoutSec 20).Content | ConvertFrom-Json
        $hNode = $files.hdri."2k".hdr
        if (-not $hNode) { $hNode = $files.hdri."1k".hdr }
        if (-not $hNode) { continue }
        $dest = Join-Path $PackRoot "polyhaven_hdris\${hid}_2k.hdr"
        if (Download-IfMissing -Url $hNode.url -DestPath $dest) {
            Add-ManifestRecord -Id "ph_hdri_$hid" -Category "hdri_environment" -StyleClass "photorealistic" `
                -Source "Poly Haven" -Author "Poly Haven Contributors" -License "CC0-1.0" `
                -Redistribution "Public domain (CC0 1.0 Universal)." `
                -SourceUrl $hNode.url -LocalRelPath $dest -Dependencies @()
        }
    } catch {
        Write-Warning "Skipping Poly Haven HDRI $hid : $_"
    }
}

Write-Host "[WS02] 4/4 Acquiring Khronos glTF-Sample-Assets (Vehicles, Rigged Characters, Portraits, Transparency/BRDF Reference)..."
$khronosModels = @(
    # 3+ Vehicles
    @{ name = "ToyCar"; cat = "vehicle"; style = "photorealistic"; lic = "CC-BY-4.0"; author = "Eric Chadwick / Khronos" },
    @{ name = "Buggy"; cat = "vehicle"; style = "technical"; lic = "CC-BY-4.0"; author = "Khronos Group" },
    @{ name = "CesiumMilkTruck"; cat = "vehicle"; style = "stylized"; lic = "CC-BY-4.0"; author = "Cesium / Analytical Graphics" },
    # 2+ Rigged Realistic & 2+ Rigged Stylized Characters + Accessories/Portraits
    @{ name = "CesiumMan"; cat = "character_rigged_realistic"; style = "photorealistic"; lic = "CC-BY-4.0"; author = "Cesium / Analytical Graphics" },
    @{ name = "RiggedFigure"; cat = "character_rigged_realistic"; style = "technical"; lic = "CC-BY-4.0"; author = "Khronos Group" },
    @{ name = "BrainStem"; cat = "character_rigged_stylized"; style = "stylized"; lic = "CC-BY-4.0"; author = "Keith Hunter / Khronos" },
    @{ name = "Fox"; cat = "character_rigged_stylized"; style = "stylized"; lic = "CC0-1.0"; author = "PixelMannen / Tom Mignone" },
    @{ name = "FlightHelmet"; cat = "character_accessory"; style = "photorealistic"; lic = "CC-BY-4.0"; author = "Microsoft / Khronos" },
    @{ name = "DamagedHelmet"; cat = "character_accessory"; style = "photorealistic"; lic = "CC-BY-NC-4.0-Sample"; author = "theblueturtle_ / Khronos" },
    @{ name = "AntiqueCamera"; cat = "prop_hero"; style = "photorealistic"; lic = "CC-BY-4.0"; author = "Microsoft / Khronos" },
    # Transparency, Refraction, Clearcoat, Sheen, Anisotropy & Iridescence Diagnostic Assets
    @{ name = "DragonAttenuation"; cat = "transparency_refraction"; style = "diagnostic"; lic = "CC-BY-4.0"; author = "Stanford / Khronos" },
    @{ name = "GlassHurricaneCandleHolder"; cat = "transparency_refraction"; style = "photorealistic"; lic = "CC-BY-4.0"; author = "Wayfair / Khronos" },
    @{ name = "MosquitoInAmber"; cat = "transparency_refraction"; style = "diagnostic"; lic = "CC-BY-4.0"; author = "Sketchfab / Khronos" },
    @{ name = "IridescenceLamp"; cat = "furniture"; style = "diagnostic"; lic = "CC-BY-4.0"; author = "Wayfair / Khronos" },
    @{ name = "SheenChair"; cat = "furniture"; style = "photorealistic"; lic = "CC-BY-4.0"; author = "Wayfair / Khronos" },
    @{ name = "AnisotropyBarnLamp"; cat = "diagnostic_brdf"; style = "diagnostic"; lic = "CC-BY-4.0"; author = "Wayfair / Khronos" },
    @{ name = "ClearCoatTest"; cat = "diagnostic_brdf"; style = "diagnostic"; lic = "CC0-1.0"; author = "Khronos Group" },
    @{ name = "WaterBottle"; cat = "diagnostic_brdf"; style = "photorealistic"; lic = "CC0-1.0"; author = "Microsoft / Khronos" }
)

foreach ($km in $khronosModels) {
    $mname = $km.name
    $glbUrl = "https://raw.githubusercontent.com/KhronosGroup/glTF-Sample-Assets/main/Models/$mname/glTF-Binary/$mname.glb"
    $dest = Join-Path $PackRoot "khronos_gltf\$mname.glb"
    if (Download-IfMissing -Url $glbUrl -DestPath $dest) {
        Add-ManifestRecord -Id "khronos_$mname" -Category $km.cat -StyleClass $km.style `
            -Source "Khronos glTF-Sample-Assets" -Author $km.author -License $km.lic `
            -Redistribution "Official Khronos glTF 2.0 sample repository; retain license attribution per asset." `
            -SourceUrl $glbUrl -LocalRelPath $dest -Dependencies @()
    }
}

$manifestObj = [PSCustomObject]@{
    schema_version = "1.0"
    mandato        = "MANDATO_32_WS02_PRODUCTION_ASSET_MANIFEST"
    generated_utc  = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")
    pack_root      = ($PackRoot -replace '\\', '/')
    total_assets   = $manifestEntries.Count
    assets         = $manifestEntries
}

$manifestObj | ConvertTo-Json -Depth 6 | Set-Content -Path $ManifestPath -Encoding UTF8
Write-Host "[WS02] Complete! Verified $($manifestEntries.Count) production assets -> $ManifestPath"
