//! Deterministic 3D camera, keyframe, handheld micro-shake, stabilizer damping, and wind-sway math utilities.

use glam::{EulerRot, Mat4, Quat, Vec2, Vec3};
use vstruc_core::{Camera3dSpec, Transform3dKeyframe, WindSway3dSpec};

#[derive(Debug, Clone, Copy)]
pub struct EvaluatedCamera {
    pub pos: Vec3,
    pub target: Vec3,
    pub up: Vec3,
    pub focal_length_mm: f32,
    pub sensor_height_mm: f32,
    pub fov_y_rad: f32,
    pub near: f32,
    pub far: f32,
    pub exposure_ev: f32,
    pub aperture_fstop: f32,
    pub focus_distance: f32,
    pub shutter_angle_deg: f32,
    pub motion_blur_samples: u32,
    pub view: Mat4,
    pub proj: Mat4,
    pub inv_proj: Mat4,
    pub view_proj: Mat4,
    pub inv_view_proj: Mat4,
}

/// Converts a 35mm full-frame focal length (mm) to vertical FOV in radians (24mm sensor height).
pub fn focal_length_to_fov_y_rad(focal_mm: f32) -> f32 {
    focal_length_to_fov_y_rad_with_sensor(focal_mm, 24.0)
}

/// M14: Converts physical focal length (mm) and sensor height (mm) to vertical FOV in radians.
pub fn focal_length_to_fov_y_rad_with_sensor(focal_mm: f32, sensor_height_mm: f32) -> f32 {
    let f = focal_mm.clamp(8.0, 400.0);
    let h = sensor_height_mm.clamp(4.0, 80.0);
    2.0 * ((h * 0.5) / f).atan()
}

