#!/usr/bin/env python3
"""
RedDragonEngine — Generic 3D-Aware Anime Character Texture & PBR Reconstruction Pipeline (M51-P2).
Rasterizes 3D positions, normals, and skeletal weights onto UV space to perform:
  1. UV gutter/seam dilation (eliminating black seam bleeding across mipmaps).
  2. 14-region semantic material segmentation (Skin, Eyes, Eyebrows, Lips, Hair, Jacket,
     TShirt, Pants, Boots, Belt, Chain, Studs, Zippers, Accessories).
  3. Non-destructive Anime Face & Skin restoration (removing AI dark blotches, ceramic overexposure,
     and enhancing lips, eyes, eyebrows, nose bridge, and under-hair/chin warm anime shadows).
  4. Baked-highlight removal on dark leather/fabric + physically differentiated ORM & Normal maps.
"""
import struct, json, io, os, sys
import numpy as np
from PIL import Image, ImageFilter

REGION_NAMES = {
    0: "Background",
    1: "Skin",
    2: "Eyes",
    3: "Eyebrows",
    4: "Lips",
    5: "Hair",
    6: "Jacket",
    7: "TShirt",
    8: "Pants",
    9: "Boots",
    10: "Belt",
    11: "Chain",
    12: "Studs",
    13: "Zippers",
    14: "Accessories",
}

REGION_COLORS = {
    0: (12, 12, 18),
    1: (245, 188, 158),   # Skin
    2: (60, 220, 255),    # Eyes
    3: (110, 65, 45),     # Eyebrows
    4: (235, 95, 115),    # Lips
    5: (195, 110, 55),    # Hair
    6: (55, 65, 95),      # Jacket
    7: (95, 55, 120),     # TShirt
    8: (45, 115, 95),     # Pants
    9: (120, 85, 50),     # Boots
    10: (180, 150, 60),   # Belt
    11: (250, 230, 90),   # Chain
    12: (220, 220, 240),  # Studs
    13: (160, 200, 230),  # Zippers
    14: (255, 140, 220),  # Accessories
}

def load_glb(glb_path):
    with open(glb_path, 'rb') as f:
        f.read(12)
        clen, _ = struct.unpack('<II', f.read(8))
        gltf = json.loads(f.read(clen))
        blen, _ = struct.unpack('<II', f.read(8))
        bin_data = f.read(blen)

    def read_acc(i):
        acc = gltf['accessors'][i]
        bv = gltf['bufferViews'][acc['bufferView']]
        off = bv.get('byteOffset', 0) + acc.get('byteOffset', 0)
        n = {'SCALAR': 1, 'VEC2': 2, 'VEC3': 3, 'VEC4': 4}[acc['type']]
        dt = {5121: np.uint8, 5123: np.uint16, 5125: np.uint32, 5126: np.float32}[acc['componentType']]
        a = np.frombuffer(bin_data, dtype=dt, count=acc['count'] * n, offset=off)
        return a.reshape((acc['count'], n)) if n > 1 else a

    prim = gltf['meshes'][0]['primitives'][0]
    pos = read_acc(prim['attributes']['POSITION']).astype(np.float32)
    nrm = read_acc(prim['attributes']['NORMAL']).astype(np.float32)
    uv = np.clip(read_acc(prim['attributes']['TEXCOORD_0']).astype(np.float32), 0.0, 0.99999)
    jnt = read_acc(prim['attributes']['JOINTS_0']).astype(np.int32)
    wgt = read_acc(prim['attributes']['WEIGHTS_0']).astype(np.float32)
    idx = read_acc(prim['indices']).reshape((-1, 3)).astype(np.int32)
    joints = [gltf['nodes'][j].get('name', f'bone_{j}') for j in gltf['skins'][0]['joints']]

    imgs = []
    for img in gltf['images']:
        bv = gltf['bufferViews'][img['bufferView']]
        raw = bin_data[bv.get('byteOffset', 0):bv.get('byteOffset', 0) + bv['byteLength']]
        imgs.append(Image.open(io.BytesIO(raw)).convert('RGB'))
    # GLB order verified in audit: [0]=Normal(4K), [1]=BaseColor(4K), [2]=MR(2K)
    return pos, nrm, uv, jnt, wgt, idx, joints, imgs[1], imgs[0], imgs[2]

