# MANDATO 51-P — Asset Audit (Meshy Protagonist)

**File sorgente (non modificato):** `C:\Users\Marco\Downloads\Meshy_AI_ironclad_rebel_rigged_20261212_animate (1).glb`  
**Copia di progetto:** `projects/MetallariVsTruzzi/Content/Characters/Salvo/Salvo_Ironclad.glb`  
**Dimensione:** 36.740.612 byte (glTF 2.0 binario, generator `Khronos glTF Blender I/O v4.5.51`)

## Geometria & Attributi
- **Mesh:** 1 (`Mesh_0`), 1 primitiva (`Material_0`, `doubleSided: true`).
- **Topologia:** 10.895 vertici, 10.000 triangoli.
- **Attributi presenti:** `POSITION`, `NORMAL`, `TEXCOORD_0`, `TANGENT`, `JOINTS_0`, `WEIGHTS_0`.
- **Bounding box locale:** `min = [-0.375, 0.000, -0.206]`, `max = [0.375, 1.800, 0.206]` -> **altezza esatta 1,80 m**, piedi poggiati esattamente a `Y = 0,0`.
- **Gerarchia nodi:** `node 25 (Armature)` con `scale = [0.01, 0.01, 0.01]` e rotazione `0°` (Y-up nativo), figli `node 24 (char1)` e `node 23 (mixamorig:Hips)`.

## Scheletro (24 ossa, nomenclatura Mixamo)
`mixamorig:Hips`, `Spine`, `Spine1`, `Spine2`, `Neck`, `Head`, `HeadTop_End`, `headfront`, `LeftShoulder`, `LeftArm`, `LeftForeArm`, `LeftHand`, `RightShoulder`, `RightArm`, `RightForeArm`, `RightHand`, `LeftUpLeg`, `LeftLeg`, `LeftFoot`, `LeftToeBase`, `RightUpLeg`, `RightLeg`, `RightFoot`, `RightToeBase`.  
Assenza di ossa dita (`LeftHand`/`RightHand` sono foglie): verificata compatibilità con socket chitarra.

## Texture incorporate (estratte in `Content/Textures/SalvoMeshy/` senza modificare l'originale)
- `Image_0` (`salvo_basecolor.png`): 4096×4096 RGB PNG (16,85 MB) — pelle anime, capelli lunghi castani, giacca di pelle nera con borchie/cerniere, bracciali borchiati, anfibi.
- `Image_1` (`salvo_normal.png`): 4096×4096 RGB PNG (16,47 MB).
- `Image_2` (`salvo_mr.png`): 2048×2048 RGB PNG (2,33 MB) — AO R=255, Roughness G media 140,6/255 (`0.55`, range `0.33..1.0`), Metallic B media 5/255 (picco `246/255 = 0.96` su borchie e cerniere).

## Animazioni native
- `Running`: 48 canali, durata `0,633 s`.
- `Walking`: 48 canali, durata `1,033 s`.