fn smoothstep(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

fn catmull_rom(p0: Vec3, p1: Vec3, p2: Vec3, p3: Vec3, t: f32) -> Vec3 {
    let t2 = t * t;
    let t3 = t2 * t;
    0.5 * ((2.0 * p1)
        + (-p0 + p2) * t
        + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
        + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3)
}

fn sample_raw_camera_track(
    spec: &Camera3dSpec,
    progress: f32,
) -> (Vec3, Vec3, f32, f32, Option<f32>) {
    let p = progress.clamp(0.0, 1.0);
    if spec.keyframes.is_empty() {
        (
            Vec3::from_array(spec.pos),
            Vec3::from_array(spec.target),
            spec.roll_deg,
            spec.focal_length_mm,
            spec.focus_distance,
        )
    } else if spec.keyframes.len() == 1 {
        let k = &spec.keyframes[0];
        (
            Vec3::from_array(k.pos),
            Vec3::from_array(k.target),
            k.roll_deg,
            k.focal_length_mm.unwrap_or(spec.focal_length_mm),
            k.focus_distance.or(spec.focus_distance),
        )
    } else {
        let keys = &spec.keyframes;
        if p <= keys[0].at {
            let k = &keys[0];
            (
                Vec3::from_array(k.pos),
                Vec3::from_array(k.target),
                k.roll_deg,
                k.focal_length_mm.unwrap_or(spec.focal_length_mm),
                k.focus_distance.or(spec.focus_distance),
            )
        } else if p >= keys[keys.len() - 1].at {
            let k = &keys[keys.len() - 1];
            (
                Vec3::from_array(k.pos),
                Vec3::from_array(k.target),
                k.roll_deg,
                k.focal_length_mm.unwrap_or(spec.focal_length_mm),
                k.focus_distance.or(spec.focus_distance),
            )
        } else {
            let mut seg = 0usize;
            for i in 0..keys.len() - 1 {
                if p >= keys[i].at && p <= keys[i + 1].at {
                    seg = i;
                    break;
                }
            }
            let k1 = &keys[seg];
            let k2 = &keys[seg + 1];
            let k0 = if seg > 0 { &keys[seg - 1] } else { k1 };
            let k3 = if seg + 2 < keys.len() {
                &keys[seg + 2]
            } else {
                k2
            };
            let local_t = ((p - k1.at) / (k2.at - k1.at).max(1e-5)).clamp(0.0, 1.0);
            let eased_t = if keys.len() == 2 {
                smoothstep(local_t)
            } else {
                local_t
            };
            let pos = catmull_rom(
                Vec3::from_array(k0.pos),
                Vec3::from_array(k1.pos),
                Vec3::from_array(k2.pos),
                Vec3::from_array(k3.pos),
                eased_t,
            );
            let target = catmull_rom(
                Vec3::from_array(k0.target),
                Vec3::from_array(k1.target),
                Vec3::from_array(k2.target),
                Vec3::from_array(k3.target),
                eased_t,
            );
            let roll = k1.roll_deg + (k2.roll_deg - k1.roll_deg) * eased_t;
            let f1 = k1.focal_length_mm.unwrap_or(spec.focal_length_mm);
            let f2 = k2.focal_length_mm.unwrap_or(spec.focal_length_mm);
            let focal = f1 + (f2 - f1) * eased_t;
            let d1 = k1.focus_distance.or(spec.focus_distance);
            let d2 = k2.focus_distance.or(spec.focus_distance);
            let focus = match (d1, d2) {
                (Some(a), Some(b)) => Some(a + (b - a) * eased_t),
                (Some(a), None) => Some(a),
                (None, Some(b)) => Some(b),
                (None, None) => None,
            };
            (pos, target, roll, focal, focus)
        }
    }
}

/// Evaluates an animated 3D camera at normalized clip progress `progress` in [0..1] and elapsed `time_sec`.
pub fn evaluate_camera(
    spec: &Camera3dSpec,
    progress: f32,
    time_sec: f32,
    aspect: f32,
    seed: u64,
) -> EvaluatedCamera {
    let p = progress.clamp(0.0, 1.0);
    let (mut pos, mut target, mut roll_deg, mut focal_mm, mut key_focus_dist) =
        sample_raw_camera_track(spec, p);

    // M14: Deterministic gimbal/dolly stabilizer inertia damping (pure function of `progress`, 100% seek-reproducible!)
    if spec.stabilizer_damping > 1e-4 && spec.keyframes.len() >= 2 {
        let damp = spec.stabilizer_damping.clamp(0.0, 1.0);
        let half_win = damp * 0.065;
        let taps: [(f32, f32); 5] = [
            (-1.0, 0.10),
            (-0.5, 0.22),
            (0.0, 0.36),
            (0.5, 0.22),
            (1.0, 0.10),
        ];
        let mut s_pos = Vec3::ZERO;
        let mut s_tgt = Vec3::ZERO;
        let mut s_roll = 0.0f32;
        let mut s_focal = 0.0f32;
        let mut s_focus = 0.0f32;
        let mut focus_w = 0.0f32;
        for (off, w) in taps {
            let sp = (p + off * half_win).clamp(0.0, 1.0);
            let (tp, tt, tr, tf, td) = sample_raw_camera_track(spec, sp);
            s_pos += tp * w;
            s_tgt += tt * w;
            s_roll += tr * w;
            s_focal += tf * w;
            if let Some(d) = td {
                s_focus += d * w;
                focus_w += w;
            }
        }
        pos = s_pos;
        target = s_tgt;
        roll_deg = s_roll;
        focal_mm = s_focal;
        if focus_w > 0.01 {
            key_focus_dist = Some(s_focus / focus_w);
        }
    }

    // Organic low-frequency + micro-frequency handheld breathing sway (damped by stabilizer when active)
    let mut extra_roll = 0.0f32;
    if spec.handheld_shake > 1e-4 {
        let stab_atten = 1.0 - spec.stabilizer_damping.clamp(0.0, 1.0) * 0.65;
        let s = spec.handheld_shake.clamp(0.0, 1.5) * stab_atten;
        let ph = (seed as f32 * 0.00137) % 100.0;
        let t = time_sec + ph;
        let sx = (t * 1.15).sin() * 0.018 + (t * 2.83).sin() * 0.007 + (t * 6.4).sin() * 0.002;
        let sy = (t * 0.88 + 1.3).cos() * 0.016 + (t * 2.41).sin() * 0.006;
        let aim_x = (t * 0.95 + 2.1).sin() * 0.04 + (t * 3.7).cos() * 0.012;
        let aim_y = (t * 1.31 + 0.7).cos() * 0.035 + (t * 4.2).sin() * 0.010;
        pos += Vec3::new(sx * s, sy * s, 0.0);
        target += Vec3::new(aim_x * s, aim_y * s, 0.0);
        extra_roll = ((t * 0.72 + 0.4).sin() * 0.45 + (t * 2.1).cos() * 0.15) * s;
    }

    let forward = (target - pos).normalize_or(Vec3::NEG_Z);
    let base_up = if forward.y.abs() > 0.98 {
        Vec3::Z
    } else {
        Vec3::Y
    };
    let roll_rad = (roll_deg + extra_roll).to_radians();
    let up = (Quat::from_axis_angle(forward, roll_rad) * base_up).normalize();

    let sensor_height_mm = spec.sensor_height_mm.clamp(4.0, 80.0);
    let fov_y_rad = spec
        .fov_y_deg
        .map(|d| d.clamp(10.0, 120.0).to_radians())
        .unwrap_or_else(|| focal_length_to_fov_y_rad_with_sensor(focal_mm, sensor_height_mm));

    let near = spec.near.max(0.02);
    let far = spec.far.max(near + 1.0);
    let view = Mat4::look_at_rh(pos, target, up);
    let proj = Mat4::perspective_rh(fov_y_rad, aspect.max(0.1), near, far);
    let inv_proj = proj.inverse();
    let view_proj = proj * view;
    let inv_view_proj = view_proj.inverse();

    let focus_distance = key_focus_dist
        .unwrap_or_else(|| {
            if spec.auto_focus_target {
                (target - pos).length().max(0.5)
            } else {
                8.0
            }
        })
        .max(0.2);

    EvaluatedCamera {
        pos,
        target,
        up,
        focal_length_mm: focal_mm.clamp(8.0, 400.0),
        sensor_height_mm,
        fov_y_rad,
        near,
        far,
        exposure_ev: spec.exposure_ev,
        aperture_fstop: spec.aperture_fstop.unwrap_or(0.0).max(0.0),
        focus_distance,
        shutter_angle_deg: spec.shutter_angle_deg.clamp(0.0, 360.0),
        motion_blur_samples: spec.motion_blur_samples.clamp(4, 16),
        view,
        proj,
        inv_proj,
        view_proj,
        inv_view_proj,
    }
}

/// M14: Coherent wind-sway vertex displacement matching `pbr.wgsl` & `shadow.wgsl` verbatim (used by PathTrace dynamic BVH).
#[inline]
pub fn evaluate_wind_offset_cpu(
    local_pos: Vec3,
    world_pos: Vec3,
    wind_dir: [f32; 3],
    wind_speed: f32,
    wind_gust: f32,
    sway: &WindSway3dSpec,
    t_sec: f32,
) -> Vec3 {
    let amp = sway.amplitude_m;
    if amp <= 0.0001 || wind_speed <= 0.001 {
        return Vec3::ZERO;
    }
    let wdir_raw = Vec2::new(wind_dir[0], wind_dir[2]);
    let wlen = wdir_raw.length();
    let wdir = if wlen > 1e-4 {
        wdir_raw / wlen
    } else {
        Vec2::X
    };
    let freq = sway.frequency_hz.max(0.15);
    let stiff = sway.stiffness.max(0.1);
    let h_exp = sway.height_exponent.clamp(0.25, 4.0);
    let h_norm = (local_pos.y.max(0.0) / 1.5).clamp(0.0, 2.5);
    let h_weight = h_norm.powf(h_exp);
    let phase =
        Vec2::new(world_pos.x, world_pos.z).dot(wdir) * 0.45 + world_pos.x * 0.23 - world_pos.z * 0.19;
    let gust = 1.0
        + wind_gust
            * (0.55 * (t_sec * 0.65 + phase * 0.35).sin()
                + 0.45 * (t_sec * 1.15 - phase * 0.2).cos());
    let speed_factor = (wind_speed / 4.0).clamp(0.0, 2.5) / stiff;
    let primary = (t_sec * freq * std::f32::consts::TAU + phase).sin();
    let flutter = 0.28 * (t_sec * freq * 14.3 + phase * 2.7 + local_pos.y * 2.1).sin();
    let disp = (primary * 0.72 + flutter + 0.22 * gust) * amp * h_weight * speed_factor * gust;
    let perp = Vec2::new(-wdir.y, wdir.x);
    let side = 0.25 * (t_sec * freq * 4.9 + phase * 1.4).cos() * amp * h_weight * speed_factor;
    Vec3::new(
        wdir.x * disp + perp.x * side,
        -disp.abs() * 0.12,
        wdir.y * disp + perp.y * side,
    )
}

/// Evaluates an object's TRS world transform from static base + optional keyframes.
/// Omitted keyframe `rot_deg` or `scale` inherits the base object's `rot_deg` / `scale`.
pub fn evaluate_object_transform(
    pos: [f32; 3],
    rot_deg: [f32; 3],
    scale: [f32; 3],
    keyframes: &[Transform3dKeyframe],
    progress: f32,
) -> Mat4 {
    if keyframes.is_empty() {
        return compose_trs(pos, rot_deg, scale);
    }
    let p = progress.clamp(0.0, 1.0);
    if keyframes.len() == 1 || p <= keyframes[0].at {
        let k = &keyframes[0];
        return compose_trs(
            k.pos,
            k.rot_deg.unwrap_or(rot_deg),
            k.scale.unwrap_or(scale),
        );
    }
    if p >= keyframes[keyframes.len() - 1].at {
        let k = &keyframes[keyframes.len() - 1];
        return compose_trs(
            k.pos,
            k.rot_deg.unwrap_or(rot_deg),
            k.scale.unwrap_or(scale),
        );
    }
    for w in keyframes.windows(2) {
        let (a, b) = (&w[0], &w[1]);
        if p >= a.at && p <= b.at {
            let t = smoothstep((p - a.at) / (b.at - a.at).max(1e-5));
            let pa = Vec3::from_array(a.pos);
            let pb = Vec3::from_array(b.pos);
            let sa = Vec3::from_array(a.scale.unwrap_or(scale));
            let sb = Vec3::from_array(b.scale.unwrap_or(scale));
            let qa = quat_from_deg(a.rot_deg.unwrap_or(rot_deg));
            let qb = quat_from_deg(b.rot_deg.unwrap_or(rot_deg));
            return Mat4::from_scale_rotation_translation(
                sa.lerp(sb, t),
                qa.slerp(qb, t),
                pa.lerp(pb, t),
            );
        }
    }
    compose_trs(pos, rot_deg, scale)
}

pub fn quat_from_deg(rot_deg: [f32; 3]) -> Quat {
    Quat::from_euler(
        EulerRot::YXZ,
        rot_deg[1].to_radians(),
        rot_deg[0].to_radians(),
        rot_deg[2].to_radians(),
    )
}

pub fn compose_trs(pos: [f32; 3], rot_deg: [f32; 3], scale: [f32; 3]) -> Mat4 {
    Mat4::from_scale_rotation_translation(
        Vec3::from_array(scale),
        quat_from_deg(rot_deg),
        Vec3::from_array(pos),
    )
}
