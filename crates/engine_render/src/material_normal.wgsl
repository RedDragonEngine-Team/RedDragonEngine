// BC5 returns zero for the missing blue channel. RGB normal maps store Z.
fn decode_material_normal(texel: vec3<f32>) -> vec3<f32> {
    let xy = texel.xy * 2.0 - vec2<f32>(1.0);
    let z = select(texel.z * 2.0 - 1.0, sqrt(max(1.0 - dot(xy, xy), 0.0)), texel.z < 0.05);
    return vec3<f32>(xy, z);
}

fn perturb_material_normal(
    normal: vec3<f32>,
    map_normal: vec3<f32>,
    dp1: vec3<f32>,
    dp2: vec3<f32>,
    duv1: vec2<f32>,
    duv2: vec2<f32>,
) -> vec3<f32> {
    let determinant = duv1.x * duv2.y - duv1.y * duv2.x;
    if determinant * determinant <= 1e-12 * dot(duv1, duv1) * dot(duv2, duv2) {
        return normal;
    }

    // Only the sign of the inverse determinant matters for the unit basis.
    // This works for screen derivatives and triangle edges, including mirrored UVs.
    let orientation = sign(determinant);
    let dpdu = (dp1 * duv2.y - dp2 * duv1.y) * orientation;
    let dpdv = (dp2 * duv1.x - dp1 * duv2.x) * orientation;
    let projected_tangent = dpdu - normal * dot(dpdu, normal);
    let tangent_len_sq = dot(projected_tangent, projected_tangent);
    if tangent_len_sq <= 1e-20 {
        return normal;
    }

    let tangent = projected_tangent * inverseSqrt(tangent_len_sq);
    let bitangent = cross(normal, tangent);
    let handedness = dot(bitangent, dpdv);
    if abs(handedness) <= 1e-10 {
        return normal;
    }

    let perturbed = normalize(
        tangent * map_normal.x
            + bitangent * (sign(handedness) * map_normal.y)
            + normal * max(map_normal.z, 0.1)
    );
    // Keep perturbed normal in the front hemisphere of the geometric normal so steep normal deltas never turn pitch black.
    if (dot(perturbed, normal) < 0.25) {
        return normalize(mix(normal, perturbed, 0.35));
    }
    return perturbed;
}
