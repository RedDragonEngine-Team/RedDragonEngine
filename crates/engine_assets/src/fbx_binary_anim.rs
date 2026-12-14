//! Native Pure-Rust Kaydara Binary FBX Skeleton & Animation Importer
//! (`engine_assets::fbx_binary_anim`).
//!
//! Imports "Without Skin" animation-only or skinned Binary FBX files directly in Rust (zero external
//! Blender dependency required!):
//! - Handles Binary FBX 7200/7300/7400 32-bit and 7500/7700 64-bit node records
//! - Supports zlib-compressed & raw typed property arrays (`f`, `d`, `l`, `i`, `b`)
//! - Extracts Model bone hierarchy, PreRotation, PostRotation, Lcl Translation/Rotation/Scaling
//! - Extracts AnimationStack, AnimationLayer, AnimationCurveNode (`T`/`R`/`S`), AnimationCurve (`KeyTime`/`KeyValueFloat`)
//! - Handles Mixamo/FBX centimeter-to-meter scaling (`UnitScaleFactor`), Euler XYZ intrinsic -> Quat,
//!   and automatic retargeting onto any target `Skeleton` (e.g. Remy / Zombie / UE5 / Custom).

use anyhow::{bail, Result};
use engine_animation::{AnimationClip, Bone, BoneTransform, Keyframe, Skeleton};
use flate2::read::ZlibDecoder;
use glam::{EulerRot, Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::io::Read;
use std::path::Path;

const FBX_TICKS_PER_SEC: f64 = 46_186_158_000.0;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FbxAnimationImportReport {
    pub fbx_version: u32,
    pub stack_name: String,
    pub bone_count: usize,
    pub animated_tracks: usize,
    /// Tracks successfully mapped onto the requested target skeleton (zero when no target is supplied).
    #[serde(default)]
    pub retargeted_tracks: usize,
    /// Counts all FBX Model node subtypes retained in the transform hierarchy.
    pub model_type_counts: BTreeMap<String, usize>,
    /// Model subtype counts for nodes with curve tracks, including static single-pose curves.
    pub keyed_model_type_counts: BTreeMap<String, usize>,
    /// Tracks with two or more key samples.
    pub tracks_with_multiple_samples: usize,
    /// Tracks with at least one measurable transform change between samples.
    pub tracks_with_transform_change: usize,
    /// Maximum source key time. Unlike `duration_s`, this is not clamped to a minimum clip length.
    pub source_duration_s: f32,
    /// Counts FBX Euler rotation orders on transform nodes (0–5 are the six Euler permutations).
    pub rotation_order_counts: BTreeMap<u32, usize>,
    /// Nodes using FBX SphericXYZ or an unknown rotation order, which currently fall back to XYZ.
    pub unsupported_rotation_order_nodes: usize,
    pub total_keyframes: usize,
    pub duration_s: f32,
    pub estimated_fps: f32,
    pub unit_scale_m: f32,
    pub has_root_motion: bool,
    pub raw_bytes: usize,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
enum FbxProp {
    I16(i16),
    Bool(bool),
    I32(i32),
    F32(f32),
    F64(f64),
    I64(i64),
    Str(String),
    Raw(Vec<u8>),
    F32Arr(Vec<f32>),
    F64Arr(Vec<f64>),
    I64Arr(Vec<i64>),
    I32Arr(Vec<i32>),
}

impl FbxProp {
    fn as_i64(&self) -> Option<i64> {
        match *self {
            Self::I64(v) => Some(v),
            Self::I32(v) => Some(v as i64),
            Self::I16(v) => Some(v as i64),
            _ => None,
        }
    }
    fn as_f64(&self) -> Option<f64> {
        match *self {
            Self::F64(v) => Some(v),
            Self::F32(v) => Some(v as f64),
            Self::I32(v) => Some(v as f64),
            Self::I64(v) => Some(v as f64),
            _ => None,
        }
    }
    fn as_str(&self) -> Option<&str> {
        if let Self::Str(s) = self {
            Some(s.as_str())
        } else {
            None
        }
    }
}

#[derive(Debug, Clone)]
struct FbxNode {
    name: String,
    props: Vec<FbxProp>,
    children: Vec<FbxNode>,
}

struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn read_u8(&mut self) -> Result<u8> {
        if self.pos >= self.data.len() {
            bail!("EOF reading u8");
        }
        let b = self.data[self.pos];
        self.pos += 1;
        Ok(b)
    }
    fn read_u16(&mut self) -> Result<u16> {
        if self.pos + 2 > self.data.len() {
            bail!("EOF reading u16");
        }
        let v = u16::from_le_bytes(self.data[self.pos..self.pos + 2].try_into()?);
        self.pos += 2;
        Ok(v)
    }
    fn read_u32(&mut self) -> Result<u32> {
        if self.pos + 4 > self.data.len() {
            bail!("EOF reading u32");
        }
        let v = u32::from_le_bytes(self.data[self.pos..self.pos + 4].try_into()?);
        self.pos += 4;
        Ok(v)
    }
    fn read_u64(&mut self) -> Result<u64> {
        if self.pos + 8 > self.data.len() {
            bail!("EOF reading u64");
        }
        let v = u64::from_le_bytes(self.data[self.pos..self.pos + 8].try_into()?);
        self.pos += 8;
        Ok(v)
    }
    fn read_bytes(&mut self, n: usize) -> Result<&'a [u8]> {
        if self.pos + n > self.data.len() {
            bail!("EOF reading {} bytes", n);
        }
        let s = &self.data[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }
}

fn read_array_bytes(c: &mut Cursor<'_>, elem_size: usize) -> Result<(usize, Vec<u8>)> {
    let arr_len = c.read_u32()? as usize;
    let encoding = c.read_u32()?;
    let comp_len = c.read_u32()? as usize;
    let raw = c.read_bytes(comp_len)?;
    if encoding == 0 {
        Ok((arr_len, raw.to_vec()))
    } else {
        let mut dec = ZlibDecoder::new(raw);
        let mut out = Vec::with_capacity(arr_len * elem_size);
        dec.read_to_end(&mut out)?;
        Ok((arr_len, out))
    }
}

fn read_prop(c: &mut Cursor<'_>) -> Result<FbxProp> {
    let tc = c.read_u8()?;
    Ok(match tc {
        b'Y' => FbxProp::I16(c.read_u16()? as i16),
        b'C' => FbxProp::Bool(c.read_u8()? != 0),
        b'I' => FbxProp::I32(c.read_u32()? as i32),
        b'F' => FbxProp::F32(f32::from_le_bytes(c.read_bytes(4)?.try_into()?)),
        b'D' => FbxProp::F64(f64::from_le_bytes(c.read_bytes(8)?.try_into()?)),
        b'L' => FbxProp::I64(c.read_u64()? as i64),
        b'S' => {
            let len = c.read_u32()? as usize;
            let s = String::from_utf8_lossy(c.read_bytes(len)?).to_string();
            FbxProp::Str(s)
        }
        b'R' => {
            let len = c.read_u32()? as usize;
            FbxProp::Raw(c.read_bytes(len)?.to_vec())
        }
        b'f' => {
            let (n, b) = read_array_bytes(c, 4)?;
            let mut v = Vec::with_capacity(n);
            for ch in b.chunks_exact(4) {
                v.push(f32::from_le_bytes(ch.try_into()?));
            }
            FbxProp::F32Arr(v)
        }
        b'd' => {
            let (n, b) = read_array_bytes(c, 8)?;
            let mut v = Vec::with_capacity(n);
            for ch in b.chunks_exact(8) {
                v.push(f64::from_le_bytes(ch.try_into()?));
            }
            FbxProp::F64Arr(v)
        }
        b'l' => {
            let (n, b) = read_array_bytes(c, 8)?;
            let mut v = Vec::with_capacity(n);
            for ch in b.chunks_exact(8) {
                v.push(i64::from_le_bytes(ch.try_into()?));
            }
            FbxProp::I64Arr(v)
        }
        b'i' => {
            let (n, b) = read_array_bytes(c, 4)?;
            let mut v = Vec::with_capacity(n);
            for ch in b.chunks_exact(4) {
                v.push(i32::from_le_bytes(ch.try_into()?));
            }
            FbxProp::I32Arr(v)
        }
        b'b' => {
            let (_, b) = read_array_bytes(c, 1)?;
            FbxProp::Raw(b)
        }
        other => bail!("Unknown FBX property type byte: 0x{:02x}", other),
    })
}

fn read_node(c: &mut Cursor<'_>, is_64: bool) -> Result<Option<FbxNode>> {
    let (end_off, num_props, prop_list_len) = if is_64 {
        (
            c.read_u64()? as usize,
            c.read_u64()? as usize,
            c.read_u64()? as usize,
        )
    } else {
        (
            c.read_u32()? as usize,
            c.read_u32()? as usize,
            c.read_u32()? as usize,
        )
    };
    let name_len = c.read_u8()? as usize;
    if end_off == 0 {
        return Ok(None);
    }
    let name = String::from_utf8_lossy(c.read_bytes(name_len)?).to_string();
    let props_end = c.pos + prop_list_len;
    let mut props = Vec::with_capacity(num_props);
    for _ in 0..num_props {
        props.push(read_prop(c)?);
    }
    c.pos = props_end;

    let mut children = Vec::new();
    let sentinel = if is_64 { 25usize } else { 13usize };
    while c.pos + sentinel <= end_off {
        if let Some(ch) = read_node(c, is_64)? {
            children.push(ch);
        } else {
            break;
        }
    }
    c.pos = end_off;
    Ok(Some(FbxNode {
        name,
        props,
        children,
    }))
}

fn fbx_euler_deg_to_quat(deg: [f32; 3], rotation_order: u32) -> Quat {
    let [x, y, z] = deg.map(f32::to_radians);
    // FBX's intrinsic order is equivalent to the reversed extrinsic order. glam's
    // EulerRot sequence is supplied with angles in that reversed axis order.
    match rotation_order {
        0 => Quat::from_euler(EulerRot::ZYX, z, y, x), // FBX XYZ
        1 => Quat::from_euler(EulerRot::YZX, y, z, x), // FBX XZY
        2 => Quat::from_euler(EulerRot::XZY, x, z, y), // FBX YZX
        3 => Quat::from_euler(EulerRot::ZXY, z, x, y), // FBX YXZ
        4 => Quat::from_euler(EulerRot::YXZ, y, x, z), // FBX ZXY
        5 => Quat::from_euler(EulerRot::XYZ, x, y, z), // FBX ZYX
        _ => Quat::from_euler(EulerRot::ZYX, z, y, x), // SphericXYZ/unknown fallback
    }
}

fn transform_changes(a: BoneTransform, b: BoneTransform) -> bool {
    a.translation.distance_squared(b.translation) > 1e-8
        || a.scale.distance_squared(b.scale) > 1e-8
        || a.rotation.normalize().dot(b.rotation.normalize()).abs() < 0.99999
}

fn clean_fbx_obj_name(raw: &str) -> String {
    raw.split('\0').next().unwrap_or(raw).trim().to_string()
}

/// Normalizes a bone name across Mixamo (`mixamorig:Hips`, `mixamorig1:Hips`), glTF, and UE conventions.
pub fn normalize_bone_name(name: &str) -> String {
    let s = name.split(':').last().unwrap_or(name);
    s.trim().to_lowercase()
}

#[derive(Debug, Default)]
struct FbxBoneInfo {
    #[allow(dead_code)]
    id: i64,
    name: String,
    model_type: String,
    rotation_order: u32,
    lcl_t: [f32; 3],
    lcl_r: [f32; 3],
    lcl_s: [f32; 3],
    pre_r: [f32; 3],
    post_r: [f32; 3],
}

#[derive(Debug, Default)]
struct FbxCurveData {
    times_s: Vec<f32>,
    values: Vec<f32>,
}

#[derive(Debug, Default)]
struct FbxCurveNodeInfo {
    #[allow(dead_code)]
    kind: String, // "T", "R", "S"
    default_xyz: [f32; 3],
}

/// Imports a Binary FBX (32-bit v7200/v7300/v7400 or 64-bit v7500/v7700) skeleton + animation clip, optionally retargeting
/// directly onto `target_skel` (preserving target bone offsets & scaling Hips translation).
pub fn import_binary_fbx_animation(
    path: &Path,
    clip_name_override: Option<&str>,
    target_skel: Option<&Skeleton>,
) -> Result<(Skeleton, AnimationClip, FbxAnimationImportReport)> {
    let bytes = std::fs::read(path)?;
    if bytes.len() < 27 || !bytes.starts_with(b"Kaydara FBX Binary") {
        bail!("Not a Kaydara Binary FBX file: {}", path.display());
    }
    let version = u32::from_le_bytes(bytes[23..27].try_into()?);
    let is_64 = version >= 7500;
    let mut cursor = Cursor {
        data: &bytes,
        pos: 27,
    };

    let mut roots = Vec::new();
    while cursor.pos + 16 < bytes.len() {
        match read_node(&mut cursor, is_64)? {
            Some(n) => roots.push(n),
            None => break,
        }
    }

    // 1. GlobalSettings UnitScaleFactor (FBX default = 1.0 cm -> 0.01 m)
    let mut unit_scale = 0.01_f32;
    for r in &roots {
        if r.name == "GlobalSettings" {
            for ch in &r.children {
                if ch.name == "Properties70" {
                    for p in &ch.children {
                        if p.props.first().and_then(|x| x.as_str()) == Some("UnitScaleFactor") {
                            if let Some(u) = p.props.get(4).and_then(|x| x.as_f64()) {
                                unit_scale = (u as f32) * 0.01;
                            }
                        }
                    }
                }
            }
        }
    }

    // 2. Parse Objects (Model, AnimationStack, AnimationCurveNode, AnimationCurve)
    let mut bones_by_id: HashMap<i64, FbxBoneInfo> = HashMap::new();
    let mut bone_order: Vec<i64> = Vec::new();
    let mut curves: HashMap<i64, FbxCurveData> = HashMap::new();
    let mut curve_nodes: HashMap<i64, FbxCurveNodeInfo> = HashMap::new();
    let mut stack_name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("FBX_Clip")
        .to_string();

    for r in &roots {
        if r.name != "Objects" {
            continue;
        }
        for obj in &r.children {
            let oid = obj.props.first().and_then(|p| p.as_i64()).unwrap_or(0);
            match obj.name.as_str() {
                "AnimationStack" => {
                    if let Some(s) = obj.props.get(1).and_then(|p| p.as_str()) {
                        let cl = clean_fbx_obj_name(s);
                        if !cl.is_empty() {
                            stack_name = cl;
                        }
                    }
                }
                "Model" => {
                    let raw_name = obj.props.get(1).and_then(|p| p.as_str()).unwrap_or("");
                    let bname = clean_fbx_obj_name(raw_name);
                    let model_type = obj
                        .props
                        .get(2)
                        .and_then(|p| p.as_str())
                        .unwrap_or("Unknown")
                        .to_string();
                    let mut info = FbxBoneInfo {
                        id: oid,
                        name: bname,
                        model_type,
                        lcl_s: [1.0, 1.0, 1.0],
                        ..Default::default()
                    };
                    for ch in &obj.children {
                        if ch.name == "Properties70" {
                            for p in &ch.children {
                                let pname = p.props.first().and_then(|x| x.as_str()).unwrap_or("");
                                let xyz = [
                                    p.props.get(4).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
                                    p.props.get(5).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
                                    p.props.get(6).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32,
                                ];
                                match pname {
                                    "Lcl Translation" => info.lcl_t = xyz,
                                    "Lcl Rotation" => info.lcl_r = xyz,
                                    "Lcl Scaling" => info.lcl_s = xyz,
                                    "PreRotation" => info.pre_r = xyz,
                                    "PostRotation" => info.post_r = xyz,
                                    "RotationOrder" => {
                                        info.rotation_order = p
                                            .props
                                            .get(4)
                                            .and_then(|v| v.as_f64())
                                            .unwrap_or(0.0)
                                            .round()
                                            .clamp(0.0, u32::MAX as f64)
                                            as u32;
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }
                    bones_by_id.insert(oid, info);
                    bone_order.push(oid);
                }
                "AnimationCurveNode" => {
                    let cname =
                        clean_fbx_obj_name(obj.props.get(1).and_then(|p| p.as_str()).unwrap_or(""));
                    let mut cinfo = FbxCurveNodeInfo {
                        kind: cname,
                        default_xyz: [0.0; 3],
                    };
                    for ch in &obj.children {
                        if ch.name == "Properties70" {
                            for p in &ch.children {
                                let pname = p.props.first().and_then(|x| x.as_str()).unwrap_or("");
                                let v =
                                    p.props.get(4).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
                                match pname {
                                    "d|X" => cinfo.default_xyz[0] = v,
                                    "d|Y" => cinfo.default_xyz[1] = v,
                                    "d|Z" => cinfo.default_xyz[2] = v,
                                    _ => {}
                                }
                            }
                        }
                    }
                    curve_nodes.insert(oid, cinfo);
                }
                "AnimationCurve" => {
                    let mut times_s = Vec::new();
                    let mut values = Vec::new();
                    for ch in &obj.children {
                        match ch.name.as_str() {
                            "KeyTime" => {
                                if let Some(FbxProp::I64Arr(arr)) = ch.props.first() {
                                    times_s = arr
                                        .iter()
                                        .map(|&t| (t as f64 / FBX_TICKS_PER_SEC) as f32)
                                        .collect();
                                }
                            }
                            "KeyValueFloat" => {
                                if let Some(FbxProp::F32Arr(arr)) = ch.props.first() {
                                    values = arr.clone();
                                }
                            }
                            _ => {}
                        }
                    }
                    curves.insert(oid, FbxCurveData { times_s, values });
                }
                _ => {}
            }
        }
    }

    // 3. Parse Connections (`OO` for bone hierarchy, `OP` for Curve -> CurveNode -> Model)
    let mut parent_of: HashMap<i64, i64> = HashMap::new();
    // (bone_id, prop_name) -> curve_node_id
    let mut bone_prop_to_cnode: HashMap<(i64, String), i64> = HashMap::new();
    // curve_node_id -> [curve_x, curve_y, curve_z]
    let mut cnode_axes: HashMap<i64, [Option<i64>; 3]> = HashMap::new();

    for r in &roots {
        if r.name != "Connections" {
            continue;
        }
        for conn in &r.children {
            let kind = conn.props.first().and_then(|p| p.as_str()).unwrap_or("");
            let src = conn.props.get(1).and_then(|p| p.as_i64()).unwrap_or(0);
            let dst = conn.props.get(2).and_then(|p| p.as_i64()).unwrap_or(0);
            let prop = conn.props.get(3).and_then(|p| p.as_str()).unwrap_or("");
            if kind == "OO" {
                if bones_by_id.contains_key(&src) && bones_by_id.contains_key(&dst) {
                    parent_of.insert(src, dst);
                }
            } else if kind == "OP" {
                if curve_nodes.contains_key(&src) && bones_by_id.contains_key(&dst) {
                    bone_prop_to_cnode.insert((dst, prop.to_string()), src);
                } else if curves.contains_key(&src) && curve_nodes.contains_key(&dst) {
                    let entry = cnode_axes.entry(dst).or_insert([None, None, None]);
                    match prop {
                        "d|X" => entry[0] = Some(src),
                        "d|Y" => entry[1] = Some(src),
                        "d|Z" => entry[2] = Some(src),
                        _ => {}
                    }
                }
            }
        }
    }

    // 4. Build source Skeleton
    let mut id_to_idx: HashMap<i64, usize> = HashMap::new();
    for (i, &bid) in bone_order.iter().enumerate() {
        id_to_idx.insert(bid, i);
    }
    let mut skel_bones = Vec::with_capacity(bone_order.len());
    for &bid in &bone_order {
        let b = &bones_by_id[&bid];
        let parent = parent_of
            .get(&bid)
            .and_then(|pid| id_to_idx.get(pid).copied());
        let q_pre = fbx_euler_deg_to_quat(b.pre_r, b.rotation_order);
        let q_lcl = fbx_euler_deg_to_quat(b.lcl_r, b.rotation_order);
        let q_post = fbx_euler_deg_to_quat(b.post_r, b.rotation_order);
        skel_bones.push(Bone {
            name: b.name.clone(),
            parent,
            local_bind_pose: BoneTransform {
                translation: Vec3::from_array(b.lcl_t) * unit_scale,
                rotation: (q_pre * q_lcl * q_post).normalize(),
                scale: Vec3::from_array(b.lcl_s),
            },
            inverse_bind_matrix: glam::Mat4::IDENTITY,
        });
    }
    let src_skel = Skeleton {
        name: stack_name.clone(),
        bones: skel_bones,
        root_transform: glam::Mat4::IDENTITY,
    };

    // 5. Build AnimationClip tracks in source-skeleton index space.
    let mut tracks: HashMap<usize, Vec<Keyframe>> = HashMap::new();
    let mut max_time = 0.0_f32;
    let mut total_kfs = 0usize;
    let mut has_root_motion = false;

    let sample_curve = |cid: Option<i64>, t: f32, fallback: f32| -> f32 {
        let Some(id) = cid else {
            return fallback;
        };
        let Some(c) = curves.get(&id) else {
            return fallback;
        };
        if c.times_s.is_empty() || c.values.is_empty() {
            return fallback;
        }
        if t <= c.times_s[0] {
            return c.values[0];
        }
        let last = c.times_s.len() - 1;
        if t >= c.times_s[last] {
            return c.values[last];
        }
        let idx = c.times_s.partition_point(|&x| x < t).saturating_sub(1);
        let t0 = c.times_s[idx];
        let t1 = c.times_s[idx + 1];
        let v0 = c.values[idx];
        let v1 = c.values[idx + 1];
        let alpha = ((t - t0) / (t1 - t0).max(1e-6)).clamp(0.0, 1.0);
        v0 + (v1 - v0) * alpha
    };

    // Unwrap +/-360 deg boundary jumps on a scalar angle curve before converting Euler triples to Quat.
    let sample_unwrapped_deg = |cid: Option<i64>, t: f32, fallback: f32| -> f32 {
        let Some(id) = cid else {
            return fallback;
        };
        let Some(c) = curves.get(&id) else {
            return fallback;
        };
        if c.times_s.is_empty() || c.values.is_empty() {
            return fallback;
        }
        if t <= c.times_s[0] {
            return c.values[0];
        }
        let last = c.times_s.len() - 1;
        if t >= c.times_s[last] {
            return c.values[last];
        }
        let idx = c.times_s.partition_point(|&x| x < t).saturating_sub(1);
        let t0 = c.times_s[idx];
        let t1 = c.times_s[idx + 1];
        let v0 = c.values[idx];
        let mut v1 = c.values[idx + 1];
        let diff = v1 - v0;
        if diff > 180.0 {
            v1 -= 360.0 * ((diff + 180.0) / 360.0).floor();
        } else if diff < -180.0 {
            v1 += 360.0 * ((-diff + 180.0) / 360.0).floor();
        }
        let alpha = ((t - t0) / (t1 - t0).max(1e-6)).clamp(0.0, 1.0);
        v0 + (v1 - v0) * alpha
    };

    for (src_idx, &bid) in bone_order.iter().enumerate() {
        let b = &bones_by_id[&bid];
        let t_cn = bone_prop_to_cnode
            .get(&(bid, "Lcl Translation".into()))
            .copied();
        let r_cn = bone_prop_to_cnode
            .get(&(bid, "Lcl Rotation".into()))
            .copied();
        let s_cn = bone_prop_to_cnode
            .get(&(bid, "Lcl Scaling".into()))
            .copied();
        if t_cn.is_none() && r_cn.is_none() && s_cn.is_none() {
            continue;
        }

        // Gather sorted unique keyframe timestamps across T/R/S axes
        let mut ts: Vec<f32> = Vec::new();
        for cn in [t_cn, r_cn, s_cn].into_iter().flatten() {
            if let Some(axes) = cnode_axes.get(&cn) {
                for cid in axes.iter().flatten() {
                    if let Some(c) = curves.get(cid) {
                        ts.extend_from_slice(&c.times_s);
                    }
                }
            }
        }
        if ts.is_empty() {
            continue;
        }
        ts.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        ts.dedup_by(|a, b| (*a - *b).abs() < 1e-4);

        let dst_idx = src_idx;

        let is_hips = normalize_bone_name(&b.name).contains("hips")
            || normalize_bone_name(&b.name).contains("pelvis");
        let q_pre = fbx_euler_deg_to_quat(b.pre_r, b.rotation_order);
        let q_post = fbx_euler_deg_to_quat(b.post_r, b.rotation_order);

        let t_axes = t_cn
            .and_then(|id| cnode_axes.get(&id).copied())
            .unwrap_or([None, None, None]);
        let r_axes = r_cn
            .and_then(|id| cnode_axes.get(&id).copied())
            .unwrap_or([None, None, None]);
        let s_axes = s_cn
            .and_then(|id| cnode_axes.get(&id).copied())
            .unwrap_or([None, None, None]);

        // Convert all rotation keyframes to hemisphere-continuous Quats FIRST so Euler +/-180 deg
        // gimbal flips (e.g. Hook Punch.fbx, uppercut_right.fbx) interpolate via shortest-arc slerp.
        let mut r_quats: Vec<(f32, Quat)> = Vec::new();
        {
            let mut r_ts: Vec<f32> = Vec::new();
            for cid in r_axes.iter().flatten() {
                if let Some(c) = curves.get(cid) {
                    r_ts.extend_from_slice(&c.times_s);
                }
            }
            if r_ts.is_empty() {
                let q0 = (q_pre * fbx_euler_deg_to_quat(b.lcl_r, b.rotation_order) * q_post)
                    .normalize();
                r_quats.push((0.0, q0));
            } else {
                r_ts.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                r_ts.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
                let mut prev_q: Option<Quat> = None;
                for &rt in &r_ts {
                    let raw_r_deg = [
                        sample_unwrapped_deg(r_axes[0], rt, b.lcl_r[0]),
                        sample_unwrapped_deg(r_axes[1], rt, b.lcl_r[1]),
                        sample_unwrapped_deg(r_axes[2], rt, b.lcl_r[2]),
                    ];
                    let mut q = (q_pre
                        * fbx_euler_deg_to_quat(raw_r_deg, b.rotation_order)
                        * q_post)
                        .normalize();
                    if let Some(pq) = prev_q {
                        if q.dot(pq) < 0.0 {
                            q = -q;
                        }
                    }
                    prev_q = Some(q);
                    r_quats.push((rt, q));
                }
            }
        }
        let sample_rot_quat = |t: f32| -> Quat {
            if r_quats.is_empty() {
                return Quat::IDENTITY;
            }
            if t <= r_quats[0].0 {
                return r_quats[0].1;
            }
            let last = r_quats.len() - 1;
            if t >= r_quats[last].0 {
                return r_quats[last].1;
            }
            let idx = r_quats.partition_point(|&(rt, _)| rt < t).saturating_sub(1);
            let (t0, q0) = r_quats[idx];
            let (t1, mut q1) = r_quats[idx + 1];
            if q0.dot(q1) < 0.0 {
                q1 = -q1;
            }
            let alpha = ((t - t0) / (t1 - t0).max(1e-6)).clamp(0.0, 1.0);
            q0.slerp(q1, alpha).normalize()
        };

        let mut kfs = Vec::with_capacity(ts.len());
        let mut first_xz: Option<[f32; 2]> = None;
        for &t in &ts {
            if t > max_time {
                max_time = t;
            }
            let raw_t = Vec3::new(
                sample_curve(t_axes[0], t, b.lcl_t[0]),
                sample_curve(t_axes[1], t, b.lcl_t[1]),
                sample_curve(t_axes[2], t, b.lcl_t[2]),
            ) * unit_scale;
            let raw_s = Vec3::new(
                sample_curve(s_axes[0], t, b.lcl_s[0]),
                sample_curve(s_axes[1], t, b.lcl_s[1]),
                sample_curve(s_axes[2], t, b.lcl_s[2]),
            );
            let q = sample_rot_quat(t);
            let final_t = raw_t;
            if is_hips {
                if let Some(f) = first_xz {
                    if (final_t.x - f[0]).hypot(final_t.z - f[1]) > 0.15 {
                        has_root_motion = true;
                    }
                } else {
                    first_xz = Some([final_t.x, final_t.z]);
                }
            }
            kfs.push(Keyframe {
                time: t,
                transform: BoneTransform {
                    translation: final_t,
                    rotation: q,
                    scale: raw_s,
                },
            });
        }
        total_kfs += kfs.len();
        tracks.insert(dst_idx, kfs);
    }

    let est_fps = if max_time > 0.05 && !tracks.is_empty() {
        let max_kfs = tracks.values().map(|v| v.len()).max().unwrap_or(1) as f32;
        (max_kfs - 1.0) / max_time
    } else {
        60.0
    };
    let final_name = clip_name_override.unwrap_or(&stack_name).to_string();
    let clip = AnimationClip {
        name: final_name,
        duration: max_time.max(0.1),
        looping: true,
        tracks,
        notifies: Vec::new(),
    };
    let mut report = FbxAnimationImportReport {
        fbx_version: version,
        stack_name,
        bone_count: src_skel.bones.len(),
        animated_tracks: clip.tracks.len(),
        retargeted_tracks: 0,
        model_type_counts: bones_by_id
            .values()
            .fold(BTreeMap::new(), |mut counts, bone| {
                *counts.entry(bone.model_type.clone()).or_insert(0) += 1;
                counts
            }),
        keyed_model_type_counts: clip.tracks.keys().fold(
            BTreeMap::new(),
            |mut counts, &bone_index| {
                if let Some(bone_id) = bone_order.get(bone_index) {
                    if let Some(bone) = bones_by_id.get(bone_id) {
                        *counts.entry(bone.model_type.clone()).or_insert(0) += 1;
                    }
                }
                counts
            },
        ),
        tracks_with_multiple_samples: clip.tracks.values().filter(|keys| keys.len() > 1).count(),
        tracks_with_transform_change: clip
            .tracks
            .values()
            .filter(|keys| {
                keys.windows(2)
                    .any(|pair| transform_changes(pair[0].transform, pair[1].transform))
            })
            .count(),
        source_duration_s: max_time,
        rotation_order_counts: bones_by_id
            .values()
            .fold(BTreeMap::new(), |mut counts, bone| {
                *counts.entry(bone.rotation_order).or_insert(0) += 1;
                counts
            }),
        unsupported_rotation_order_nodes: bones_by_id
            .values()
            .filter(|bone| bone.rotation_order > 5)
            .count(),
        total_keyframes: total_kfs,
        duration_s: clip.duration,
        estimated_fps: est_fps,
        unit_scale_m: unit_scale,
        has_root_motion,
        raw_bytes: bytes.len(),
    };
    if let Some(target) = target_skel {
        let profile = engine_animation::retarget::RetargetProfile::build_auto(&src_skel, target);
        let retargeted =
            engine_animation::retarget::retarget_clip(&clip, &src_skel, target, &profile);
        report.retargeted_tracks = retargeted.tracks.len();
        Ok((target.clone(), retargeted, report))
    } else {
        Ok((src_skel, clip, report))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transform_change_detection_rejects_static_samples_and_accepts_motion() {
        let pose = BoneTransform::default();
        assert!(!transform_changes(pose, pose));
        assert!(!transform_changes(
            pose,
            BoneTransform {
                translation: Vec3::new(1e-5, 0.0, 0.0),
                ..pose
            }
        ));
        assert!(transform_changes(
            pose,
            BoneTransform {
                translation: Vec3::new(0.01, 0.0, 0.0),
                ..pose
            }
        ));
        assert!(transform_changes(
            pose,
            BoneTransform {
                rotation: Quat::from_rotation_y(0.01),
                ..pose
            }
        ));
    }

    #[test]
    fn fbx_euler_rotation_orders_match_their_intrinsic_axis_sequences() {
        let angles = [23.0, 41.0, -17.0];
        let [x, y, z] = angles.map(f32::to_radians);
        let qx = Quat::from_rotation_x(x);
        let qy = Quat::from_rotation_y(y);
        let qz = Quat::from_rotation_z(z);
        let expected = [
            qz * qy * qx, // XYZ
            qy * qz * qx, // XZY
            qx * qz * qy, // YZX
            qz * qx * qy, // YXZ
            qy * qx * qz, // ZXY
            qx * qy * qz, // ZYX
        ];
        for (order, expected) in expected.into_iter().enumerate() {
            let actual = fbx_euler_deg_to_quat(angles, order as u32);
            assert!(
                actual.dot(expected).abs() > 0.99999,
                "FBX Euler order {order} produced {actual:?}, expected {expected:?}"
            );
        }
        assert_eq!(
            fbx_euler_deg_to_quat(angles, 6),
            fbx_euler_deg_to_quat(angles, 0),
            "SphericXYZ currently uses the documented XYZ fallback"
        );
    }

    #[test]
    fn selected_binary_fbx_model_types_match_hierarchy_and_animation_tracks() {
        let Ok(path) = std::env::var("RED_DRAGON_M36_FBX_FIXTURE") else {
            return;
        };
        let (skeleton, clip, report) =
            import_binary_fbx_animation(Path::new(&path), None, None).unwrap();
        assert_eq!(
            report.model_type_counts.values().sum::<usize>(),
            skeleton.bones.len()
        );
        assert_eq!(
            report.keyed_model_type_counts.values().sum::<usize>(),
            clip.tracks.len()
        );
        assert_eq!(
            report.rotation_order_counts.values().sum::<usize>(),
            skeleton.bones.len()
        );
        println!(
            "FBX model types: all={:?}; keyed={:?}; rotation orders={:?}; unsupported rotation order nodes={}; multi-sample tracks={}; moving tracks={}; source span={:.3}s",
            report.model_type_counts,
            report.keyed_model_type_counts,
            report.rotation_order_counts,
            report.unsupported_rotation_order_nodes,
            report.tracks_with_multiple_samples,
            report.tracks_with_transform_change,
            report.source_duration_s
        );
    }

    #[test]
    fn selected_binary_fbx_clip_samples_through_runtime_pose_and_skinning() {
        let Ok(path) = std::env::var("RED_DRAGON_M36_FBX_FIXTURE") else {
            return;
        };
        let path = Path::new(&path);
        let source_hash = blake3::hash(&std::fs::read(path).expect("read FBX fixture"));
        let (skeleton, clip, report) = import_binary_fbx_animation(path, None, None).unwrap();
        assert!(report.tracks_with_transform_change > 0);

        let mut pose = Vec::new();
        let mut first_pose: Option<Vec<BoneTransform>> = None;
        let mut max_pose_delta = 0.0_f32;
        let mut max_skin_matrix_translation = 0.0_f32;
        for sample in 0..=8 {
            let time = clip.duration * sample as f32 / 8.0;
            clip.sample_pose_into(time, &skeleton, &mut pose);
            assert_eq!(pose.len(), skeleton.bones.len());
            assert!(
                pose.iter().all(|bone| {
                    bone.translation.is_finite()
                        && bone.rotation.is_finite()
                        && bone.scale.is_finite()
                }),
                "non-finite runtime pose at {time:.3}s"
            );

            if let Some(first) = &first_pose {
                for (a, b) in first.iter().zip(&pose) {
                    max_pose_delta = max_pose_delta.max(
                        a.translation.distance(b.translation)
                            + a.rotation.angle_between(b.rotation)
                            + a.scale.distance(b.scale),
                    );
                }
            } else {
                first_pose = Some(pose.clone());
            }

            let matrices = skeleton.compute_skin_matrices(&pose);
            assert!(
                matrices
                    .iter()
                    .all(|matrix| { matrix.to_cols_array().iter().all(|value| value.is_finite()) }),
                "non-finite skin matrix at {time:.3}s"
            );
            max_skin_matrix_translation = max_skin_matrix_translation.max(
                matrices
                    .iter()
                    .map(|matrix| matrix.w_axis.truncate().length())
                    .fold(0.0_f32, f32::max),
            );
        }
        assert!(
            max_pose_delta > 1e-3,
            "clip sampling produced no pose change"
        );
        assert!(max_skin_matrix_translation.is_finite());
        assert_eq!(
            blake3::hash(&std::fs::read(path).expect("reread FBX fixture")),
            source_hash,
            "runtime sampling modified the source FBX"
        );
        println!(
            "FBX runtime playback fixture: {} bones, {} tracks, {:.3}s; 9 samples, max pose delta={max_pose_delta:.5}, max skin-matrix translation={max_skin_matrix_translation:.5}m, source hash preserved",
            skeleton.bones.len(),
            clip.tracks.len(),
            clip.duration
        );
    }

    #[test]
    fn test_import_real_mixamo_7700_fbx_animations_if_present() {
        let projects_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("projects");
        let Ok(projects) = std::fs::read_dir(&projects_root) else {
            return;
        };
        for proj_entry in projects.flatten() {
            let anim_dir = proj_entry.path().join("Content/Animations/Mixamo");
            let Ok(files) = std::fs::read_dir(&anim_dir) else {
                continue;
            };
            for file_entry in files.flatten() {
                let p = file_entry.path();
                if p.extension().and_then(|e| e.to_str()) != Some("fbx") {
                    continue;
                }
                let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("Clip");
                let (skel, clip, rep) = import_binary_fbx_animation(&p, Some(stem), None).unwrap();
                assert_eq!(rep.fbx_version, 7700);
                assert!(skel.bones.len() >= 50, "{:?} bones={}", p, skel.bones.len());
                assert!(
                    clip.tracks.len() >= 20,
                    "{:?} tracks={}",
                    p,
                    clip.tracks.len()
                );
                assert!(rep.duration_s > 0.2);
            }
        }
    }

    #[test]
    fn test_shared_engine_mixamo_library_imports_and_retargets() {
        let engine_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap();
        let lib_dir = engine_root.join("assets/animations/mixamo");
        if !lib_dir.is_dir() {
            return;
        }
        let remy_glb = engine_root.join("assets/characters/remy/Remy.glb");
        let target_skel = remy_glb
            .is_file()
            .then(|| crate::import_gltf(&remy_glb).ok())
            .flatten()
            .and_then(|b| b.skeletons.into_iter().next());

        let entries = crate::player_clips::list_engine_mixamo_library(None);
        assert!(
            entries.len() >= 39,
            "Expected >= 39 shared Mixamo library FBX clips, found {}",
            entries.len()
        );
        let mut catalog_json = Vec::with_capacity(entries.len());
        for entry in &entries {
            let p = lib_dir.join(&entry.file_name);
            let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("Clip");
            let (src_skel, raw_clip, rep) =
                import_binary_fbx_animation(&p, Some(stem), None).expect("import shared FBX");
            let expected_version = if entry.file_name.starts_with("Local_Salvo_") {
                7400
            } else {
                7700
            };
            assert_eq!(rep.fbx_version, expected_version, "Unexpected FBX version for {:?}", p);
            assert!(
                raw_clip.duration > 0.2 && !raw_clip.tracks.is_empty(),
                "{:?} invalid duration/tracks",
                p
            );
            let retargeted_tracks = if let Some(ref skel) = target_skel {
                let (_, rclip, rrep) =
                    import_binary_fbx_animation(&p, Some(stem), Some(skel)).expect("retarget FBX");
                assert!(
                    rrep.retargeted_tracks >= 18 && !rclip.tracks.is_empty(),
                    "{:?} retargeted only {} tracks",
                    p,
                    rrep.retargeted_tracks
                );
                rrep.retargeted_tracks
            } else {
                raw_clip.tracks.len()
            };
            catalog_json.push(serde_json::json!({
                "file_name": entry.file_name,
                "relative_ref": entry.relative_ref,
                "category": entry.category,
                "suggested_tag": entry.suggested_tag,
                "looping": entry.looping,
                "size_bytes": entry.size_bytes,
                "fbx_version": rep.fbx_version,
                "source_bones": src_skel.bones.len(),
                "source_tracks": raw_clip.tracks.len(),
                "retargeted_24bone_tracks": retargeted_tracks,
                "duration_s": (raw_clip.duration * 1000.0).round() / 1000.0,
            }));
        }
        let catalog_payload = serde_json::json!({
            "library": "RedDragonEngine Shared Mixamo Animation Library",
            "path": "assets/animations/mixamo",
            "total_clips": catalog_json.len(),
            "clips": catalog_json,
        });
        // A regression run must never overwrite the shared library or prior evidence.
        assert_eq!(catalog_payload["clips"].as_array().unwrap().len(), entries.len());

    }
}
