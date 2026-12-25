//! Camera and lighting conventions (the stock camera's output,
//! FOV unchanged).
use glam::{Mat4, Vec3};

pub const WIDTH: i32 = 960;
pub const HEIGHT: i32 = 544;
pub const ASPECT: f32 = WIDTH as f32 / HEIGHT as f32;
/// skate-game uses Bevy's default near plane; the far plane only needs to cover the
/// Course (100 m floor) and, later, a cropped park (about 120 m far clip).
pub const NEAR: f32 = 0.1;
pub const FAR: f32 = 200.0;

/// Vertical-FOV perspective (Bevy's camera projection uses a vertical FOV, which is
/// what the stock camera's `field_of_view_degrees` is).
pub fn projection(fov_y: f32) -> Mat4 {
    Mat4::perspective_rh_gl(fov_y, ASPECT, NEAR, FAR)
}

/// The same with another far plane (a district draws to 250 m).
pub fn projection_far(fov_y: f32, far: f32) -> Mat4 {
    Mat4::perspective_rh_gl(fov_y, ASPECT, NEAR, far)
}

/// The depth terms (A, B) of a GL perspective `view_proj` (clip z = B - A x distance, clip w = distance).
fn depth_terms(view_proj: &Mat4) -> (f32, f32) {
    let (z, w) = (view_proj.row(2), view_proj.row(3));
    let a = -z.truncate().dot(w.truncate()) / w.truncate().length_squared();
    (a, z.w + a * w.w)
}

/// The normalized depth `view_proj` gives a point `distance` metres in front of the camera.
pub fn ndc_depth(view_proj: &Mat4, distance: f32) -> f32 {
    let (a, b) = depth_terms(view_proj);
    b / distance - a
}

/// `view_proj` with its near plane moved out to `near` metres.
pub fn with_near(view_proj: &Mat4, near: f32) -> Mat4 {
    let (a, b) = depth_terms(view_proj);
    let far = b / (a + 1.0);
    let (a, b) = ((far + near) / (near - far), 2.0 * far * near / (near - far));
    let w = view_proj.row(3);
    let z = -a * w + glam::Vec4::W * b;
    Mat4::from_cols_array_2d(&std::array::from_fn(|c| {
        let mut column = view_proj.col(c).to_array();
        column[2] = z[c];
        column
    }))
}

/// View matrix from the camera's world transform (looking along its local -Z, Y up).
pub fn view(camera_world: Mat4) -> Mat4 {
    camera_world.inverse()
}

/// Unit vector towards the sun: skate-game's test world lights the Course from
/// (4, 7, 4) towards the origin.
pub fn light_direction() -> Vec3 {
    Vec3::new(4.0, 7.0, 4.0).normalize()
}

/// Ambient and diffuse weights of the single directional light.
pub const AMBIENT: f32 = 0.42;
pub const DIFFUSE: f32 = 0.58;

/// The background colour (skate-game's clear colour), also the fog colour.
pub const SKY: [f32; 3] = [0.065, 0.08, 0.10];

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec4;

    #[test]
    fn the_near_plane_moves_out_and_depths_are_read_back() {
        let camera = Mat4::from_rotation_translation(glam::Quat::from_rotation_y(0.7) * glam::Quat::from_rotation_x(-0.3), Vec3::new(120.0, 30.0, -400.0));
        let ndc = |vp: &Mat4, distance: f32| {
            let c = *vp * camera * Vec4::new(1.0, -0.5, -distance, 1.0);
            c.truncate() / c.w
        };
        let vp = projection_far(0.9, 250.0) * view(camera);
        let moved = with_near(&vp, 10.0);
        for d in [10.0, 12.0, 60.0, 240.0] {
            assert!((ndc(&vp, d).z - ndc_depth(&vp, d)).abs() < 1e-3);
            assert!((ndc(&vp, d).truncate() - ndc(&moved, d).truncate()).length() < 1e-4);
        }
        assert!((ndc(&moved, 10.0).z + 1.0).abs() < 1e-2 && (ndc(&moved, 250.0).z - 1.0).abs() < 1e-2);
        assert!(ndc(&moved, 9.0).z < -1.0);
    }

    #[test]
    fn a_point_in_front_of_the_camera_projects_inside_the_view() {
        // Camera at (0, 2, 10) looking down -Z (identity rotation).
        let camera = Mat4::from_translation(Vec3::new(0.0, 2.0, 10.0));
        let clip = projection(1.0) * view(camera) * Vec4::new(0.0, 2.0, 0.0, 1.0);
        let ndc = clip.truncate() / clip.w;
        assert!(ndc.x.abs() < 1e-5 && ndc.y.abs() < 1e-5 && ndc.z > -1.0 && ndc.z < 1.0);
        let behind = projection(1.0) * view(camera) * Vec4::new(0.0, 2.0, 20.0, 1.0);
        assert!(behind.w < 0.0);
    }
}