def rasterize_uv_attributes(pos, nrm, uv, head_w, hand_w, foot_w, idx, res=2048):
    """Fast vectorized bounding-box barycentric rasterizer onto res x res UV grid."""
    valid = np.zeros((res, res), dtype=bool)
    pos_map = np.zeros((res, res, 3), dtype=np.float32)
    nrm_map = np.zeros((res, res, 3), dtype=np.float32)
    hw_map = np.zeros((res, res), dtype=np.float32)
    hand_map = np.zeros((res, res), dtype=np.float32)
    foot_map = np.zeros((res, res), dtype=np.float32)

    uv_px = uv * (res - 1)
    for t in range(len(idx)):
        i0, i1, i2 = idx[t]
        p0, p1, p2 = uv_px[i0], uv_px[i1], uv_px[i2]
        min_x = max(0, int(math.floor(min(p0[0], p1[0], p2[0]))))
        max_x = min(res - 1, int(math.ceil(max(p0[0], p1[0], p2[0]))))
        min_y = max(0, int(math.floor(min(p0[1], p1[1], p2[1]))))
        max_y = min(res - 1, int(math.ceil(max(p0[1], p1[1], p2[1]))))
        if max_x - min_x > res // 2 or max_y - min_y > res // 2:
            continue
        denom = (p1[1] - p2[1]) * (p0[0] - p2[0]) + (p2[0] - p1[0]) * (p0[1] - p2[1])
        if abs(denom) < 1e-6:
            continue
        xs = np.arange(min_x, max_x + 1, dtype=np.float32)
        ys = np.arange(min_y, max_y + 1, dtype=np.float32)
        gx, gy = np.meshgrid(xs, ys)
        w0 = ((p1[1] - p2[1]) * (gx - p2[0]) + (p2[0] - p1[0]) * (gy - p2[1])) / denom
        w1 = ((p2[1] - p0[1]) * (gx - p2[0]) + (p0[0] - p2[0]) * (gy - p2[1])) / denom
        w2 = 1.0 - w0 - w1
        inside = (w0 >= -0.02) & (w1 >= -0.02) & (w2 >= -0.02)
        if not np.any(inside):
            continue
        w0c = w0[inside][:, None]
        w1c = w1[inside][:, None]
        w2c = w2[inside][:, None]
        sub_valid = valid[min_y:max_y + 1, min_x:max_x + 1]
        sub_valid[inside] = True
        sub_pos = pos_map[min_y:max_y + 1, min_x:max_x + 1]
        sub_pos[inside] = w0c * pos[i0] + w1c * pos[i1] + w2c * pos[i2]
        sub_nrm = nrm_map[min_y:max_y + 1, min_x:max_x + 1]
        sub_nrm[inside] = w0c * nrm[i0] + w1c * nrm[i1] + w2c * nrm[i2]
        sub_hw = hw_map[min_y:max_y + 1, min_x:max_x + 1]
        sub_hw[inside] = w0[inside] * head_w[i0] + w1[inside] * head_w[i1] + w2[inside] * head_w[i2]
        sub_hand = hand_map[min_y:max_y + 1, min_x:max_x + 1]
        sub_hand[inside] = w0[inside] * hand_w[i0] + w1[inside] * hand_w[i1] + w2[inside] * hand_w[i2]
        sub_foot = foot_map[min_y:max_y + 1, min_x:max_x + 1]
        sub_foot[inside] = w0[inside] * foot_w[i0] + w1[inside] * foot_w[i1] + w2[inside] * foot_w[i2]

    return valid, pos_map, nrm_map, hw_map, hand_map, foot_map

import math

