use engine_render::vulkan_renderer::VulkanRenderer;
use glam::Vec3;
use std::path::PathBuf;

fn discover_characters_dir() -> anyhow::Result<PathBuf> {
    if let Some(arg) = std::env::args().nth(1) {
        let p = PathBuf::from(arg);
        if p.join("Content/Characters").is_dir() {
            return Ok(p.join("Content/Characters"));
        }
        return Ok(p);
    }
    if let Ok(entries) = std::fs::read_dir("projects") {
        let mut dirs: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path().join("Content/Characters"))
            .filter(|p| p.is_dir())
            .collect();
        dirs.sort();
        if let Some(first) = dirs.into_iter().next() {
            return Ok(first);
        }
    }
    anyhow::bail!("No project Content/Characters directory found; pass path as CLI arg")
}

fn main() -> anyhow::Result<()> {
    let mut r = VulkanRenderer::new_headless(640, 360)?;
    println!("GPU {}", r.gpu_name);
    let chars_dir = discover_characters_dir()?;
    let anim_files = [
        "assets/animations/mixamo/Standard Walk.fbx",
        "assets/animations/mixamo/Jump.fbx",
    ];
    let mut subdirs: Vec<PathBuf> = std::fs::read_dir(&chars_dir)?
        .flatten()
        .map(|d| d.path())
        .filter(|p| p.is_dir())
        .collect();
    subdirs.sort();
    for dir in subdirs {
        let mut glbs: Vec<PathBuf> = std::fs::read_dir(&dir)?
            .flatten()
            .map(|f| f.path())
            .filter(|p| p.extension().is_some_and(|x| x == "glb"))
            .collect();
        glbs.sort();
        for f in glbs {
            let b = engine_assets::import_gltf(&f)?;
            let s = &b.skeletons[0];
            let mut pose = vec![];
            let mut worst = [0f32; 3];
            let mut n = 0;
            for file in anim_files {
                let (_, c, _) = engine_assets::fbx_binary_anim::import_binary_fbx_animation(
                    std::path::Path::new(file),
                    None,
                    Some(s),
                )?;
                for t in [0.1, 0.35, 0.6, 0.85] {
                    c.sample_pose_into(c.duration * t, s, &mut pose);
                    engine_animation::procedural_ik::apply_twist_and_anatomical_constraints(
                        s, &mut pose,
                    );
                    let pal = s.compute_skin_matrices(&pose);
                    for mesh in b.meshes.iter().filter(|m| !m.skin_weights.is_empty()) {
                        let mut l = mesh.vertices.clone();
                        let mut d = l.clone();
                        engine_animation::skin_vertices_into(mesh, &pal, &mut l);
                        engine_animation::skinning::skin_vertices_dqs_into(mesh, &pal, &mut d);
                        let gl = r.dispatch_compute_skinning_readback(mesh, &pal, false)?;
                        let gd = r.dispatch_compute_skinning_readback(mesh, &pal, true)?;
                        for (k, (a, b)) in [(&l, &gl), (&d, &gd), (&l, &d)].into_iter().enumerate()
                        {
                            assert_eq!(a.len(), b.len());
                            for (x, y) in a.iter().zip(b) {
                                let e = Vec3::from_array(x.position)
                                    .distance(Vec3::from_array(y.position))
                                    * 1000.;
                                assert!(e.is_finite());
                                worst[k] = worst[k].max(e);
                            }
                        }
                        n += l.len();
                    }
                }
            }
            println!("CHECK {:?} {n} max_mm {worst:?}", f.file_name().unwrap());
        }
    }
    Ok(())
}
