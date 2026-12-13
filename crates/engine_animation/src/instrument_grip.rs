use crate::{BoneTransform, Skeleton};
use glam::{Mat4, Quat, Vec3};

/// Palm centers are in metres in the wrist frame, independent of FBX bone units.
/// The neck runs along instrument-local +Y. The grip may slide between frets.
#[derive(Clone, Debug, serde::Deserialize)]
pub struct InstrumentGrip {
    pub mesh: String,
    right_palm: [f32; 3],
    left_palm: [f32; 3],
    neck_start: f32,
    neck_end: f32,
    body_contact: f32,
}

impl InstrumentGrip {
    pub fn palms(&self, rig: &Skeleton, pose: &[BoneTransform], actor: Mat4) -> Option<[Vec3; 2]> {
        let globals = rig.compute_global_bone_matrices(pose);
        let point = |name, offset| {
            let matrix = globals[rig.find_socket_bone(name)?];
            let (_, rotation, position) = matrix.to_scale_rotation_translation();
            let p =
                actor.transform_point3(position + rotation.normalize() * Vec3::from_array(offset));
            p.is_finite().then_some(p)
        };
        Some([
            point("RightHand", self.right_palm)?,
            point("LeftHand", self.left_palm)?,
        ])
    }

    /// Move the instrument, never the skeleton. Preserve authored roll and
    /// fade the secondary contact out for one-handed flourishes.
    pub fn fit(
        &self,
        palms: [Vec3; 2],
        original: (Vec3, Quat),
        scale: f32,
        held: f32,
        secondary: f32,
        playing: bool,
    ) -> (Vec3, Quat) {
        let [right, left] = palms;
        let (pos, rot) = original;
        if held <= 0. || scale <= 1e-5 || self.neck_start <= 0. || self.neck_end <= self.neck_start
        {
            return original;
        }
        let span = left - right;
        let length = span.length();
        let follow = secondary.clamp(0., 1.) * ((length - 0.025) / 0.055).clamp(0., 1.);
        let aimed = if follow > 0. {
            let swing = Quat::from_rotation_arc(rot * Vec3::Y, span / length);
            rot.slerp((swing * rot).normalize(), follow).normalize()
        } else {
            rot
        };
        let primary = if playing {
            self.body_contact
        } else {
            self.neck_start
        };
        let slide = (self.neck_end - length / scale).clamp(self.body_contact.min(primary), primary);
        let grip = primary + (slide - primary) * follow;
        let target = right - aimed * Vec3::Y * (grip * scale);
        let blend = held.clamp(0., 1.);
        (pos.lerp(target, blend), rot.slerp(aimed, blend).normalize())
    }
}
