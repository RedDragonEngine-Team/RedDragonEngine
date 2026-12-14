use engine_animation::{Skeleton,AnimationClip,retarget::*};
use glam::{Quat,Vec3};
fn dump(s:&Skeleton,c:&AnimationClip){
 let bind:Vec<_>=s.bones.iter().map(|b|b.local_bind_pose).collect();
 let g=s.compute_global_bone_matrices(&bind);
 let mut pose=vec![];
 for side in ["Left","Right"]{
 for part in ["Arm","ForeArm","Hand"]{
 let Some(i)=s.find_socket_bone(&format!("{side}{part}")) else {continue};
 let p=s.bones[i].parent.unwrap();
 let axis=if part=="Hand"{g[i].to_scale_rotation_translation().1.inverse()*(g[i].w_axis-g[p].w_axis).truncate().normalize()}else{bind[s.find_socket_bone(&format!("{side}{}",if part=="Arm"{"ForeArm"}else{"Hand"})).unwrap()].translation.normalize()};
 let mut min=Vec3::splat(999.);let mut max=-min;
 for k in 0..=80{
 c.sample_pose_into(c.duration*k as f32/80.,s,&mut pose);
 let q=bind[i].rotation.inverse()*pose[i].rotation;
 let a=(q*axis).angle_between(axis).to_degrees();
 let t=2.*(q.xyz().dot(axis)/q.w).atan().to_degrees();
 let v=Vec3::new(a,t,q.angle_between(Quat::IDENTITY).to_degrees());
 min=min.min(v);max=max.max(v);
 }
 println!("{side}{part} rest {:.3} axis {:.2} keyed {} swing/twist/total {:.1}..{:.1}",g[i].w_axis.truncate(),axis,c.tracks.contains_key(&i),min,max);
 }}
}
#[test] fn probe(){
let root=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../");
let mut projects:Vec<_>=std::fs::read_dir(root.join("projects")).unwrap().flatten().map(|e|e.path().join("Content")).filter(|p|p.join("Characters").is_dir()).collect();
projects.sort();
let pr=projects.into_iter().next().expect("no project Content/Characters found");
let dst=engine_assets::import_gltf(&pr.join("Characters/Lorenzo/Lorenzo_Meshy75.glb")).unwrap().skeletons.remove(0);
for file in ["Idle.fbx","Standard Walk.fbx","run_sprint.fbx","Jump.fbx","Landing.fbx","Strut Walking.fbx"]{
let path=[root.join("assets/animations/mixamo"),pr.join("Animations/Salvo"),pr.join("Animations/MixamoM56")].into_iter().map(|p|p.join(file)).find(|p|p.exists()).unwrap();
let (s,c,_)=engine_assets::fbx_binary_anim::import_binary_fbx_animation(&path,None,None).unwrap();
println!("{file} source {}",s.bones.len());dump(&s,&c);
let r=retarget_clip(&c,&s,&dst,&RetargetProfile::build_auto(&s,&dst));println!("dst");dump(&dst,&r);
}
}