def dilate_seam_gutter(rgb_arr, valid_mask, iterations=8):
    """Dilates valid UV island border pixels outward into black UV gutter to prevent mipmap seam bleeding."""
    out = rgb_arr.copy()
    mask = valid_mask.copy()
    for _ in range(iterations):
        # 4-neighbor shift
        acc = np.zeros_like(out, dtype=np.float32)
        cnt = np.zeros(mask.shape, dtype=np.float32)
        for dy, dx in ((-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (-1, 1), (1, -1), (1, 1)):
            shifted_m = np.roll(np.roll(mask, dy, axis=0), dx, axis=1)
            shifted_c = np.roll(np.roll(out, dy, axis=0), dx, axis=1)
            acc += shifted_c * shifted_m[:, :, None]
            cnt += shifted_m
        fill = (~mask) & (cnt > 0)
        if not np.any(fill):
            break
        out[fill] = (acc[fill] / cnt[fill][:, None]).astype(out.dtype)
        mask[fill] = True
    return out

def run_pipeline(glb_path, proj_tex_dir, evidence_tex_dir):
    os.makedirs(proj_tex_dir, exist_ok=True)
    os.makedirs(evidence_tex_dir, exist_ok=True)
    pos, nrm, uv, jnt, wgt, idx, joints, im_base4k, im_norm4k, im_mr2k = load_glb(glb_path)

    def bone_weight_for(names):
        bids = [joints.index(n) for n in names if n in joints]
        m = np.isin(jnt, bids)
        return np.sum(np.where(m, wgt, 0.0), axis=1).astype(np.float32)

    head_w = bone_weight_for(['mixamorig:Head', 'mixamorig:Neck', 'headfront'])
    hand_w = bone_weight_for(['mixamorig:LeftHand', 'mixamorig:RightHand', 'mixamorig:LeftForeArm', 'mixamorig:RightForeArm'])
    foot_w = bone_weight_for(['mixamorig:LeftFoot', 'mixamorig:RightFoot', 'mixamorig:LeftToeBase', 'mixamorig:RightToeBase'])

    print("Rasterizing 3D attributes onto 2048x2048 UV grid...")
    valid2k, pos2k, nrm2k, hw2k, hand2k, foot2k = rasterize_uv_attributes(
        pos, nrm, uv, head_w, hand_w, foot_w, idx, res=2048
    )

    # Upsample 3D maps to 4096x4096 via nearest/bilinear for 4K BaseColor & Normal processing
    def up4k(arr, mode=Image.BILINEAR):
        if arr.ndim == 2:
            im = Image.fromarray(arr.astype(np.float32), mode='F').resize((4096, 4096), mode)
            return np.array(im)
        chans = [np.array(Image.fromarray(arr[:, :, c].astype(np.float32), mode='F').resize((4096, 4096), mode)) for c in range(arr.shape[2])]
        return np.stack(chans, axis=2)

    valid4k = up4k(valid2k.astype(np.float32), Image.NEAREST) > 0.5
    pos4k = up4k(pos2k, Image.BILINEAR)
    nrm4k = up4k(nrm2k, Image.BILINEAR)
    hw4k = up4k(hw2k, Image.BILINEAR)
    hand4k = up4k(hand2k, Image.BILINEAR)
    foot4k = up4k(foot2k, Image.BILINEAR)

    base = np.array(im_base4k, dtype=np.float32)
    norm = np.array(im_norm4k, dtype=np.float32)
    mr2k = np.array(im_mr2k, dtype=np.float32)
    mr4k_metal = up4k(mr2k[:, :, 2], Image.BILINEAR)

    r, g, b = base[:, :, 0], base[:, :, 1], base[:, :, 2]
    max_c = np.maximum(np.maximum(r, g), b)
    min_c = np.minimum(np.minimum(r, g), b)
    sat = np.where(max_c > 1e-3, (max_c - min_c) / np.maximum(max_c, 1.0), 0.0)
    lum = 0.299 * r + 0.587 * g + 0.114 * b

    x3, y3, z3 = pos4k[:, :, 0], pos4k[:, :, 1], pos4k[:, :, 2]

    # --- 1. 14-REGION SEMANTIC SEGMENTATION (WS08) ---
    reg = np.zeros((4096, 4096), dtype=np.uint8)

    is_skin_tone = (r > 135) & (r > g + 10) & (g > b + 6) & (r - b > 24)
    # Require head/neck bone influence (`hw4k > 0.28`) or upper-back hair height (`y3 > 1.46`) so jacket collar reflections stay black leather!
    is_hair_tone = (r > 55) & (r > g * 1.18) & (g > b * 1.12) & (sat > 0.22) & (~is_skin_tone) & ((hw4k > 0.28) | ((y3 > 1.46) & (z3 < 0.02)))
    # Restrict metallic auto-detection strictly below head/neck so pale baked face highlights are never tagged as metal!
    is_bright_metal = ((mr4k_metal > 45) | ((lum > 145) & (sat < 0.18))) & (~is_skin_tone) & (hw4k < 0.22) & (y3 < 1.50)

    # Default garment regions by 3D height
    reg[valid4k & (y3 >= 1.02)] = 6   # Jacket
    reg[valid4k & (y3 < 1.02) & (y3 >= 0.24)] = 8  # Pants
    reg[valid4k & (y3 < 0.24)] = 9    # Boots

    # T-Shirt (inner front chest)
    in_tshirt = valid4k & (y3 >= 1.06) & (y3 <= 1.44) & (np.abs(x3) < 0.105) & (z3 > 0.055) & (~is_skin_tone)
    reg[in_tshirt] = 7

    # Belt (waist band)
    in_belt = valid4k & (y3 >= 0.97) & (y3 <= 1.055)
    reg[in_belt] = 10

    # Skin (face, neck, forearms, hands — include all non-dark head surface pixels so overexposed white brow/forehead glare is restored as Skin!)
    is_head_skin = valid4k & (hw4k > 0.35) & (y3 > 1.48) & (~is_hair_tone) & (lum > 78)
    in_skin = (valid4k & is_skin_tone & ((hw4k > 0.25) | (hand4k > 0.25) | (y3 > 1.38))) | is_head_skin
    reg[in_skin] = 1

    # Hair (override head skin where chestnut hair strands or dark hair roots exist)
    is_dark_hair_cap = valid4k & (hw4k > 0.35) & (y3 > 1.52) & ((z3 < 0.045) | (y3 > 1.725)) & (~is_skin_tone)
    reg[valid4k & (is_hair_tone | is_dark_hair_cap)] = 5

    # Metallic details & accessories
    # Chain / Pendant on chest
    in_chain = valid4k & is_bright_metal & (y3 >= 1.23) & (y3 <= 1.49) & (np.abs(x3) < 0.095) & (z3 > 0.07)
    reg[in_chain] = 11
    # Studs (wristbands & collar snaps)
    in_studs = valid4k & is_bright_metal & (((hand4k > 0.3) & (y3 < 1.25)) | ((y3 > 1.40) & (np.abs(x3) > 0.06)))
    reg[in_studs] = 12
    # Boot laces / belt buckle -> Accessories (14)
    in_acc = valid4k & ((lum > 140) & (sat < 0.20)) & ((y3 < 0.24) | in_belt)
    reg[in_acc] = 14
    # Jacket Zippers (remaining bright metal on torso)
    in_zip = valid4k & is_bright_metal & (y3 >= 1.05) & (y3 <= 1.45) & (~in_chain) & (~in_studs) & (~in_acc)
    reg[in_zip] = 13

    # Facial sub-regions in 3D head coordinates!
    front_head = valid4k & (hw4k > 0.45) & (z3 > 0.045)
    # Eyes: tightly bound to true 3D orbital sockets (Y in [1.653, 1.681], |X| in [0.015, 0.047], Z > 0.068)
    in_eye_box = front_head & (y3 >= 1.653) & (y3 <= 1.681) & (np.abs(x3) >= 0.015) & (np.abs(x3) <= 0.047) & (z3 > 0.068)
    is_eye_px = in_eye_box & ((~is_skin_tone) | (lum < 150) | ((lum > 212) & (sat < 0.15)))
    reg[is_eye_px] = 2

    # Eyebrows: clean 3D anime brow arc above orbital rim (Y in [1.683, 1.705], |X| in [0.013, 0.052])
    brow_arc_y = 1.693 + 0.0035 * np.sin(np.clip((np.abs(x3) - 0.013) / 0.038, 0.0, 1.0) * math.pi)
    brow_gauss = np.exp(-((((y3 - brow_arc_y) / 0.0046) ** 2) + (((np.abs(x3) - 0.031) / 0.019) ** 4))) * front_head.astype(np.float32) * (z3 > 0.070).astype(np.float32)
    in_brow_box = front_head & (y3 >= 1.682) & (y3 <= 1.707) & (np.abs(x3) >= 0.012) & (np.abs(x3) <= 0.054) & (z3 > 0.068)
    # Any dark brow pixel OR pixel inside the 3D brow arch becomes Eyebrow (3), while any pale baked glare around it stays warm Skin (1)!
    is_brow_px = (in_brow_box & (lum < 178)) | (brow_gauss > 0.42)
    reg[in_brow_box & (~is_brow_px) & (reg != 5)] = 1
    reg[is_brow_px & (reg != 5)] = 3

    # Lips: auto-detect actual painted mouth line around Y in [1.602, 1.630], |X| < 0.018, Z > 0.080
    mouth_probe = front_head & (y3 >= 1.602) & (y3 <= 1.630) & (np.abs(x3) <= 0.016) & (z3 > 0.080)
    if np.any(mouth_probe):
        # Darkest 15% pixels in mouth_probe locate the true painted mouth crease Y!
        mp_lums = lum[mouth_probe]
        mp_ys = y3[mouth_probe]
        thresh = np.percentile(mp_lums, 20)
        mouth_y = float(np.median(mp_ys[mp_lums <= thresh]))
    else:
        mouth_y = 1.616
    print(f"Auto-detected true 3D mouth line at Y = {mouth_y:.4f} m")
    lip_gauss = np.exp(-(((x3 / 0.019) ** 2) + (((y3 - mouth_y) / 0.0068) ** 2))) * front_head.astype(np.float32) * (z3 > 0.078).astype(np.float32)
    in_lips = lip_gauss > 0.35
    reg[in_lips] = 4

    # --- 2. FACE & SKIN RESTORATION (WS06 + WS07 + WS11) ---
    restored = base.copy()

    # 2a. Remove dark AI blotch artifacts on cheek/chin skin (like the grey triangle seen in face_cluster_0)
    # Any pixel inside front/side face box (Y in [1.54, 1.648], Z > 0.02, hw > 0.45) that isn't hair or lips
    # but has low saturation / anomalous darkness gets smoothly healed toward warm anime skin!
    cheek_chin_zone = valid4k & (hw4k > 0.45) & (y3 >= 1.545) & (y3 < 1.646) & (z3 > 0.02) & (reg != 5) & (reg != 4)
    ai_blotch = cheek_chin_zone & ((sat < 0.16) | (lum < 175))
    # Smooth local skin reference via blurred base
    blurred_skin = np.array(im_base4k.filter(ImageFilter.GaussianBlur(radius=18)), dtype=np.float32)
    warm_ref = np.stack([
        np.clip(blurred_skin[:, :, 0] * 0.96 + 18, 205, 238),
        np.clip(blurred_skin[:, :, 1] * 0.88 + 10, 162, 194),
        np.clip(blurred_skin[:, :, 2] * 0.82 + 6, 136, 166),
    ], axis=2)
    restored[ai_blotch] = warm_ref[ai_blotch]
    reg[ai_blotch] = 1

    # 2b. Re-grade all Skin pixels: eliminate overexposed white/ceramic glare & add warm anime shading
    skin_mask = (reg == 1) | (reg == 4)
    sr = restored[:, :, 0]
    sg = restored[:, :, 1]
    sb = restored[:, :, 2]

    # Soft knee compression on over-bright pale skin (>215) -> rich warm anime peach/amber
    t_lum = (0.299 * sr + 0.587 * sg + 0.114 * sb) / 255.0
    # Warm anime ramp based on local luminance + 3D normal & under-chin / under-hair AO
    ny = np.clip(nrm4k[:, :, 1], -1.0, 1.0)
    nz = np.clip(nrm4k[:, :, 2], -1.0, 1.0)
    under_chin = np.clip((0.15 - ny) * 0.55, 0.0, 0.25) * ((y3 < 1.58) & (y3 > 1.44)).astype(np.float32)
    under_fringe = np.clip((y3 - 1.675) / 0.055, 0.0, 1.0) * 0.14 * (hw4k > 0.4).astype(np.float32)
    cheek_blush = np.exp(-(((np.abs(x3) - 0.036) / 0.022) ** 2 + ((y3 - 1.636) / 0.018) ** 2)) * 0.10 * (z3 > 0.05).astype(np.float32)
    nose_tip_warm = np.exp(-(((x3) / 0.011) ** 2 + ((y3 - 1.636) / 0.012) ** 2)) * 0.07 * (z3 > 0.085).astype(np.float32)

    shade = np.clip(t_lum * 0.82 + 0.12 - under_chin - under_fringe, 0.35, 0.92)
    new_sr = np.clip((196.0 + shade * 46.0) + cheek_blush * 22.0 + nose_tip_warm * 16.0, 150, 238)
    new_sg = np.clip((134.0 + shade * 58.0) - cheek_blush * 10.0 - nose_tip_warm * 8.0, 102, 192)
    new_sb = np.clip((110.0 + shade * 52.0) - cheek_blush * 8.0 - nose_tip_warm * 6.0, 84, 164)

    restored[skin_mask, 0] = 0.28 * sr[skin_mask] + 0.72 * new_sr[skin_mask]
    restored[skin_mask, 1] = 0.22 * sg[skin_mask] + 0.78 * new_sg[skin_mask]
    restored[skin_mask, 2] = 0.20 * sb[skin_mask] + 0.80 * new_sb[skin_mask]

    # 2c. Anime Lips definition (smooth Gaussian blend centered on true painted mouth_y — zero box edges!)
    w_lip = np.clip(lip_gauss * 0.85, 0.0, 0.85)
    lip_mask = w_lip > 0.02
    wl = w_lip[lip_mask]
    restored[lip_mask, 0] = restored[lip_mask, 0] * (1.0 - 0.04 * wl) + 4.0 * wl
    restored[lip_mask, 1] = restored[lip_mask, 1] * (1.0 - 0.14 * wl)
    restored[lip_mask, 2] = restored[lip_mask, 2] * (1.0 - 0.15 * wl)
    # Subtle soft crease enhancement right along true mouth_y & tiny lower-lip shadow accent
    crease_w = np.exp(-(((x3 / 0.016) ** 2) + (((y3 - mouth_y) / 0.0016) ** 2))) * front_head.astype(np.float32) * (z3 > 0.082).astype(np.float32)
    cm = crease_w > 0.05
    restored[cm] *= (1.0 - 0.24 * crease_w[cm][:, None])
    under_w = np.exp(-(((x3 / 0.009) ** 2) + (((y3 - (mouth_y - 0.0085)) / 0.0022) ** 2))) * front_head.astype(np.float32) * (z3 > 0.080).astype(np.float32)
    um = under_w > 0.05
    restored[um] *= (1.0 - 0.13 * under_w[um][:, None])

    # 2d. Anime Nose bridge subtle soft shadow accent
    nose_w = np.exp(-((((x3 + 0.0045) / 0.0022) ** 2) + (((y3 - 1.650) / 0.014) ** 2))) * front_head.astype(np.float32) * (z3 > 0.088).astype(np.float32)
    nm = nose_w > 0.05
    restored[nm] *= (1.0 - 0.11 * nose_w[nm][:, None])

    # 2e. Anime Eyes & Eyebrows enhancement
    # Deepen upper lash line & pupil contrast, keep sclera clean soft ivory, enrich amber-brown iris
    eye_dark = (reg == 2) & (lum < 95)
    eye_mid = (reg == 2) & (lum >= 95) & (lum < 185)
    eye_sclera = (reg == 2) & (lum >= 185)
    restored[eye_dark] *= 0.55  # deeper black lashes & pupil
    # Warm amber-crimson rock/anime iris on mid-tones
    restored[eye_mid, 0] = np.clip(restored[eye_mid, 0] * 1.15 + 18, 95, 210)
    restored[eye_mid, 1] = np.clip(restored[eye_mid, 1] * 0.88 + 6, 55, 145)
    restored[eye_mid, 2] = np.clip(restored[eye_mid, 2] * 0.72, 35, 105)
    restored[eye_sclera] = np.clip(restored[eye_sclera] * 0.96 + 8, 200, 244)

    # Crisp anime catchlight dot auto-centered on actual left & right dark iris centroids!
    for side_sign in (1.0, -1.0):
        iris_cand = (reg == 2) & (lum < 115) & ((x3 * side_sign) > 0.012)
        if np.any(iris_cand):
            ix = float(np.median(x3[iris_cand])) + 0.0018 * side_sign
            iy = float(np.median(y3[iris_cand])) + 0.0022
            cw = np.exp(-(((x3 - ix) / 0.0017) ** 2 + ((y3 - iy) / 0.0017) ** 2)) * in_eye_box.astype(np.float32)
            cm = cw > 0.15
            restored[cm] = restored[cm] * (1.0 - cw[cm][:, None]) + np.array([252.0, 250.0, 255.0]) * cw[cm][:, None]

    # Eyebrows: smooth rich dark chestnut anime brow arch (eliminating any white baked Meshy brow halo!)
    brows = (reg == 3)
    restored[brows, 0] = np.clip(restored[brows, 0] * 0.34 + 36, 44, 92)
    restored[brows, 1] = np.clip(restored[brows, 1] * 0.28 + 22, 26, 62)
    restored[brows, 2] = np.clip(restored[brows, 2] * 0.24 + 16, 18, 48)
    # Soft feather along brow border so brows blend naturally into warm forehead skin
    brow_feather = (brow_gauss > 0.12) & (reg == 1)
    bf = np.clip(brow_gauss[brow_feather] * 0.65, 0.0, 0.55)
    restored[brow_feather, 0] = restored[brow_feather, 0] * (1.0 - bf) + 68.0 * bf
    restored[brow_feather, 1] = restored[brow_feather, 1] * (1.0 - bf) + 44.0 * bf
    restored[brow_feather, 2] = restored[brow_feather, 2] * (1.0 - bf) + 34.0 * bf

    # Crisp anime upper eyelash definition arc right along upper eyelid (Y ~ 1.676)
    lash_arc_y = 1.6755 + 0.0022 * np.sin(np.clip((np.abs(x3) - 0.016) / 0.028, 0.0, 1.0) * math.pi)
    lash_w = np.exp(-((((y3 - lash_arc_y) / 0.0014) ** 2) + (((np.abs(x3) - 0.030) / 0.014) ** 4))) * in_eye_box.astype(np.float32)
    lm = lash_w > 0.18
    lw = np.clip(lash_w[lm] * 0.80, 0.0, 0.80)
    restored[lm, 0] = restored[lm, 0] * (1.0 - lw) + 24.0 * lw
    restored[lm, 1] = restored[lm, 1] * (1.0 - lw) + 16.0 * lw
    restored[lm, 2] = restored[lm, 2] * (1.0 - lw) + 18.0 * lw

    # 2f. Hair richness: deepen shadow strands & warm chestnut midtones without plastic glare
    hair_m = (reg == 5)
    restored[hair_m, 0] = np.clip(restored[hair_m, 0] * 1.06 + 4, 34, 178)
    restored[hair_m, 1] = np.clip(restored[hair_m, 1] * 0.94 + 2, 20, 112)
    restored[hair_m, 2] = np.clip(restored[hair_m, 2] * 0.86, 14, 78)

    # 2g. Remove AI baked grey/white plastic sheen on black leather Jacket, TShirt & Pants smoothly!
    # Use a smooth chest falloff between Jacket and TShirt so no rectangular boundary ever appears!
    garment_m = (reg == 6) | (reg == 7) | (reg == 8)
    glum = lum[garment_m]
    tshirt_blend = np.exp(-(((x3[garment_m] / 0.095) ** 4) + (((y3[garment_m] - 1.25) / 0.20) ** 4))) * (z3[garment_m] > 0.04).astype(np.float32)
    target_max = 60.0 - 18.0 * tshirt_blend
    lift = 20.0 - 4.0 * tshirt_blend
    t = np.clip(glum / 220.0, 0.0, 1.0) ** 0.75
    mapped = lift + t * (target_max - lift)
    scale = mapped / np.maximum(glum, 1.0)
    for c, tint in enumerate((0.98, 0.98, 1.04)):
        restored[garment_m, c] = np.clip(restored[garment_m, c] * scale * tint, 14.0, 76.0)

    # 2h. Dilate UV island borders by 8px to eliminate black UV seam bleeding!
    print("Dilating UV island gutters (8px) to eliminate mipmap seam bleeding...")
    restored_u8 = np.clip(restored, 0, 255).astype(np.uint8)
    restored_padded = dilate_seam_gutter(restored_u8, valid4k, iterations=8)

    # --- 3. NORMAL MAP REFINEMENT (eliminate ceramic skin noise, preserve leather/hair) ---
    print("Refining 4K Normal Map (smoothing AI skin micro-noise)...")
    norm_smooth = np.array(im_norm4k.filter(ImageFilter.GaussianBlur(radius=3.5)), dtype=np.float32)
    norm_out = norm.copy()
    face_skin = (reg == 1) | (reg == 4)
    # Blend 70% smoothed normal + 30% flat tangent normal [128,128,255] on face/neck skin for clean anime shading!
    norm_out[face_skin, 0] = 0.45 * norm_smooth[face_skin, 0] + 0.55 * 128.0
    norm_out[face_skin, 1] = 0.45 * norm_smooth[face_skin, 1] + 0.55 * 128.0
    norm_out[face_skin, 2] = 0.45 * norm_smooth[face_skin, 2] + 0.55 * 255.0
    # Re-normalize tangent-space vectors
    nv = (norm_out / 255.0) * 2.0 - 1.0
    nlen = np.maximum(np.linalg.norm(nv, axis=2, keepdims=True), 1e-5)
    nv = nv / nlen
    norm_u8 = np.clip((nv * 0.5 + 0.5) * 255.0, 0, 255).astype(np.uint8)

    # --- 4. PHYSICALLY DIFFERENTIATED ORM MAP (2048x2048: R=AO, G=Roughness, B=Metallic) ---
    print("Reconstructing 2K ORM Map across all 14 semantic regions...")
    reg2k = np.array(Image.fromarray(reg).resize((2048, 2048), Image.NEAREST))
    norm2k = np.array(im_norm4k.resize((2048, 2048), Image.BILINEAR), dtype=np.float32)
    n2v = (norm2k / 255.0) * 2.0 - 1.0
    # Cavity AO from normal z-component + anatomical 3D crevices
    cavity_ao = np.clip(n2v[:, :, 2], 0.35, 1.0) ** 0.65
    y2k = pos2k[:, :, 1]
    ny2k = nrm2k[:, :, 1]
    crevice_ao = 1.0 - 0.25 * np.clip(-ny2k, 0.0, 1.0) * ((y2k > 1.38) & (y2k < 1.60)).astype(np.float32)
    ao_2k = np.clip(cavity_ao * crevice_ao * 255.0, 90, 255).astype(np.uint8)

    rough_lut = {
        0: 200,
        1: 196,  # Skin: 0.77 matte warm anime skin (zero ceramic plastic!)
        2: 26,   # Eyes: 0.10 crisp lively eye reflections
        3: 185,  # Eyebrows: 0.73
        4: 148,  # Lips: 0.58 soft natural sheen
        5: 132,  # Hair: 0.52 stylized anisotropic sheen
        6: 145,  # Leather Jacket: 0.57 supple leather (distinct from cotton & skin!)
        7: 232,  # Cotton T-Shirt: 0.91 deep matte fabric
        8: 208,  # Jeans/Pants: 0.82 rugged denim/twill
        9: 118,  # Combat Boots: 0.46 polished boot leather
        10: 128, # Belt: 0.50
        11: 54,  # Chain/Pendant: 0.21 bright silver metal
        12: 58,  # Studs: 0.23 chrome studs
        13: 62,  # Zippers: 0.24 steel zippers
        14: 170, # Laces/Accessories: 0.67
    }
    metal_lut = {
        0: 0, 1: 0, 2: 0, 3: 0, 4: 0, 5: 0, 6: 0, 7: 0, 8: 0, 9: 0,
        10: 35, 11: 238, 12: 235, 13: 230, 14: 40,
    }
    orig_rough_var = (mr2k[:, :, 1] - 140.0) * 0.22  # retain subtle micro-surface variation!
    rough_2k = np.zeros((2048, 2048), dtype=np.float32)
    metal_2k = np.zeros((2048, 2048), dtype=np.float32)
    for rid in range(15):
        m = (reg2k == rid)
        rough_2k[m] = np.clip(rough_lut[rid] + orig_rough_var[m], 18, 248)
        metal_2k[m] = metal_lut[rid]

    orm_u8 = np.stack([
        ao_2k,
        rough_2k.astype(np.uint8),
        metal_2k.astype(np.uint8),
    ], axis=2)
    orm_padded = dilate_seam_gutter(orm_u8, valid2k, iterations=6)

    # --- 5. SAVE NON-DESTRUCTIVE DERIVED ASSETS + EVIDENCE MAPS ---
    out_base_p = os.path.join(proj_tex_dir, 'salvo_basecolor_p2.png')
    out_norm_p = os.path.join(proj_tex_dir, 'salvo_normal_p2.png')
    out_mr_p = os.path.join(proj_tex_dir, 'salvo_mr_p2.png')
    out_reg_p = os.path.join(proj_tex_dir, 'salvo_region_id.png')

    Image.fromarray(restored_padded).save(out_base_p)
    Image.fromarray(norm_u8).save(out_norm_p)
    Image.fromarray(orm_padded).save(out_mr_p)
    Image.fromarray(reg2k).save(out_reg_p)

    # Save color-coded 14-region segmentation visualization + Before/After comparison sheet
    reg_vis = np.zeros((2048, 2048, 3), dtype=np.uint8)
    region_pixel_counts = {}
    for rid, cname in REGION_NAMES.items():
        m = (reg2k == rid)
        reg_vis[m] = REGION_COLORS[rid]
        if rid > 0:
            region_pixel_counts[cname] = int(np.sum(m))
    Image.fromarray(reg_vis).save(os.path.join(evidence_tex_dir, 'region_segmentation_14_classes.png'))

    # Save Before vs After Face UV Island zoom comparison
    ba = Image.new('RGB', (1600, 1200), (18, 18, 26))
    # Cluster 0 (right face/lips/chin) & Cluster 3 (left eye/brow/nose)
    c0_before = im_base4k.crop((3287, 1957, 3925, 2688)).resize((380, 540), Image.NEAREST)
    c0_after = Image.fromarray(restored_padded).crop((3287, 1957, 3925, 2688)).resize((380, 540), Image.NEAREST)
    c3_before = im_base4k.crop((42, 910, 371, 1160)).resize((380, 300), Image.NEAREST)
    c3_after = Image.fromarray(restored_padded).crop((42, 910, 371, 1160)).resize((380, 300), Image.NEAREST)
    ba.paste(c0_before, (20, 30))
    ba.paste(c0_after, (420, 30))
    ba.paste(Image.fromarray(reg_vis).resize((740, 740), Image.NEAREST), (830, 30))
    ba.paste(c3_before, (20, 620))
    ba.paste(c3_after, (420, 620))
    ba.paste(Image.fromarray(orm_padded).resize((360, 360), Image.BILINEAR), (830, 800))
    ba.save(os.path.join(evidence_tex_dir, 'textures_before_after_p2.png'))

    stats_path = os.path.join(evidence_tex_dir, 'region_segmentation_stats.json')
    # WS10: Channel Inspection Sheet, UV Wireframe Preview, Mipmap Chain & GPU Compression Metrics
    chan_sheet = Image.new('RGB', (1600, 800), (14, 14, 20))
    chan_sheet.paste(Image.fromarray(restored_padded).resize((380, 380), Image.BILINEAR), (15, 15))
    chan_sheet.paste(Image.fromarray(norm_u8).resize((380, 380), Image.BILINEAR), (410, 15))
    ao_vis = np.stack([orm_padded[:, :, 0]] * 3, axis=2)
    rough_vis = np.stack([orm_padded[:, :, 1]] * 3, axis=2)
    metal_vis = np.stack([orm_padded[:, :, 2]] * 3, axis=2)
    chan_sheet.paste(Image.fromarray(ao_vis).resize((380, 380), Image.BILINEAR), (805, 15))
    chan_sheet.paste(Image.fromarray(rough_vis).resize((380, 380), Image.BILINEAR), (1200, 15))
    chan_sheet.paste(Image.fromarray(metal_vis).resize((380, 380), Image.BILINEAR), (15, 405))
    chan_sheet.paste(Image.fromarray(reg_vis).resize((380, 380), Image.NEAREST), (410, 405))
    # Mipmap pyramid visualization (Mip 0..5 cropped on face cluster 0)
    mip_strip = Image.new('RGB', (775, 380), (20, 20, 28))
    mx_off = 10
    base_pil = Image.fromarray(restored_padded)
    for mip in range(6):
        m_res = max(4096 >> mip, 1)
        m_im = base_pil.resize((m_res, m_res), Image.BOX)
        x0, y0, x1, y1 = 3287 >> mip, 1957 >> mip, max((3925 >> mip), (3287 >> mip) + 1), max((2688 >> mip), (1957 >> mip) + 1)
        crop_m = m_im.crop((x0, y0, x1, y1)).resize((115, 340), Image.NEAREST)
        mip_strip.paste(crop_m, (mx_off, 20))
        mx_off += 125
    chan_sheet.paste(mip_strip, (805, 405))
    chan_sheet.save(os.path.join(evidence_tex_dir, 'ws10_channel_and_mipmap_inspection.png'))

    # Compute texel density & VRAM metrics (RGBA8 vs BC7/BC5 with full mip chain 4/3 factor)
    uv_area_sum = 0.0
    world_area_sum = 0.0
    for i0, i1, i2 in idx:
        e1, e2 = pos[i1] - pos[i0], pos[i2] - pos[i0]
        world_area_sum += 0.5 * float(np.linalg.norm(np.cross(e1, e2)))
        u1, u2 = uv[i1] - uv[i0], uv[i2] - uv[i0]
        uv_area_sum += 0.5 * abs(float(u1[0] * u2[1] - u1[1] * u2[0]))
    texels_per_meter = math.sqrt((uv_area_sum * 4096.0 * 4096.0) / max(world_area_sum, 1e-6))
    rgba_vram_mib = ((4096 * 4096 * 4 * 2) + (2048 * 2048 * 4)) * (4.0 / 3.0) / (1024.0 * 1024.0)
    bcn_vram_mib = ((4096 * 4096 * 1 * 2) + (2048 * 2048 * 1)) * (4.0 / 3.0) / (1024.0 * 1024.0)

    quality_metrics = {
        'region_pixel_counts_2k': region_pixel_counts,
        'uv_coverage_ratio': round(float(np.mean(valid2k)), 4),
        'world_surface_area_m2': round(world_area_sum, 4),
        'uv_area_normalized': round(uv_area_sum, 4),
        'mean_texel_density_px_per_meter_4k': round(texels_per_meter, 1),
        'mip_levels_4k': 13,
        'mip_levels_2k': 12,
        'uncompressed_rgba8_mipmapped_mib': round(rgba_vram_mib, 2),
        'gpu_compressed_bc7_bc5_mipmapped_mib': round(bcn_vram_mib, 2),
        'gutter_dilation_px_4k': 8,
    }
    with open(stats_path, 'w', encoding='utf-8') as f:
        json.dump(quality_metrics, f, indent=2)
    print("Saved P2 restored textures, WS10 inspection & 14-region segmentation:", json.dumps(quality_metrics, indent=2))

if __name__ == '__main__':
    glb = sys.argv[1]
    p_tex = sys.argv[2]
    e_tex = sys.argv[3]
    run_pipeline(glb, p_tex, e_tex)
