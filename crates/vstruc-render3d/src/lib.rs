//! `vstruc-render3d` — Chloroform Native Rust + `wgpu` Real-World 3D Rendering Engine.
//!
//! Primary backend: `PbrRasterBackend` (Cook-Torrance PBR, IBL, Physical Sky, Soft Shadows,
//! glTF 2.0 Skinning & Morph Targets, Dual-Kawase Bloom, AgX Tone Mapping).
//! Extensible via `RenderBackend` trait for Milestone 4 WGSL Compute Path Tracing.

pub mod asset_inspect;
pub mod backend;
pub mod context;
pub mod diagnostics;
pub mod gltf_loader;
pub mod ibl;
pub mod lighting;
pub mod look;
pub mod material;
pub mod math;
pub mod mesh;
pub mod pathtrace;
pub mod post;
pub mod raster_pbr;
pub mod scene;
pub mod screen_fx;
pub mod vfx;
pub mod worlds;

pub use asset_inspect::{inspect_asset_catalog, AssetInspectReport, AssetInspectStatus};
pub use backend::{FrameRenderRequest, PathTraceStubBackend, RenderBackend};
pub use context::{GpuAdapterInfo, GpuContext};
pub use diagnostics::{
    compute_rgba_parity_metric, current_peak_rss_mb, neutral_post_spec,
    normalize_diagnostic_timestamps, parse_aov_list, summarize_timings, AovKind,
    BackendParityMetric, FrameDiagnosticOutput, FrameDiagnosticRequest, FrameTimingReport,
    IblReport, LightDiagnosticReport, SceneResourceReport, ShadowBudgetReport,
    TexturePackingReport, TextureResourceReport, TimingSummaryStats,
};
pub use scene::{PreparedScene, PreparedWorld, WorldCache};

use crate::ibl::IblBaker;
use crate::pathtrace::PathTraceBackend;
use crate::raster_pbr::PbrRasterBackend;
use crate::scene::prepare_scene;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;
use vstruc_core::{
    Camera3dKeyframe, Camera3dSpec, Environment3dSpec, Quality3dPreset, Render3dBackendKind,
    Scene3dLayerSpec, SkyPreset3d,
};

/// Top-level native 3D rendering engine managing headless GPU resources, IBL baking, shared worlds, and backends.
pub struct Render3dEngine {
    ctx: Arc<GpuContext>,
    ibl_baker: IblBaker,
    raster_pbr: PbrRasterBackend,
    pathtrace: PathTraceBackend,
    world_cache: WorldCache,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Benchmark3dReport {
    pub adapter: GpuAdapterInfo,
    pub backend: String,
    pub preset: String,
    pub width: u32,
    pub height: u32,
    pub frames: u32,
    pub prepare_ms: u128,
    pub render_total_ms: u128,
    pub avg_ms_per_frame: f64,
    pub effective_fps: f64,
}

impl Render3dEngine {
    /// Initializes headless Metal / Vulkan / DX12 GPU context and compiles all WGSL pipelines.
    pub fn new() -> Result<Self> {
        let ctx = Arc::new(GpuContext::new_headless()?);
        let ibl_baker = IblBaker::new(&ctx);
        let raster_pbr = PbrRasterBackend::new(ctx.clone());
        let pathtrace = PathTraceBackend::new(ctx.clone());
        Ok(Self {
            ctx,
            ibl_baker,
            raster_pbr,
            pathtrace,
            world_cache: WorldCache::default(),
        })
    }

    pub fn adapter_info(&self) -> &GpuAdapterInfo {
        &self.ctx.info
    }

    pub fn world_cache_hits(&self) -> usize {
        self.world_cache.hits()
    }

    /// M13/M14: Clears SVGF temporal reprojection, dynamic BVH motion history, and raster motion-blur prev camera (e.g. on shot cuts).
    pub fn reset_pathtrace_history(&mut self) {
        self.pathtrace.reset_history();
        self.raster_pbr.reset_history();
    }

    /// Compiles and uploads a `Scene3dLayerSpec` to GPU memory (reusing cached shared worlds when `world_id` matches).
    pub fn prepare_scene(
        &mut self,
        spec: &Scene3dLayerSpec,
        base_dir: &Path,
    ) -> Result<PreparedScene> {
        prepare_scene(
            &self.ctx,
            &self.ibl_baker,
            &self.raster_pbr.mat_bgl,
            &self.raster_pbr.mat_sampler,
            spec,
            base_dir,
            &mut self.world_cache,
        )
    }

    /// Renders a single RGBA8 frame from a prepared 3D scene using its configured backend.
    pub fn render_frame(
        &mut self,
        scene: &PreparedScene,
        req: FrameRenderRequest,
    ) -> Result<Vec<u8>> {
        match scene.spec.backend {
            Render3dBackendKind::RasterPbr => self.raster_pbr.render_frame(scene, req),
            Render3dBackendKind::PathTrace => self.pathtrace.render_frame(scene, req),
        }
    }

    /// M8: Renders a frame with optional neutral/post Beauty, first-batch AOVs, and stage timings.
    pub fn render_frame_diagnosed(
        &mut self,
        scene: &PreparedScene,
        req: FrameRenderRequest,
        diag: &FrameDiagnosticRequest,
    ) -> Result<FrameDiagnosticOutput> {
        match scene.spec.backend {
            Render3dBackendKind::RasterPbr => {
                self.raster_pbr.render_frame_diagnosed(scene, req, diag)
            }
            Render3dBackendKind::PathTrace => {
                self.pathtrace.render_frame_diagnosed(scene, req, diag)
            }
        }
    }

    /// Runs a quick real-world rendering benchmark (`rainy_alley_2008` or `studio_showcase`) to measure GPU throughput.
    pub fn benchmark(
        &mut self,
        width: u32,
        height: u32,
        frames: u32,
        quality: Quality3dPreset,
    ) -> Result<Benchmark3dReport> {
        self.benchmark_with_backend(
            width,
            height,
            frames,
            quality,
            Render3dBackendKind::RasterPbr,
        )
    }

    pub fn benchmark_with_backend(
        &mut self,
        width: u32,
        height: u32,
        frames: u32,
        quality: Quality3dPreset,
        backend: Render3dBackendKind,
    ) -> Result<Benchmark3dReport> {
        let frames = frames.max(1);
        let preset_name = match backend {
            Render3dBackendKind::RasterPbr => "rainy_alley_2008",
            Render3dBackendKind::PathTrace => "studio_showcase",
        };
        let spec = if backend == Render3dBackendKind::PathTrace {
            Scene3dLayerSpec {
                backend,
                quality,
                world_preset: Some(preset_name.into()),
                environment: Environment3dSpec {
                    sky: SkyPreset3d::GoldenHour,
                    fog_density: 0.0,
                    ..Default::default()
                },
                camera: Camera3dSpec {
                    focal_length_mm: 50.0,
                    pos: [2.2, 1.75, 4.4],
                    target: [0.0, 1.05, 0.0],
                    ..Default::default()
                },
                ..Default::default()
            }
        } else {
            Scene3dLayerSpec {
                backend,
                quality,
                world_preset: Some(preset_name.into()),
                environment: Environment3dSpec {
                    sky: SkyPreset3d::NightOvercast,
                    fog_density: 0.025,
                    rain_intensity: 0.75,
                    ..Default::default()
                },
                camera: Camera3dSpec {
                    focal_length_mm: 35.0,
                    exposure_ev: -0.35,
                    handheld_shake: 0.25,
                    keyframes: vec![
                        Camera3dKeyframe {
                            at: 0.0,
                            pos: [0.0, 1.65, 13.0],
                            target: [0.0, 1.6, -4.0],
                            roll_deg: 0.0,
                            focal_length_mm: None,
                            focus_distance: None,
                        },
                        Camera3dKeyframe {
                            at: 1.0,
                            pos: [0.3, 1.60, 5.0],
                            target: [-0.2, 2.0, -14.0],
                            roll_deg: 0.0,
                            focal_length_mm: None,
                            focus_distance: None,
                        },
                    ],
                    ..Default::default()
                },
                ..Default::default()
            }
        };

        let t0 = Instant::now();
        let prepared = self.prepare_scene(&spec, Path::new("."))?;
        let prepare_ms = t0.elapsed().as_millis();

        // Warm-up 1 frame (pipeline / render target allocation)
        let _ = self.render_frame(
            &prepared,
            FrameRenderRequest {
                width,
                height,
                progress: 0.0,
                time_sec: 0.0,
                quality_override: Some(quality),
            },
        )?;

        let t1 = Instant::now();
        for f in 0..frames {
            let p = f as f32 / frames.max(1) as f32;
            let _ = self.render_frame(
                &prepared,
                FrameRenderRequest {
                    width,
                    height,
                    progress: p,
                    time_sec: f as f32 / 30.0,
                    quality_override: Some(quality),
                },
            )?;
        }
        let render_total_ms = t1.elapsed().as_millis().max(1);
        let avg_ms = render_total_ms as f64 / frames as f64;
        let fps = 1000.0 / avg_ms;

        let backend_name = match backend {
            Render3dBackendKind::RasterPbr => self.raster_pbr.name(),
            Render3dBackendKind::PathTrace => self.pathtrace.name(),
        };

        Ok(Benchmark3dReport {
            adapter: self.adapter_info().clone(),
            backend: backend_name.into(),
            preset: preset_name.into(),
            width,
            height,
            frames,
            prepare_ms,
            render_total_ms,
            avg_ms_per_frame: (avg_ms * 100.0).round() / 100.0,
            effective_fps: (fps * 10.0).round() / 10.0,
        })
    }
}

/// Probes local GPU adapter info without compiling full render pipelines.
pub fn probe_gpu_adapter() -> Result<GpuAdapterInfo> {
    let ctx = GpuContext::new_headless()?;
    Ok(ctx.info)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gltf_loader::{build_test_glb_cube_with_morph, load_gltf_from_slice};
    use vstruc_core::{BlendshapeTrack, Object3dSpec, Primitive3dKind, ToneMapMode};

    #[test]
    fn headless_gpu_studio_and_rainy_alley_render_deterministically() {
        let mut engine = Render3dEngine::new().expect("headless GPU context should initialize");
        let spec = Scene3dLayerSpec {
            world_preset: Some("rainy_alley_2008".into()),
            quality: Quality3dPreset::Preview,
            environment: Environment3dSpec {
                sky: SkyPreset3d::NightOvercast,
                fog_density: 0.024,
                rain_intensity: 0.7,
                ..Default::default()
            },
            camera: Camera3dSpec {
                keyframes: vec![
                    Camera3dKeyframe {
                        at: 0.0,
                        pos: [0.0, 1.65, 13.0],
                        target: [0.0, 1.5, -2.0],
                        roll_deg: 0.0,
                        focal_length_mm: None,
                        focus_distance: None,
                    },
                    Camera3dKeyframe {
                        at: 1.0,
                        pos: [0.4, 1.65, 4.0],
                        target: [-0.2, 2.0, -14.0],
                        roll_deg: 0.0,
                        focal_length_mm: None,
                        focus_distance: None,
                    },
                ],
                ..Default::default()
            },
            ..Default::default()
        };

        let prepared = engine
            .prepare_scene(&spec, Path::new("."))
            .expect("prepare rainy_alley_2008");
        let f0a = engine
            .render_frame(
                &prepared,
                FrameRenderRequest {
                    width: 320,
                    height: 180,
                    progress: 0.0,
                    time_sec: 0.0,
                    quality_override: Some(Quality3dPreset::Preview),
                },
            )
            .expect("render frame 0a");
        let f0b = engine
            .render_frame(
                &prepared,
                FrameRenderRequest {
                    width: 320,
                    height: 180,
                    progress: 0.0,
                    time_sec: 0.0,
                    quality_override: Some(Quality3dPreset::Preview),
                },
            )
            .expect("render frame 0b");
        let f1 = engine
            .render_frame(
                &prepared,
                FrameRenderRequest {
                    width: 320,
                    height: 180,
                    progress: 1.0,
                    time_sec: 4.0,
                    quality_override: Some(Quality3dPreset::Preview),
                },
            )
            .expect("render frame 1");

        assert_eq!(f0a.len(), 320 * 180 * 4);
        // Deterministic frame reproduction
        assert_eq!(f0a, f0b, "same seed & time must produce identical pixels");
        // Camera dolly produces a visually distinct frame
        assert_ne!(f0a, f1, "camera dolly should produce distinct frames");
        // Verify non-black lit pixels exist (mean luminance > 5)
        let mean_luma: f64 = f0a
            .chunks_exact(4)
            .map(|px| 0.2126 * px[0] as f64 + 0.7152 * px[1] as f64 + 0.0722 * px[2] as f64)
            .sum::<f64>()
            / (320.0 * 180.0);
        assert!(
            mean_luma > 4.0 && mean_luma < 245.0,
            "expected well-exposed non-black/non-clipped scene, got mean_luma={mean_luma:.2}"
        );
    }

    #[test]
    fn gltf_morph_target_asset_loads_and_renders_with_blendshape_track() {
        let glb = build_test_glb_cube_with_morph();
        let parsed = load_gltf_from_slice(&glb).expect("parse generated test GLB");
        assert_eq!(parsed.primitives.len(), 1);
        assert_eq!(parsed.primitives[0].mesh.morph_targets.len(), 1);
        assert_eq!(parsed.primitives[0].mesh.morph_targets[0].0, "jawOpen");

        // Write temp GLB to render through the full PrepareScene + GPU Morph pipeline
        let tmp_path = std::env::temp_dir().join("vstruc_render3d_test_morph.glb");
        std::fs::write(&tmp_path, &glb).expect("write temp glb");

        let mut engine = Render3dEngine::new().expect("gpu init");
        let mut spec = Scene3dLayerSpec {
            world_preset: Some("studio_showcase".into()),
            quality: Quality3dPreset::Preview,
            environment: Environment3dSpec {
                sky: SkyPreset3d::StudioNeutral,
                fog_density: 0.0,
                ..Default::default()
            },
            camera: Camera3dSpec {
                pos: [0.0, 1.2, 4.2],
                target: [0.0, 0.9, 0.0],
                ..Default::default()
            },
            objects: vec![
                Object3dSpec::Gltf {
                    path: tmp_path.clone(),
                    pos: [0.0, 0.3, 0.0],
                    rot_deg: [0.0, 0.0, 0.0],
                    scale: [1.0, 1.0, 1.0],
                    keyframes: Vec::new(),
                    animation: None,
                    blendshapes: vec![BlendshapeTrack {
                        name: "jawOpen".into(),
                        start_weight: 0.0,
                        end_weight: 1.0,
                    }],
                    material_overrides: Default::default(),
                    cast_shadow: true,
                    instances: Vec::new(),
                    world_opts: Default::default(),
                },
                Object3dSpec::Primitive {
                    kind: Primitive3dKind::Sphere,
                    pos: [1.3, 0.8, 0.0],
                    rot_deg: [0.0; 3],
                    scale: [0.8, 0.8, 0.8],
                    keyframes: Vec::new(),
                    instances: Vec::new(),
                    material: Default::default(),
                    cast_shadow: true,
                    world_opts: Default::default(),
                },
            ],
            ..Default::default()
        };
        spec.post.tone_map = ToneMapMode::Agx;

        let prepared = engine
            .prepare_scene(&spec, Path::new("."))
            .expect("prepare studio with glb");
        let f_start = engine
            .render_frame(
                &prepared,
                FrameRenderRequest {
                    width: 256,
                    height: 144,
                    progress: 0.0,
                    time_sec: 0.0,
                    quality_override: Some(Quality3dPreset::Preview),
                },
            )
            .expect("render morph start");
        let f_end = engine
            .render_frame(
                &prepared,
                FrameRenderRequest {
                    width: 256,
                    height: 144,
                    progress: 1.0,
                    time_sec: 2.0,
                    quality_override: Some(Quality3dPreset::Preview),
                },
            )
            .expect("render morph end");
        let _ = std::fs::remove_file(&tmp_path);

        assert_ne!(
            f_start, f_end,
            "morph target weight animation 0.0 -> 1.0 must visibly displace mesh on GPU"
        );
    }

    #[test]
    fn m2_gtao_ssr_volumetric_and_dof_produce_measurable_visual_upgrades() {
        let mut engine = Render3dEngine::new().expect("gpu init");

        // Baseline: M2 screen-space FX disabled
        let mut spec_off = Scene3dLayerSpec {
            world_preset: Some("rainy_alley_2008".into()),
            quality: Quality3dPreset::Standard,
            environment: Environment3dSpec {
                sky: SkyPreset3d::NightOvercast,
                fog_density: 0.03,
                rain_intensity: 0.8,
                rain_ripples: 0.0,
                volumetric_intensity: 0.0,
                ..Default::default()
            },
            camera: Camera3dSpec {
                pos: [1.2, 0.55, 9.0],
                target: [-1.0, 2.2, -2.0],
                aperture_fstop: None,
                ..Default::default()
            },
            ..Default::default()
        };
        spec_off.post.gtao_intensity = 0.0;
        spec_off.post.ssr_intensity = 0.0;

        // Full M2: GTAO + SSR + Volumetric God Rays + Rain Ripples + Physical Bokeh DoF (f/1.8)
        let mut spec_on = spec_off.clone();
        spec_on.environment.rain_ripples = 1.0;
        spec_on.environment.volumetric_intensity = 0.9;
        spec_on.camera.aperture_fstop = Some(1.8);
        spec_on.camera.focus_distance = Some(5.0);
        spec_on.post.gtao_intensity = 0.85;
        spec_on.post.ssr_intensity = 1.0;

        let prep_off = engine
            .prepare_scene(&spec_off, Path::new("."))
            .expect("prep off");
        let prep_on = engine
            .prepare_scene(&spec_on, Path::new("."))
            .expect("prep on");

        let img_off = engine
            .render_frame(
                &prep_off,
                FrameRenderRequest {
                    width: 320,
                    height: 180,
                    progress: 0.35,
                    time_sec: 1.4,
                    quality_override: Some(Quality3dPreset::Standard),
                },
            )
            .expect("render m2 off");
        let img_on = engine
            .render_frame(
                &prep_on,
                FrameRenderRequest {
                    width: 320,
                    height: 180,
                    progress: 0.35,
                    time_sec: 1.4,
                    quality_override: Some(Quality3dPreset::Standard),
                },
            )
            .expect("render m2 on");

        assert_eq!(img_off.len(), img_on.len());
        let diff_sum: u64 = img_off
            .iter()
            .zip(img_on.iter())
            .map(|(&a, &b)| (a as i32 - b as i32).unsigned_abs() as u64)
            .sum();
        let mean_diff = diff_sum as f64 / img_off.len() as f64;
        assert!(
            mean_diff > 1.5,
            "Expected M2 GTAO/SSR/Volumetric/DoF stack to produce clear measurable image difference, got mean_diff={mean_diff:.3}"
        );
    }

    #[test]
    fn beveled_box_and_torus_meshes_have_valid_unit_normals_and_tangents() {
        let b = crate::mesh::make_beveled_box(1.5, 2.0, 1.0, 0.08, 0.5);
        assert!(b.vertices.len() > 60 && b.indices.len() > 90);
        for v in &b.vertices {
            let n = glam::Vec3::from_array(v.normal);
            assert!((n.length() - 1.0).abs() < 1e-3, "non-unit normal: {n:?}");
        }
        let t = crate::mesh::make_torus_ring(1.0, 0.1, 32, 12);
        assert!(t.vertices.len() > 200);
        for v in &t.vertices {
            let n = glam::Vec3::from_array(v.normal);
            assert!((n.length() - 1.0).abs() < 1e-3);
        }
        let hull = crate::mesh::make_boat_hull(5.4, 2.0, 1.0);
        assert!(hull.vertices.len() > 300 && hull.indices.len() > 600);
    }

    #[test]
    fn harbor_island_renders_golden_hour_ocean_and_lighthouse_cleanly() {
        let mut engine = Render3dEngine::new().expect("gpu init");
        let spec = Scene3dLayerSpec {
            world_preset: Some("harbor_island".into()),
            quality: Quality3dPreset::Preview,
            environment: Environment3dSpec {
                sky: SkyPreset3d::GoldenHour,
                sun_elevation_deg: 15.0,
                sun_azimuth_deg: 225.0,
                fog_density: 0.0055,
                volumetric_intensity: 0.5,
                ..Default::default()
            },
            camera: Camera3dSpec {
                pos: [22.0, 13.0, 30.0],
                target: [-3.0, 6.0, -4.0],
                ..Default::default()
            },
            ..Default::default()
        };
        let prep = engine
            .prepare_scene(&spec, Path::new("."))
            .expect("prepare harbor");
        let img = engine
            .render_frame(
                &prep,
                FrameRenderRequest {
                    width: 320,
                    height: 180,
                    progress: 0.5,
                    time_sec: 2.0,
                    quality_override: Some(Quality3dPreset::Preview),
                },
            )
            .expect("render harbor");
        assert_eq!(img.len(), 320 * 180 * 4);
        let mean_luma: f64 = img
            .chunks_exact(4)
            .map(|px| 0.2126 * px[0] as f64 + 0.7152 * px[1] as f64 + 0.0722 * px[2] as f64)
            .sum::<f64>()
            / (320.0 * 180.0);
        assert!(
            mean_luma > 20.0 && mean_luma < 230.0,
            "harbor_island should be richly lit golden hour, got mean_luma={mean_luma:.2}"
        );
    }

    #[test]
    fn parametric_lathe_extrude_tube_and_subdiv_produce_valid_watertight_normals() {
        let lathe = crate::mesh::make_lathe(
            &[
                [0.0, 0.0],
                [0.055, 0.0],
                [0.052, 0.012],
                [0.008, 0.025],
                [0.007, 0.11],
                [0.048, 0.16],
                [0.056, 0.24],
                [0.046, 0.28],
            ],
            48,
            3,
            true,
        );
        assert!(lathe.vertices.len() > 800 && lathe.indices.len() > 2400);
        for v in &lathe.vertices {
            let n = glam::Vec3::from_array(v.normal);
            assert!(n.is_finite() && (n.length() - 1.0).abs() < 1e-2);
        }

        // Concave Roman arch polygon extrusion with chamfered bevels
        let arch = crate::mesh::make_extrude(
            &[
                [-1.0, 0.0],
                [-0.45, 0.0],
                [-0.45, 1.1],
                [-0.32, 1.42],
                [0.0, 1.56],
                [0.32, 1.42],
                [0.45, 1.1],
                [0.45, 0.0],
                [1.0, 0.0],
                [1.0, 2.0],
                [-1.0, 2.0],
            ],
            0.35,
            0.03,
            3,
        );
        assert!(arch.vertices.len() > 120 && arch.indices.len() > 200);
        for v in &arch.vertices {
            let n = glam::Vec3::from_array(v.normal);
            assert!(n.is_finite() && (n.length() - 1.0).abs() < 1e-2);
        }

        let tube = crate::mesh::make_tube(
            &[
                [0.0, 0.0, 0.0],
                [0.0, 0.8, 0.0],
                [0.4, 1.2, 0.1],
                [0.8, 1.0, 0.2],
            ],
            0.025,
            32,
            16,
            false,
        );
        assert!(tube.vertices.len() > 400 && tube.indices.len() > 1000);

        let cloth = crate::mesh::make_subdiv_plane(1.4, 0.8, 32, 24, 0.015, 2.0, 77);
        assert!(cloth.vertices.len() > 700 && cloth.indices.len() > 2000);
    }

    #[test]
    fn sah_bvh_intersects_triangles_accurately_and_matches_bruteforce() {
        let mut tris = Vec::new();
        let sphere = crate::mesh::make_sphere(0.45, 20, 28);
        let box_m = crate::mesh::make_beveled_box(1.4, 0.3, 1.4, 0.04, 1.0);
        crate::pathtrace::bvh::append_mesh_triangles(
            &mut tris,
            &sphere,
            glam::Mat4::from_translation(glam::Vec3::new(0.0, 0.65, 0.0)),
            0,
            0,
        );
        crate::pathtrace::bvh::append_mesh_triangles(
            &mut tris,
            &box_m,
            glam::Mat4::from_translation(glam::Vec3::new(0.0, 0.0, 0.0)),
            1,
            0,
        );
        let bvh = crate::pathtrace::bvh::build_sah_bvh(tris);

        // Verify 64 deterministic rays match brute-force exact triangle intersection
        let ro = glam::Vec3::new(0.2, 0.8, 3.0);
        let mut hit_count = 0usize;
        for gy in 0..8 {
            for gx in 0..8 {
                let fx = (gx as f32 / 7.0) * 2.0 - 1.0;
                let fy = (gy as f32 / 7.0) * 1.6 - 0.6;
                let rd = (glam::Vec3::new(fx, fy, 0.0) - ro).normalize();

                let bvh_hit = crate::pathtrace::bvh::trace_bvh_cpu(&bvh, ro, rd);
                let mut bf_t = f32::INFINITY;
                for tri in &bvh.triangles {
                    if let Some(t) = crate::pathtrace::bvh::hit_tri_mt(tri, ro, rd, bf_t) {
                        bf_t = t;
                    }
                }
                match bvh_hit {
                    Some((t, _)) => {
                        hit_count += 1;
                        assert!(
                            (t - bf_t).abs() < 1e-4,
                            "SAH BVH hit t={t} diverged from brute-force bf_t={bf_t}"
                        );
                    }
                    None => assert!(
                        bf_t.is_infinite(),
                        "SAH BVH missed ray that brute-force hit at {bf_t}"
                    ),
                }
            }
        }
        assert!(
            hit_count > 10,
            "expected multiple ray hits in test scene, got {hit_count}"
        );
    }

    #[test]
    fn pathtrace_backend_renders_cornell_and_glass_refraction_deterministically() {
        let mut engine = Render3dEngine::new().expect("gpu init");
        let mut spec = Scene3dLayerSpec {
            backend: Render3dBackendKind::PathTrace,
            quality: Quality3dPreset::Preview,
            world_preset: None,
            environment: Environment3dSpec {
                sky: SkyPreset3d::StudioNeutral,
                ibl_intensity: 0.45,
                fog_density: 0.0,
                ..Default::default()
            },
            camera: Camera3dSpec {
                focal_length_mm: 50.0,
                aperture_fstop: Some(2.8),
                pos: [0.0, 0.95, 2.45],
                target: [0.0, 0.62, 0.0],
                ..Default::default()
            },
            lights: vec![vstruc_core::Light3dSpec::AreaRect {
                pos: [0.9, 1.9, 0.9],
                target: [0.0, 0.5, 0.0],
                width: 1.2,
                height: 0.9,
                color: [1.0, 0.93, 0.82],
                intensity: 24.0,
                lumens: None,
                nits: None,
                temperature_k: None,
                range: None,
                cast_shadow: true,
                shadow_priority: None,
                visible: true,
            }],
            objects: vec![
                Object3dSpec::Parametric {
                    shape: vstruc_core::ParametricShape3d::BeveledBox {
                        size: [2.4, 0.14, 1.8],
                        bevel: 0.02,
                        uv_per_meter: 1.0,
                        weighted_normals: true,
                    },
                    pos: [0.0, 0.35, 0.0],
                    rot_deg: [0.0; 3],
                    scale: [1.0; 3],
                    keyframes: Vec::new(),
                    instances: Vec::new(),
                    material: vstruc_core::Material3dSpec {
                        procedural: Some(vstruc_core::ProceduralMaterialKind::PolishedMarble),
                        ..Default::default()
                    },
                    cast_shadow: true,
                    world_opts: Default::default(),
                },
                Object3dSpec::Primitive {
                    kind: Primitive3dKind::Sphere,
                    pos: [-0.28, 0.67, 0.08],
                    rot_deg: [0.0; 3],
                    scale: [0.5, 0.5, 0.5],
                    keyframes: Vec::new(),
                    instances: Vec::new(),
                    material: vstruc_core::Material3dSpec {
                        shading_model: vstruc_core::ShadingModel3d::ClearcoatGlass,
                        base_color: [0.96, 0.78, 0.52, 1.0],
                        roughness: 0.03,
                        ior: 1.52,
                        transmission: 0.96,
                        absorption_distance: 0.30,
                        ..Default::default()
                    },
                    cast_shadow: true,
                    world_opts: Default::default(),
                },
                Object3dSpec::Parametric {
                    shape: vstruc_core::ParametricShape3d::Lathe {
                        profile: vec![
                            [0.0, 0.0],
                            [0.10, 0.0],
                            [0.16, 0.18],
                            [0.11, 0.38],
                            [0.06, 0.48],
                        ],
                        segments: 48,
                        profile_subdivisions: 2,
                        close_caps: true,
                    },
                    pos: [0.36, 0.42, -0.10],
                    rot_deg: [0.0; 3],
                    scale: [1.0; 3],
                    keyframes: Vec::new(),
                    instances: Vec::new(),
                    material: vstruc_core::Material3dSpec {
                        base_color: [0.76, 0.36, 0.24, 1.0],
                        roughness: 0.28,
                        clearcoat: 0.9,
                        clearcoat_roughness: 0.06,
                        ..Default::default()
                    },
                    cast_shadow: true,
                    world_opts: Default::default(),
                },
            ],
            pathtrace: vstruc_core::Pathtrace3dSpec {
                spp: Some(12),
                max_bounces: 6,
                firefly_clamp: 12.0,
                denoise: true,
                ..Default::default()
            },
            ..Default::default()
        };

        let prep_dn = engine
            .prepare_scene(&spec, Path::new("."))
            .expect("prep pt denoised");
        let f_a = engine
            .render_frame(
                &prep_dn,
                FrameRenderRequest {
                    width: 256,
                    height: 144,
                    progress: 0.0,
                    time_sec: 0.0,
                    quality_override: None,
                },
            )
            .expect("pt render a");
        let f_b = engine
            .render_frame(
                &prep_dn,
                FrameRenderRequest {
                    width: 256,
                    height: 144,
                    progress: 0.0,
                    time_sec: 0.0,
                    quality_override: None,
                },
            )
            .expect("pt render b");
        assert_eq!(
            f_a, f_b,
            "M4 path tracer must be 100% deterministic for identical seed/frame"
        );

        // Compare raw vs À-Trous denoised output
        spec.pathtrace.denoise = false;
        let prep_raw = engine
            .prepare_scene(&spec, Path::new("."))
            .expect("prep pt raw");
        let f_raw = engine
            .render_frame(
                &prep_raw,
                FrameRenderRequest {
                    width: 256,
                    height: 144,
                    progress: 0.0,
                    time_sec: 0.0,
                    quality_override: None,
                },
            )
            .expect("pt render raw");
        assert_ne!(
            f_a, f_raw,
            "À-Trous denoiser should visibly smooth raw Monte Carlo variance"
        );

        let mean_luma: f64 = f_a
            .chunks_exact(4)
            .map(|px| 0.2126 * px[0] as f64 + 0.7152 * px[1] as f64 + 0.0722 * px[2] as f64)
            .sum::<f64>()
            / (256.0 * 144.0);
        assert!(
            mean_luma > 15.0 && mean_luma < 240.0,
            "path traced glass + marble scene should be well-exposed, got mean_luma={mean_luma:.2}"
        );
    }

    #[test]
    fn pathtrace_backend_renders_existing_studio_showcase_cleanly() {
        let mut engine = Render3dEngine::new().expect("gpu init");
        let spec = Scene3dLayerSpec {
            backend: Render3dBackendKind::PathTrace,
            quality: Quality3dPreset::Preview,
            world_preset: Some("studio_showcase".into()),
            environment: Environment3dSpec {
                sky: SkyPreset3d::GoldenHour,
                fog_density: 0.0,
                ..Default::default()
            },
            camera: Camera3dSpec {
                pos: [2.2, 1.75, 4.4],
                target: [0.0, 1.05, 0.0],
                ..Default::default()
            },
            pathtrace: vstruc_core::Pathtrace3dSpec {
                spp: Some(8),
                max_bounces: 5,
                firefly_clamp: 12.0,
                denoise: true,
                ..Default::default()
            },
            ..Default::default()
        };
        let prep = engine
            .prepare_scene(&spec, Path::new("."))
            .expect("prep studio pt");
        let img = engine
            .render_frame(
                &prep,
                FrameRenderRequest {
                    width: 256,
                    height: 144,
                    progress: 0.5,
                    time_sec: 1.5,
                    quality_override: None,
                },
            )
            .expect("render studio pt");
        assert_eq!(img.len(), 256 * 144 * 4);
        let mean_luma: f64 = img
            .chunks_exact(4)
            .map(|px| 0.2126 * px[0] as f64 + 0.7152 * px[1] as f64 + 0.0722 * px[2] as f64)
            .sum::<f64>()
            / (256.0 * 144.0);
        assert!(
            mean_luma > 12.0 && mean_luma < 235.0,
            "studio_showcase under pathtrace should be cleanly exposed, got mean_luma={mean_luma:.2}"
        );
    }

    #[test]
    fn m5_shared_world_cache_vfx_and_packed_snow_render_across_both_backends() {
        use vstruc_core::{Light3dSpec, Material3dSpec, ProceduralMaterialKind, SceneVfx3dSpec};

        let mut engine = Render3dEngine::new().expect("gpu init");
        let shared_objs = vec![Object3dSpec::Primitive {
            kind: Primitive3dKind::Plane,
            pos: [0.0, 0.0, 0.0],
            rot_deg: [0.0, 0.0, 0.0],
            scale: [30.0, 1.0, 30.0],
            keyframes: Vec::new(),
            instances: Vec::new(),
            material: Material3dSpec {
                procedural: Some(ProceduralMaterialKind::PackedSnow),
                uv_scale: 4.0,
                ..Default::default()
            },
            cast_shadow: false,
            world_opts: Default::default(),
        }];

        let base_spec = Scene3dLayerSpec {
            backend: Render3dBackendKind::RasterPbr,
            quality: Quality3dPreset::Preview,
            world_id: Some("m5_snow_test_world".into()),
            world_preset: None,
            environment: Environment3dSpec {
                sky: SkyPreset3d::NightOvercast,
                fog_density: 0.015,
                starfield_intensity: 0.9,
                aurora_intensity: 0.75,
                lightning_intensity: 0.0,
                ..Default::default()
            },
            camera: Camera3dSpec {
                pos: [0.0, 2.0, 8.0],
                target: [0.0, 1.8, -4.0],
                ..Default::default()
            },
            lights: vec![Light3dSpec::Point {
                pos: [0.0, 3.0, 2.0],
                color: [1.0, 0.78, 0.48],
                color_end: None,
                intensity: 45.0,
                lumens: None,
                candela: None,
                temperature_k: None,
                radius: None,
                range: 18.0,
                cast_shadow: false,
                ies_profile: None,
                shadow_priority: None,
                flicker: 0.0,
            }],
            world_objects: shared_objs.clone(),
            objects: Vec::new(),
            vfx: Vec::new(),
            ..Default::default()
        };

        // Shot 1 (no VFX) -> populates shared world cache
        let prep1 = engine
            .prepare_scene(&base_spec, Path::new("."))
            .expect("prep shot 1");
        assert_eq!(engine.world_cache_hits(), 0);
        let frame_no_vfx = engine
            .render_frame(
                &prep1,
                FrameRenderRequest {
                    width: 256,
                    height: 144,
                    progress: 0.0,
                    time_sec: 1.0,
                    quality_override: Some(Quality3dPreset::Preview),
                },
            )
            .expect("render raster without vfx");

        // Shot 2 (same world_id + snowfall + smoke + embers + ground_mist) -> MUST hit SharedWorldCache!
        let mut vfx_spec = base_spec.clone();
        vfx_spec.vfx = vec![
            SceneVfx3dSpec::Snowfall {
                density: 1.2,
                size: 0.06,
                wind: [0.8, -1.6, 0.2],
                turbulence: 1.0,
                color: [0.95, 0.98, 1.0],
                volume_radius: 16.0,
            },
            SceneVfx3dSpec::Smoke {
                pos: [0.0, 0.5, 0.0],
                emit_radius: 0.4,
                rise_height: 5.0,
                rise_speed: 0.9,
                spread: 1.8,
                wind: [0.4, 0.0, 0.0],
                color: [0.78, 0.84, 0.92],
                opacity: 0.45,
                particle_size: 1.2,
                count: 48,
            },
            SceneVfx3dSpec::Embers {
                pos: [0.0, 1.2, 2.0],
                spread_radius: 2.5,
                height: 3.0,
                rise_speed: 0.4,
                color: [1.0, 0.65, 0.22],
                intensity: 8.0,
                size: 0.08,
                count: 120,
                pulse_speed: 2.0,
            },
            SceneVfx3dSpec::GroundMist {
                height: 0.35,
                thickness: 0.8,
                radius: 8.0,
                center: [0.0, 0.0, 0.0],
                color: [0.65, 0.78, 0.95],
                opacity: 0.30,
                drift_speed: 0.4,
            },
        ];
        let prep2 = engine
            .prepare_scene(&vfx_spec, Path::new("."))
            .expect("prep shot 2");
        assert_eq!(
            engine.world_cache_hits(),
            1,
            "second shot sharing world_id must reuse Arc<PreparedWorld>"
        );
        let frame_with_vfx = engine
            .render_frame(
                &prep2,
                FrameRenderRequest {
                    width: 256,
                    height: 144,
                    progress: 0.0,
                    time_sec: 1.0,
                    quality_override: Some(Quality3dPreset::Preview),
                },
            )
            .expect("render raster with vfx");
        assert_ne!(
            frame_no_vfx, frame_with_vfx,
            "3D VFX particles should visibly composite into raster_pbr HDR output"
        );

        // Shot 3: PathTrace backend with the exact same VFX + aurora + starfield
        let mut pt_spec = vfx_spec.clone();
        pt_spec.backend = Render3dBackendKind::PathTrace;
        pt_spec.pathtrace = vstruc_core::Pathtrace3dSpec {
            spp: Some(4),
            max_bounces: 4,
            firefly_clamp: 12.0,
            denoise: true,
            ..Default::default()
        };
        let prep3 = engine
            .prepare_scene(&pt_spec, Path::new("."))
            .expect("prep pathtrace vfx");
        let frame_pt_vfx = engine
            .render_frame(
                &prep3,
                FrameRenderRequest {
                    width: 256,
                    height: 144,
                    progress: 0.0,
                    time_sec: 2.5,
                    quality_override: Some(Quality3dPreset::Preview),
                },
            )
            .expect("render pathtrace with vfx");
        assert_eq!(frame_pt_vfx.len(), 256 * 144 * 4);
    }

    #[test]
    fn m5_proximity_light_culling_keeps_directional_and_nearest_32() {
        use crate::scene::select_active_lights;
        use vstruc_core::Light3dSpec;

        let mut lights = vec![Light3dSpec::Directional {
            direction: [0.0, -1.0, 0.0],
            color: [1.0, 1.0, 1.0],
            intensity: 2.0,
            lux: None,
            temperature_k: None,
            angular_diameter_deg: None,
            cast_shadow: true,
            shadow_priority: None,
        }];
        for i in 0..50 {
            lights.push(Light3dSpec::Point {
                pos: [0.0, 2.0, -(i as f32) * 3.0],
                color: [1.0, 0.8, 0.5],
                color_end: None,
                intensity: 25.0,
                lumens: None,
                candela: None,
                temperature_k: None,
                radius: None,
                range: 15.0,
                cast_shadow: false,
                ies_profile: None,
                shadow_priority: None,
                flicker: 0.0,
            });
        }
        let chosen = select_active_lights(
            &lights,
            glam::Vec3::new(0.0, 2.0, 0.0),
            glam::Vec3::NEG_Z,
            32,
        );
        assert_eq!(chosen.len(), 32);
        assert!(matches!(chosen[0], Light3dSpec::Directional { .. }));
    }

    #[test]
    fn m6_cube_lut_parser_and_cinema_looks_render_distinctly_across_both_backends() {
        use crate::look::{parse_cube_lut_str, resolve_effective_post};
        use vstruc_core::{CinemaLookPreset, Post3dSpec};

        // 1. Validate Adobe/DaVinci .cube 3D LUT parsing (2^3 synthetic warm-shift LUT)
        let cube_src = "\
TITLE \"Synthetic Warm Shift\"
LUT_3D_SIZE 2
DOMAIN_MIN 0.0 0.0 0.0
DOMAIN_MAX 1.0 1.0 1.0
0.05 0.02 0.00
1.00 0.05 0.00
0.05 0.95 0.02
1.00 0.98 0.05
0.02 0.02 0.85
0.95 0.08 0.88
0.08 0.92 0.90
1.00 0.96 0.92
";
        let parsed = parse_cube_lut_str(cube_src).expect("valid .cube LUT");
        assert_eq!(parsed.size, 2);
        assert_eq!(parsed.rgba8.len(), 8 * 4);

        // 2. Validate smooth interpolation across post -> post_end
        let p_start = Post3dSpec {
            look: CinemaLookPreset::NordicWinter,
            ..Default::default()
        };
        let p_end = Post3dSpec {
            look: CinemaLookPreset::Kodak2383,
            ..Default::default()
        };
        let mid = resolve_effective_post(&p_start, Some(&p_end), 0.5, false);
        assert!(
            mid.halation_intensity > 0.15,
            "midway transition should carry halation"
        );
        assert!(
            mid.aerial_density > 0.05,
            "midway transition should carry aerial depth"
        );

        // 3. Render real GPU frames comparing Neutral vs BladeRunner (anamorphic + halation + teal-orange) vs Kodak2383
        let mut engine = Render3dEngine::new().expect("gpu init");
        let mut spec = Scene3dLayerSpec {
            backend: Render3dBackendKind::RasterPbr,
            quality: Quality3dPreset::Preview,
            world_preset: Some("rainy_alley_2008".into()),
            camera: Camera3dSpec {
                pos: [0.0, 1.65, 11.0],
                target: [0.0, 1.8, -6.0],
                ..Default::default()
            },
            ..Default::default()
        };
        let prep_neutral = engine
            .prepare_scene(&spec, Path::new("."))
            .expect("prep neutral");
        let f_neutral = engine
            .render_frame(
                &prep_neutral,
                FrameRenderRequest {
                    width: 256,
                    height: 144,
                    progress: 0.0,
                    time_sec: 1.0,
                    quality_override: Some(Quality3dPreset::Preview),
                },
            )
            .expect("render neutral");

        spec.post = Post3dSpec {
            look: CinemaLookPreset::BladeRunner,
            ..Default::default()
        };
        let prep_br = engine
            .prepare_scene(&spec, Path::new("."))
            .expect("prep blade_runner");
        let f_br = engine
            .render_frame(
                &prep_br,
                FrameRenderRequest {
                    width: 256,
                    height: 144,
                    progress: 0.0,
                    time_sec: 1.0,
                    quality_override: Some(Quality3dPreset::Preview),
                },
            )
            .expect("render blade_runner");
        assert_ne!(
            f_neutral, f_br,
            "BladeRunner look preset (teal-orange + anamorphic + halation) must visibly grade raster output"
        );

        // 4. Verify PathTrace backend with Kodak2383 + Halation + Pro-Mist + Film Grain
        let pt_spec = Scene3dLayerSpec {
            backend: Render3dBackendKind::PathTrace,
            quality: Quality3dPreset::Preview,
            world_preset: Some("studio_showcase".into()),
            camera: Camera3dSpec {
                pos: [2.2, 1.75, 4.4],
                target: [0.0, 1.05, 0.0],
                ..Default::default()
            },
            post: Post3dSpec {
                look: CinemaLookPreset::Kodak2383,
                ..Default::default()
            },
            pathtrace: vstruc_core::Pathtrace3dSpec {
                spp: Some(4),
                max_bounces: 4,
                firefly_clamp: 12.0,
                denoise: true,
                ..Default::default()
            },
            ..Default::default()
        };
        let prep_pt = engine
            .prepare_scene(&pt_spec, Path::new("."))
            .expect("prep pt kodak");
        let f_pt = engine
            .render_frame(
                &prep_pt,
                FrameRenderRequest {
                    width: 256,
                    height: 144,
                    progress: 0.0,
                    time_sec: 1.0,
                    quality_override: Some(Quality3dPreset::Preview),
                },
            )
            .expect("render pt kodak");
        assert_eq!(f_pt.len(), 256 * 144 * 4);
    }

    #[test]
    fn m7_photorealism_materials_wet_glass_refraction_and_ssgi() {
        use crate::material::generate_procedural_pbr;
        use vstruc_core::{
            Camera3dSpec, Environment3dSpec, Light3dSpec, Material3dSpec, Object3dSpec,
            Primitive3dKind, ProceduralMaterialKind, Quality3dPreset, Render3dBackendKind,
            Scene3dLayerSpec, ShadingModel3d,
        };

        // 1. Verify all 8 new M7 procedural PBR presets generate crisp non-flat normals & albedo
        let new_kinds = [
            ProceduralMaterialKind::CeramicMosaicTile,
            ProceduralMaterialKind::PaintedCastIron,
            ProceduralMaterialKind::CorrugatedMetal,
            ProceduralMaterialKind::GranitePaver,
            ProceduralMaterialKind::VinylGrooves,
            ProceduralMaterialKind::TactileFabric,
            ProceduralMaterialKind::CrackedPlaster,
            ProceduralMaterialKind::BrushedBrass,
            ProceduralMaterialKind::WalnutFurniture,
        ];
        for kind in new_kinds {
            let mat = generate_procedural_pbr(kind, 128);
            assert_eq!(mat.albedo_tex.width, 128);
            assert_eq!(mat.normal_tex.width, 128);
            let non_flat = mat
                .normal_tex
                .rgba
                .chunks_exact(4)
                .filter(|px| (px[0] as i32 - 128).abs() > 2 || (px[1] as i32 - 128).abs() > 2)
                .count();
            assert!(
                non_flat > 200,
                "M7 procedural material {:?} should have real normal relief",
                kind
            );
        }

        // 2. Verify M7 Forward Refractive Wet Glass Pass in `raster_pbr` truly transmits background color!
        let mut engine = Render3dEngine::new().expect("gpu init");
        let spec = Scene3dLayerSpec {
            backend: Render3dBackendKind::RasterPbr,
            quality: Quality3dPreset::Standard,
            environment: Environment3dSpec {
                rain_intensity: 0.9,
                rain_ripples: 0.9,
                ibl_intensity: 0.5,
                fog_density: 0.0,
                ..Default::default()
            },
            camera: Camera3dSpec {
                pos: [0.0, 0.0, 3.2],
                target: [0.0, 0.0, 0.0],
                ..Default::default()
            },
            lights: vec![Light3dSpec::Point {
                pos: [1.5, 1.5, 2.5],
                color: [1.0, 0.95, 0.9],
                color_end: None,
                intensity: 10.0,
                lumens: None,
                candela: None,
                temperature_k: None,
                radius: None,
                range: 15.0,
                cast_shadow: false,
                ies_profile: None,
                shadow_priority: None,
                flicker: 0.0,
            }],
            objects: vec![
                // Bright red emissive backdrop behind glass
                Object3dSpec::Primitive {
                    kind: Primitive3dKind::Box,
                    pos: [0.0, 0.0, -1.5],
                    rot_deg: [0.0, 0.0, 0.0],
                    scale: [6.0, 4.0, 0.1],
                    keyframes: vec![],
                    instances: vec![],
                    material: Material3dSpec {
                        base_color: [1.0, 0.05, 0.05, 1.0],
                        emissive: [1.0, 0.04, 0.04],
                        emissive_strength: 3.5,
                        ..Default::default()
                    },
                    cast_shadow: false,
                    world_opts: Default::default(),
                },
                // Wet refractive clear glass pane directly in front of camera
                Object3dSpec::Primitive {
                    kind: Primitive3dKind::Box,
                    pos: [0.0, 0.0, 0.6],
                    rot_deg: [0.0, 0.0, 0.0],
                    scale: [4.0, 3.0, 0.04],
                    keyframes: vec![],
                    instances: vec![],
                    material: Material3dSpec {
                        shading_model: ShadingModel3d::ClearcoatGlass,
                        base_color: [0.92, 0.96, 1.0, 1.0],
                        roughness: 0.04,
                        ior: 1.5,
                        transmission: 0.92,
                        clearcoat: 1.0,
                        ..Default::default()
                    },
                    cast_shadow: false,
                    world_opts: Default::default(),
                },
            ],
            ..Default::default()
        };
        let prep = engine
            .prepare_scene(&spec, Path::new("."))
            .expect("prep wet glass");
        let rgba = engine
            .render_frame(
                &prep,
                FrameRenderRequest {
                    width: 160,
                    height: 90,
                    progress: 0.0,
                    time_sec: 1.2,
                    quality_override: Some(Quality3dPreset::Standard),
                },
            )
            .expect("render wet glass");
        // Center pixel MUST transmit the red backdrop strongly (R >> G, B), proving it is NOT an opaque slab!
        let cx = 80usize;
        let cy = 45usize;
        let idx = (cy * 160 + cx) * 4;
        let (r, g, b) = (rgba[idx], rgba[idx + 1], rgba[idx + 2]);
        assert!(
            r > 130 && r > g.saturating_add(50) && r > b.saturating_add(50),
            "Wet glass pane must refract & transmit crimson backdrop cleanly, got RGB=({r},{g},{b})"
        );
    }

    #[test]
    fn m8_raster_and_pathtrace_aov_diagnostics_are_deterministic_and_non_empty() {
        use vstruc_core::{
            CinemaLookPreset, Material3dSpec, Object3dSpec, Post3dSpec, Primitive3dKind,
        };

        let mut engine = Render3dEngine::new().expect("gpu init");
        let base_objects = vec![
            Object3dSpec::Primitive {
                kind: Primitive3dKind::Plane,
                pos: [0.0, 0.0, 0.0],
                rot_deg: [0.0, 0.0, 0.0],
                scale: [8.0, 1.0, 8.0],
                keyframes: vec![],
                instances: vec![],
                material: Material3dSpec {
                    base_color: [0.65, 0.62, 0.58, 1.0],
                    roughness: 0.72,
                    ..Default::default()
                },
                cast_shadow: true,
                world_opts: Default::default(),
            },
            Object3dSpec::Primitive {
                kind: Primitive3dKind::Sphere,
                pos: [0.0, 0.65, 0.0],
                rot_deg: [0.0, 0.0, 0.0],
                scale: [1.3, 1.3, 1.3],
                keyframes: vec![],
                instances: vec![],
                material: Material3dSpec {
                    base_color: [0.85, 0.25, 0.18, 1.0],
                    roughness: 0.24,
                    metallic: 0.15,
                    ..Default::default()
                },
                cast_shadow: true,
                world_opts: Default::default(),
            },
        ];

        let diag_req = FrameDiagnosticRequest::from_aovs(AovKind::all().to_vec());
        for backend in [
            Render3dBackendKind::RasterPbr,
            Render3dBackendKind::PathTrace,
        ] {
            let mut spec = Scene3dLayerSpec {
                backend,
                quality: Quality3dPreset::Preview,
                world_preset: None,
                environment: Environment3dSpec {
                    sky: SkyPreset3d::StudioNeutral,
                    fog_density: 0.0,
                    ..Default::default()
                },
                camera: Camera3dSpec {
                    pos: [0.0, 1.2, 3.6],
                    target: [0.0, 0.6, 0.0],
                    ..Default::default()
                },
                objects: base_objects.clone(),
                post: Post3dSpec {
                    look: CinemaLookPreset::WongKarWai,
                    look_strength: 1.0,
                    halation_intensity: 0.4,
                    ..Default::default()
                },
                ..Default::default()
            };
            spec.pathtrace.spp = Some(4);

            let prep = engine
                .prepare_scene(&spec, Path::new("."))
                .expect("prepare");
            let rep = prep.resource_report("m8_smoke", Some("s01".into()));
            assert!(rep.mesh_count >= 2);
            assert!(rep.triangle_count > 100);
            assert!(!rep.ibl.use_hdri);

            let req = FrameRenderRequest {
                width: 128,
                height: 72,
                progress: 0.0,
                time_sec: 0.5,
                quality_override: Some(Quality3dPreset::Preview),
            };
            let d1 = engine
                .render_frame_diagnosed(&prep, req, &diag_req)
                .expect("diag render 1");
            let d2 = engine
                .render_frame_diagnosed(&prep, req, &diag_req)
                .expect("diag render 2");
            let regular = engine.render_frame(&prep, req).expect("regular render");

            let bp1 = d1.beauty_post.as_ref().expect("beauty_post");
            let bn1 = d1.beauty_neutral.as_ref().expect("beauty_neutral");
            assert_eq!(
                bp1,
                d2.beauty_post.as_ref().unwrap(),
                "{backend:?} deterministic beauty_post"
            );
            assert_eq!(
                bn1,
                d2.beauty_neutral.as_ref().unwrap(),
                "{backend:?} deterministic beauty_neutral"
            );
            assert_eq!(
                bp1, &regular,
                "{backend:?} beauty_post must match regular render_frame"
            );
            assert_ne!(
                bp1, bn1,
                "{backend:?} neutral beauty must differ from WongKarWai graded beauty"
            );

            for aov in [
                AovKind::Albedo,
                AovKind::Normal,
                AovKind::Roughness,
                AovKind::Depth,
            ] {
                let buf = d1.aovs.get(&aov).expect("missing requested AOV");
                assert_eq!(buf.len(), 128 * 72 * 4);
                let non_zero = buf
                    .chunks_exact(4)
                    .filter(|p| p[0] > 0 || p[1] > 0 || p[2] > 0)
                    .count();
                assert!(
                    non_zero > 50,
                    "{backend:?} AOV {aov:?} should contain non-black pixels, got {non_zero}"
                );
            }
        }
    }

    #[test]
    fn m9_ibl_quality_presets_and_asset_inspection_work_end_to_end() {
        let workspace_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap();
        let catalog_path = workspace_root.join("assets/catalog.yaml");
        let hdri_path = workspace_root.join("assets/hdri/studio_daylight_2k.hdr");
        assert!(catalog_path.exists(), "starter catalog.yaml should exist");
        assert!(
            hdri_path.exists(),
            "starter studio_daylight_2k.hdr should exist"
        );

        // 1. Inspect starter catalog at Cinema (all OK) vs Preview (2K PBR over_budget)
        let cinema_rep =
            inspect_asset_catalog(&catalog_path, Quality3dPreset::Cinema).expect("inspect cinema");
        assert!(
            !cinema_rep.has_failures,
            "starter catalog should have 0 errors/missing"
        );
        assert_eq!(
            cinema_rep.summary.ok, 3,
            "all 3 starter calibration assets must be OK at Cinema"
        );

        let preview_rep = inspect_asset_catalog(&catalog_path, Quality3dPreset::Preview)
            .expect("inspect preview");
        assert_eq!(
            preview_rep.summary.over_budget, 1,
            "2K calibration_pbr_2k must be flagged over_budget under Preview (1024px budget)"
        );

        // 2. Missing file in catalog must report Missing + has_failures == true
        let tmp_dir = std::env::temp_dir().join("vstruc_m9_inspect_missing");
        let _ = std::fs::create_dir_all(&tmp_dir);
        let bad_cat = tmp_dir.join("bad_catalog.yaml");
        std::fs::write(
            &bad_cat,
            "version: 1\nassets:\n  ghost_model:\n    kind: model\n    path: does_not_exist.glb\n    license: CC0\n",
        )
        .unwrap();
        let bad_rep =
            inspect_asset_catalog(&bad_cat, Quality3dPreset::Standard).expect("inspect bad");
        assert!(bad_rep.has_failures);
        assert_eq!(bad_rep.summary.missing, 1);

        // 3. IBL quality tiers genuinely scale env/prefilter cubemap resolution & report HDRI dimensions
        let mut engine = Render3dEngine::new().expect("gpu init");
        let make_spec = |q: Quality3dPreset| Scene3dLayerSpec {
            quality: q,
            world_preset: None,
            environment: Environment3dSpec {
                hdri_path: Some(hdri_path.clone()),
                ..Default::default()
            },
            ..Default::default()
        };
        let p_prev = engine
            .prepare_scene(&make_spec(Quality3dPreset::Preview), workspace_root)
            .expect("prep preview hdri");
        let p_cin = engine
            .prepare_scene(&make_spec(Quality3dPreset::Cinema), workspace_root)
            .expect("prep cinema hdri");
        assert!(p_prev.ibl().report.use_hdri);
        assert_eq!(p_prev.ibl().report.source_width, 2048);
        assert_eq!(p_prev.ibl().report.source_height, 1024);
        assert_eq!(p_prev.ibl().report.env_size, 256);
        assert_eq!(p_prev.ibl().report.prefilter_size, 128);
        assert_eq!(p_prev.ibl().report.prefilter_mips, 5);
        assert_eq!(p_cin.ibl().report.env_size, 1024);
        assert_eq!(p_cin.ibl().report.prefilter_size, 512);
        assert_eq!(p_cin.ibl().report.prefilter_mips, 7);
    }

    #[test]
    fn m10_weighted_normals_and_rounded_frame_produce_clean_manifold_meshes() {
        let bb = crate::mesh::build_parametric_mesh(&vstruc_core::ParametricShape3d::BeveledBox {
            size: [1.2, 0.8, 0.4],
            bevel: 0.03,
            uv_per_meter: 1.0,
            weighted_normals: true,
        });
        assert!(bb.vertices.len() > 24);
        assert!(bb.indices.len() >= 36);
        for v in &bb.vertices {
            let n = glam::Vec3::from_array(v.normal);
            assert!(
                (n.length() - 1.0).abs() < 1e-3,
                "weighted normal must be unit length, got {:?}",
                v.normal
            );
        }

        let rf =
            crate::mesh::build_parametric_mesh(&vstruc_core::ParametricShape3d::RoundedFrame {
                width: 1.2,
                height: 1.5,
                depth: 0.14,
                border: 0.08,
                bevel: 0.01,
                uv_per_meter: 1.0,
            });
        assert!(rf.indices.len() >= 144);
        assert!((rf.aabb_max.x - rf.aabb_min.x - 1.2).abs() < 0.02);
        assert!((rf.aabb_max.y - rf.aabb_min.y - 1.5).abs() < 0.02);
    }

    #[test]
    fn m11_vertex_curvature_and_cavity_bake_distinguishes_convex_edges_and_concave_creases() {
        // 1. Convex beveled box: bevel/corner vertices must bake strong R (convex curvature) and near-zero G (cavity)
        let bb = crate::mesh::make_beveled_box(1.0, 0.8, 0.6, 0.04, 1.0);
        let max_convex = bb
            .vertices
            .iter()
            .map(|v| v.color[0])
            .fold(0.0f32, f32::max);
        let max_cavity_box = bb
            .vertices
            .iter()
            .map(|v| v.color[1])
            .fold(0.0f32, f32::max);
        assert!(
            max_convex > 0.35,
            "beveled box edges must bake convex curvature R > 0.35, got {max_convex}"
        );
        assert!(
            max_cavity_box < 0.05,
            "convex beveled box must not bake concave cavity, got {max_cavity_box}"
        );

        // 2. Concave L-corner (floor y=0, z in [0..2] + back wall z=0, y in [0..2]) with subdivided interior:
        //    Crease vertices along (x, 0, 0) must bake strong G (cavity) while flat interior vertices stay near 0!
        use crate::mesh::{CpuMesh, Vertex3d};
        use glam::{Vec2, Vec3, Vec4};
        let mut verts = Vec::new();
        let mut idxs = Vec::new();
        let t_x = Vec4::new(1.0, 0.0, 0.0, 1.0);
        // Helper to add a 2x2 grid quad patch
        let mut add_quad = |p00: Vec3, p10: Vec3, p11: Vec3, p01: Vec3, n: Vec3| {
            let b = verts.len() as u32;
            verts.push(Vertex3d::simple(p00, n, t_x, Vec2::new(0.0, 0.0)));
            verts.push(Vertex3d::simple(p10, n, t_x, Vec2::new(1.0, 0.0)));
            verts.push(Vertex3d::simple(p11, n, t_x, Vec2::new(1.0, 1.0)));
            verts.push(Vertex3d::simple(p01, n, t_x, Vec2::new(0.0, 1.0)));
            idxs.extend_from_slice(&[b, b + 1, b + 2, b, b + 2, b + 3]);
        };
        // Floor (+Y normal): 2x2 quads covering x in [-1..1], z in [0..2]
        for ix in 0..2 {
            let x0 = -1.0 + ix as f32;
            let x1 = x0 + 1.0;
            for iz in 0..2 {
                let z0 = iz as f32;
                let z1 = z0 + 1.0;
                add_quad(
                    Vec3::new(x0, 0.0, z1),
                    Vec3::new(x1, 0.0, z1),
                    Vec3::new(x1, 0.0, z0),
                    Vec3::new(x0, 0.0, z0),
                    Vec3::Y,
                );
            }
        }
        // Wall (+Z normal): 2x2 quads covering x in [-1..1], y in [0..2] at z=0
        for ix in 0..2 {
            let x0 = -1.0 + ix as f32;
            let x1 = x0 + 1.0;
            for iy in 0..2 {
                let y0 = iy as f32;
                let y1 = y0 + 1.0;
                add_quad(
                    Vec3::new(x0, y0, 0.0),
                    Vec3::new(x1, y0, 0.0),
                    Vec3::new(x1, y1, 0.0),
                    Vec3::new(x0, y1, 0.0),
                    Vec3::Z,
                );
            }
        }
        let l_mesh = CpuMesh::from_parts("concave_l_corner", verts, idxs);
        let crease_cav: Vec<f32> = l_mesh
            .vertices
            .iter()
            .filter(|v| v.position[1].abs() < 1e-4 && v.position[2].abs() < 1e-4)
            .map(|v| v.color[1])
            .collect();
        let flat_interior_max = l_mesh
            .vertices
            .iter()
            .filter(|v| {
                (v.position[0]).abs() < 1e-4
                    && ((v.position[1].abs() < 1e-4 && (v.position[2] - 1.0).abs() < 1e-4)
                        || (v.position[2].abs() < 1e-4 && (v.position[1] - 1.0).abs() < 1e-4))
            })
            .map(|v| v.color[0].max(v.color[1]))
            .fold(0.0f32, f32::max);

        assert!(!crease_cav.is_empty());
        let min_crease_cav = crease_cav.iter().copied().fold(1.0f32, f32::min);
        assert!(
            min_crease_cav > 0.45,
            "concave L-crease must bake cavity G > 0.45, got {min_crease_cav}"
        );
        assert!(
            flat_interior_max < 0.05,
            "flat interior face vertices must stay near 0 curvature/cavity, got {flat_interior_max}"
        );
    }

    #[test]
    fn m11_layered_surface_wear_dirt_wetness_and_alpha_decal_parity_across_backends() {
        use crate::diagnostics::{AovKind, FrameDiagnosticRequest};
        use vstruc_core::{
            Camera3dSpec, Environment3dSpec, Light3dSpec, Material3dSpec, Object3dSpec,
            Pathtrace3dSpec, Post3dSpec, Primitive3dKind, Render3dBackendKind, SkyPreset3d,
            SurfaceLayerPreset, SurfaceLayers3dSpec,
        };

        let mut engine = Render3dEngine::new().expect("gpu init");
        let tmp_dir = std::env::temp_dir().join("vstruc_m11_parity_test");
        let _ = std::fs::create_dir_all(&tmp_dir);

        // Generate a 64x64 RGBA cutout decal PNG: green opaque border, fully transparent center hole!
        let decal_path = tmp_dir.join("cutout_frame.png");
        let mut decal_img = image::RgbaImage::new(64, 64);
        for y in 0..64 {
            for x in 0..64 {
                let border = x < 10 || x >= 54 || y < 10 || y >= 54;
                let px = if border {
                    image::Rgba([40, 220, 60, 255])
                } else {
                    image::Rgba([40, 220, 60, 0])
                };
                decal_img.put_pixel(x, y, px);
            }
        }
        decal_img.save(&decal_path).expect("save decal png");

        let make_slab_scene = |backend: Render3dBackendKind, wet: bool| Scene3dLayerSpec {
            backend,
            quality: Quality3dPreset::Preview,
            world_preset: None,
            pathtrace: Pathtrace3dSpec {
                spp: Some(4),
                max_bounces: 3,
                denoise: false,
                ..Default::default()
            },
            environment: Environment3dSpec {
                sky: SkyPreset3d::StudioNeutral,
                ibl_intensity: 0.85,
                fog_density: 0.0,
                volumetric_intensity: 0.0,
                ..Default::default()
            },
            post: Post3dSpec {
                bloom_intensity: 0.0,
                vignette: 0.0,
                film_grain: 0.0,
                ..Default::default()
            },
            camera: Camera3dSpec {
                pos: [0.0, 2.2, 0.01],
                target: [0.0, 0.0, 0.0],
                focal_length_mm: 35.0,
                ..Default::default()
            },
            lights: vec![Light3dSpec::Directional {
                direction: [-0.3, -1.0, -0.2],
                color: [1.0, 1.0, 1.0],
                intensity: 2.5,
                lux: None,
                temperature_k: None,
                angular_diameter_deg: None,
                cast_shadow: false,
                shadow_priority: None,
            }],
            objects: vec![Object3dSpec::Primitive {
                kind: Primitive3dKind::Plane,
                pos: [0.0, 0.0, 0.0],
                rot_deg: [0.0, 0.0, 0.0],
                scale: [6.0, 1.0, 6.0],
                keyframes: vec![],
                instances: vec![],
                cast_shadow: false,
                material: Material3dSpec {
                    base_color: [0.55, 0.55, 0.55, 1.0],
                    roughness: 0.86,
                    metallic: 0.0,
                    surface_preset: SurfaceLayerPreset::None,
                    layers: Some(SurfaceLayers3dSpec {
                        macro_albedo_var: Some(0.0),
                        macro_roughness_var: Some(0.0),
                        micro_normal_strength: Some(0.0),
                        micro_roughness_var: Some(0.0),
                        wetness: Some(if wet { 0.95 } else { 0.0 }),
                        puddle_strength: Some(if wet { 0.90 } else { 0.0 }),
                        puddle_level: Some(0.92),
                        porosity: Some(0.95),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                world_opts: Default::default(),
            }],
            ..Default::default()
        };

        let make_decal_scene = |backend: Render3dBackendKind| Scene3dLayerSpec {
            backend,
            quality: Quality3dPreset::Preview,
            world_preset: None,
            pathtrace: Pathtrace3dSpec {
                spp: Some(4),
                max_bounces: 3,
                denoise: false,
                ..Default::default()
            },
            environment: Environment3dSpec {
                sky: SkyPreset3d::StudioNeutral,
                ibl_intensity: 0.9,
                fog_density: 0.0,
                volumetric_intensity: 0.0,
                ..Default::default()
            },
            post: Post3dSpec {
                bloom_intensity: 0.0,
                vignette: 0.0,
                film_grain: 0.0,
                ..Default::default()
            },
            camera: Camera3dSpec {
                pos: [0.0, 0.0, 2.2],
                target: [0.0, 0.0, 0.0],
                focal_length_mm: 35.0,
                ..Default::default()
            },
            lights: vec![Light3dSpec::Directional {
                direction: [0.0, -0.2, -1.0],
                color: [1.0, 1.0, 1.0],
                intensity: 2.2,
                lux: None,
                temperature_k: None,
                angular_diameter_deg: None,
                cast_shadow: false,
                shadow_priority: None,
            }],
            objects: vec![
                // Solid bright red wall behind decal
                Object3dSpec::Primitive {
                    kind: Primitive3dKind::Box,
                    pos: [0.0, 0.0, -0.35],
                    rot_deg: [0.0, 0.0, 0.0],
                    scale: [4.0, 4.0, 0.2],
                    keyframes: vec![],
                    instances: vec![],
                    cast_shadow: false,
                    material: Material3dSpec {
                        base_color: [0.85, 0.05, 0.05, 1.0],
                        roughness: 0.7,
                        ..Default::default()
                    },
                    world_opts: Default::default(),
                },
                // Foreground alpha-cutout decal with transparent center hole
                Object3dSpec::Primitive {
                    kind: Primitive3dKind::Box,
                    pos: [0.0, 0.0, 0.10],
                    rot_deg: [0.0, 0.0, 0.0],
                    scale: [1.2, 1.2, 0.01],
                    keyframes: vec![],
                    instances: vec![],
                    cast_shadow: false,
                    material: Material3dSpec {
                        base_color: [1.0, 1.0, 1.0, 1.0],
                        roughness: 0.5,
                        alpha_cutoff: 0.5,
                        albedo_map: Some(decal_path.clone()),
                        ..Default::default()
                    },
                    world_opts: Default::default(),
                },
            ],
            ..Default::default()
        };

        let avg_center_luma = |rgba: &[u8], w: u32, h: u32| -> f32 {
            let mut sum = 0.0f32;
            let mut cnt = 0.0f32;
            for y in (h / 3)..(2 * h / 3) {
                for x in (w / 3)..(2 * w / 3) {
                    let i = ((y * w + x) * 4) as usize;
                    sum += (rgba[i] as f32 + rgba[i + 1] as f32 + rgba[i + 2] as f32) / 3.0;
                    cnt += 1.0;
                }
            }
            sum / cnt.max(1.0)
        };

        let mut wet_albs = Vec::new();
        let mut wet_rghs = Vec::new();
        for backend in [
            Render3dBackendKind::RasterPbr,
            Render3dBackendKind::PathTrace,
        ] {
            let dry_scene = engine
                .prepare_scene(&make_slab_scene(backend, false), &tmp_dir)
                .expect("prep dry");
            let wet_scene = engine
                .prepare_scene(&make_slab_scene(backend, true), &tmp_dir)
                .expect("prep wet");

            let render_req = FrameRenderRequest {
                width: 128,
                height: 128,
                time_sec: 0.5,
                progress: 0.0,
                quality_override: Some(Quality3dPreset::Preview),
            };
            let diag_req =
                FrameDiagnosticRequest::from_aovs(vec![AovKind::Albedo, AovKind::Roughness]);
            let dry_out = engine
                .render_frame_diagnosed(&dry_scene, render_req, &diag_req)
                .expect("render dry");
            let wet_out = engine
                .render_frame_diagnosed(&wet_scene, render_req, &diag_req)
                .expect("render wet");

            let dry_alb = avg_center_luma(&dry_out.aovs[&AovKind::Albedo], 128, 128);
            let wet_alb = avg_center_luma(&wet_out.aovs[&AovKind::Albedo], 128, 128);
            let dry_rgh = avg_center_luma(&dry_out.aovs[&AovKind::Roughness], 128, 128);
            let wet_rgh = avg_center_luma(&wet_out.aovs[&AovKind::Roughness], 128, 128);

            assert!(
                wet_alb < dry_alb * 0.84,
                "{backend:?}: porous wetness must darken albedo (dry={dry_alb:.1}, wet={wet_alb:.1})"
            );
            assert!(
                wet_rgh < dry_rgh * 0.45,
                "{backend:?}: wetness/puddle must sharply lower roughness (dry={dry_rgh:.1}, wet={wet_rgh:.1})"
            );
            wet_albs.push(wet_alb);
            wet_rghs.push(wet_rgh);

            // Verify Alpha-Cutout Decal pass-through: center pixel MUST see the red background wall!
            let decal_scene = engine
                .prepare_scene(&make_decal_scene(backend), &tmp_dir)
                .expect("prep decal");
            let decal_out = engine
                .render_frame_diagnosed(&decal_scene, render_req, &diag_req)
                .expect("render decal");
            let alb = &decal_out.aovs[&AovKind::Albedo];
            let ci = ((64 * 128 + 64) * 4) as usize;
            let (cr, cg, cb) = (alb[ci], alb[ci + 1], alb[ci + 2]);
            assert!(
                cr > 160 && cr > cg.saturating_mul(2) && cr > cb.saturating_mul(2),
                "{backend:?}: transparent decal center must reveal red wall behind it, got RGB=({cr},{cg},{cb})"
            );
        }
        assert!(
            (wet_albs[0] - wet_albs[1]).abs() < 12.0,
            "Raster and PathTrace wet albedo must match closely: raster={:.1}, pathtrace={:.1}",
            wet_albs[0],
            wet_albs[1]
        );
        assert!(
            (wet_rghs[0] - wet_rghs[1]).abs() < 12.0,
            "Raster and PathTrace wet roughness must match closely: raster={:.1}, pathtrace={:.1}",
            wet_rghs[0],
            wet_rghs[1]
        );
    }

    #[test]
    fn m12_point_light_cubemap_blocks_light_across_all_six_faces() {
        use vstruc_core::{
            Camera3dSpec, Environment3dSpec, Light3dSpec, Material3dSpec, Object3dSpec, Post3dSpec,
            Primitive3dKind, Render3dBackendKind, SkyPreset3d,
        };

        let mut engine = Render3dEngine::new().expect("gpu init");
        // Test all 6 cardinal directions: point light at origin, receiver wall at axis * 3.0,
        // camera at axis * 1.9 looking at receiver; compare unoccluded vs opaque blocker at axis * 1.2!
        let cases: [([f32; 3], [f32; 3], [f32; 3], [f32; 3], [f32; 3]); 6] = [
            // (receiver_pos, receiver_scale, blocker_pos, blocker_scale, cam_pos)
            (
                [3.0, 0.0, 0.0],
                [0.2, 4.0, 4.0],
                [1.1, 0.0, 0.0],
                [0.2, 3.0, 3.0],
                [1.75, 0.0, 0.0],
            ), // +X
            (
                [-3.0, 0.0, 0.0],
                [0.2, 4.0, 4.0],
                [-1.1, 0.0, 0.0],
                [0.2, 3.0, 3.0],
                [-1.75, 0.0, 0.0],
            ), // -X
            (
                [0.0, 3.0, 0.0],
                [4.0, 0.2, 4.0],
                [0.0, 1.1, 0.0],
                [3.0, 0.2, 3.0],
                [0.01, 1.75, 0.01],
            ), // +Y
            (
                [0.0, -3.0, 0.0],
                [4.0, 0.2, 4.0],
                [0.0, -1.1, 0.0],
                [3.0, 0.2, 3.0],
                [0.01, -1.75, 0.01],
            ), // -Y
            (
                [0.0, 0.0, 3.0],
                [4.0, 4.0, 0.2],
                [0.0, 0.0, 1.1],
                [3.0, 3.0, 0.2],
                [0.0, 0.0, 1.75],
            ), // +Z
            (
                [0.0, 0.0, -3.0],
                [4.0, 4.0, 0.2],
                [0.0, 0.0, -1.1],
                [3.0, 3.0, 0.2],
                [0.0, 0.0, -1.75],
            ), // -Z
        ];

        let avg_center_luma = |rgba: &[u8], w: usize, h: usize| -> f64 {
            let mut sum = 0.0;
            let mut n = 0.0;
            for y in (h / 3)..(2 * h / 3) {
                for x in (w / 3)..(2 * w / 3) {
                    let o = (y * w + x) * 4;
                    sum += 0.2126 * rgba[o] as f64
                        + 0.7152 * rgba[o + 1] as f64
                        + 0.0722 * rgba[o + 2] as f64;
                    n += 1.0;
                }
            }
            sum / n
        };

        for (face, (r_pos, r_scale, b_pos, b_scale, cam_pos)) in cases.iter().enumerate() {
            let make_spec = |with_blocker: bool| {
                let mut objs = vec![Object3dSpec::Primitive {
                    kind: Primitive3dKind::Box,
                    pos: *r_pos,
                    rot_deg: [0.0; 3],
                    scale: *r_scale,
                    keyframes: vec![],
                    instances: vec![],
                    cast_shadow: true,
                    material: Material3dSpec {
                        base_color: [0.85, 0.85, 0.85, 1.0],
                        roughness: 0.85,
                        ..Default::default()
                    },
                    world_opts: Default::default(),
                }];
                if with_blocker {
                    objs.push(Object3dSpec::Primitive {
                        kind: Primitive3dKind::Box,
                        pos: *b_pos,
                        rot_deg: [0.0; 3],
                        scale: *b_scale,
                        keyframes: vec![],
                        instances: vec![],
                        cast_shadow: true,
                        material: Material3dSpec {
                            base_color: [0.25, 0.25, 0.25, 1.0],
                            roughness: 0.85,
                            ..Default::default()
                        },
                        world_opts: Default::default(),
                    });
                }
                Scene3dLayerSpec {
                    backend: Render3dBackendKind::RasterPbr,
                    quality: Quality3dPreset::Standard,
                    world_preset: None,
                    environment: Environment3dSpec {
                        sky: SkyPreset3d::NightOvercast,
                        ibl_intensity: 0.0,
                        fog_density: 0.0,
                        volumetric_intensity: 0.0,
                        ..Default::default()
                    },
                    post: Post3dSpec {
                        bloom_intensity: 0.0,
                        vignette: 0.0,
                        gtao_intensity: 0.0,
                        ssr_intensity: 0.0,
                        ..Default::default()
                    },
                    camera: Camera3dSpec {
                        pos: *cam_pos,
                        target: *r_pos,
                        focal_length_mm: 35.0,
                        ..Default::default()
                    },
                    lights: vec![Light3dSpec::Point {
                        pos: [0.0, 0.0, 0.0],
                        color: [1.0, 1.0, 1.0],
                        color_end: None,
                        intensity: 0.0,
                        lumens: Some(2400.0),
                        candela: None,
                        temperature_k: Some(3200.0),
                        radius: Some(0.04),
                        range: 14.0,
                        cast_shadow: true,
                        ies_profile: None,
                        shadow_priority: None,
                        flicker: 0.0,
                    }],
                    objects: objs,
                    ..Default::default()
                }
            };

            let req = FrameRenderRequest {
                width: 96,
                height: 96,
                progress: 0.0,
                time_sec: 0.0,
                quality_override: Some(Quality3dPreset::Standard),
            };
            let prep_lit = engine
                .prepare_scene(&make_spec(false), Path::new("."))
                .expect("prep lit");
            let img_lit = engine.render_frame(&prep_lit, req).expect("render lit");
            let prep_occ = engine
                .prepare_scene(&make_spec(true), Path::new("."))
                .expect("prep occ");
            let img_occ = engine.render_frame(&prep_occ, req).expect("render occ");

            let lit_luma = avg_center_luma(&img_lit, 96, 96);
            let occ_luma = avg_center_luma(&img_occ, 96, 96);
            assert!(
                lit_luma > 70.0 && occ_luma < lit_luma * 0.15,
                "point cubemap face {face} must block opaque wall completely (lit={lit_luma:.1}, occ={occ_luma:.1})"
            );
        }
    }

    #[test]
    fn m12_door_open_vs_closed_and_physical_units_parity_across_backends() {
        use crate::diagnostics::{AovKind, FrameDiagnosticRequest};
        use vstruc_core::{
            Camera3dSpec, Environment3dSpec, Light3dSpec, Material3dSpec, Object3dSpec,
            Pathtrace3dSpec, Post3dSpec, Primitive3dKind, Render3dBackendKind, SkyPreset3d,
        };

        let mut engine = Render3dEngine::new().expect("gpu init");

        let make_room = |backend: Render3dBackendKind, door_open: bool| {
            let mut objs = vec![
                // Floor
                Object3dSpec::Primitive {
                    kind: Primitive3dKind::Plane,
                    pos: [0.0, 0.0, 0.0],
                    rot_deg: [0.0; 3],
                    scale: [12.0, 1.0, 10.0],
                    keyframes: vec![],
                    instances: vec![],
                    cast_shadow: true,
                    material: Material3dSpec {
                        base_color: [0.72, 0.72, 0.72, 1.0],
                        roughness: 0.85,
                        ..Default::default()
                    },
                    world_opts: Default::default(),
                },
                // Back wall
                Object3dSpec::Primitive {
                    kind: Primitive3dKind::Box,
                    pos: [0.0, 2.0, -3.0],
                    rot_deg: [0.0; 3],
                    scale: [12.0, 4.0, 0.25],
                    keyframes: vec![],
                    instances: vec![],
                    cast_shadow: true,
                    material: Material3dSpec {
                        base_color: [0.78, 0.78, 0.78, 1.0],
                        roughness: 0.85,
                        ..Default::default()
                    },
                    world_opts: Default::default(),
                },
                // Central dividing wall segments leaving a doorway at z in [-1.5..0.5]
                Object3dSpec::Primitive {
                    kind: Primitive3dKind::Box,
                    pos: [0.0, 2.0, 2.25],
                    rot_deg: [0.0; 3],
                    scale: [0.22, 4.0, 3.5],
                    keyframes: vec![],
                    instances: vec![],
                    cast_shadow: true,
                    material: Material3dSpec {
                        base_color: [0.55, 0.50, 0.48, 1.0],
                        roughness: 0.85,
                        ..Default::default()
                    },
                    world_opts: Default::default(),
                },
                Object3dSpec::Primitive {
                    kind: Primitive3dKind::Box,
                    pos: [0.0, 2.0, -2.25],
                    rot_deg: [0.0; 3],
                    scale: [0.22, 4.0, 1.5],
                    keyframes: vec![],
                    instances: vec![],
                    cast_shadow: true,
                    material: Material3dSpec {
                        base_color: [0.55, 0.50, 0.48, 1.0],
                        roughness: 0.85,
                        ..Default::default()
                    },
                    world_opts: Default::default(),
                },
            ];
            if !door_open {
                // Closed opaque door sealing the doorway z in [-1.5..0.5]
                objs.push(Object3dSpec::Primitive {
                    kind: Primitive3dKind::Box,
                    pos: [0.0, 2.0, -0.5],
                    rot_deg: [0.0; 3],
                    scale: [0.22, 4.0, 2.2],
                    keyframes: vec![],
                    instances: vec![],
                    cast_shadow: true,
                    material: Material3dSpec {
                        base_color: [0.42, 0.30, 0.22, 1.0],
                        roughness: 0.78,
                        ..Default::default()
                    },
                    world_opts: Default::default(),
                });
            }
            Scene3dLayerSpec {
                backend,
                quality: Quality3dPreset::Standard,
                world_preset: None,
                pathtrace: Pathtrace3dSpec {
                    spp: Some(12),
                    max_bounces: 4,
                    denoise: true,
                    ..Default::default()
                },
                environment: Environment3dSpec {
                    sky: SkyPreset3d::NightOvercast,
                    ibl_intensity: 0.02,
                    fog_density: 0.0,
                    volumetric_intensity: 0.0,
                    ..Default::default()
                },
                post: Post3dSpec {
                    bloom_intensity: 0.0,
                    vignette: 0.0,
                    gtao_intensity: 0.2,
                    ssr_intensity: 0.0,
                    ..Default::default()
                },
                // Camera positioned in RIGHT room looking at right room floor & back wall
                camera: Camera3dSpec {
                    pos: [2.2, 1.8, 3.2],
                    target: [1.5, 0.5, -1.0],
                    focal_length_mm: 32.0,
                    ..Default::default()
                },
                lights: vec![Light3dSpec::Point {
                    pos: [-1.8, 1.8, -0.5],
                    color: [1.0, 1.0, 1.0],
                    color_end: None,
                    intensity: 0.0,
                    lumens: Some(1800.0),
                    candela: None,
                    temperature_k: Some(2700.0),
                    radius: Some(0.045),
                    range: 14.0,
                    cast_shadow: true,
                    ies_profile: None,
                    shadow_priority: None,
                    flicker: 0.0,
                }],
                objects: objs,
                ..Default::default()
            }
        };

        let mean_luma = |rgba: &[u8]| -> f64 {
            rgba.chunks_exact(4)
                .map(|p| 0.2126 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.0722 * p[2] as f64)
                .sum::<f64>()
                / (rgba.len() / 4) as f64
        };

        let diag_req = FrameDiagnosticRequest {
            aovs: vec![AovKind::Beauty],
            include_neutral_beauty: true,
            include_post_beauty: false,
        };
        let render_req = FrameRenderRequest {
            width: 128,
            height: 72,
            progress: 0.0,
            time_sec: 0.0,
            quality_override: Some(Quality3dPreset::Standard),
        };

        let mut open_lumas = Vec::new();
        for backend in [
            Render3dBackendKind::RasterPbr,
            Render3dBackendKind::PathTrace,
        ] {
            let prep_closed = engine
                .prepare_scene(&make_room(backend, false), Path::new("."))
                .expect("prep closed");
            let rep = prep_closed.resource_report("m12_door_test", None);
            assert_eq!(rep.lights.len(), 1);
            assert_eq!(rep.lights[0].input_unit, "lumens");
            assert!(rep.lights[0]
                .shadow_budget_assigned
                .starts_with("point_cube"));
            assert_eq!(rep.shadow_budget.point_slots_used, 1);

            let out_closed = engine
                .render_frame_diagnosed(&prep_closed, render_req, &diag_req)
                .expect("render closed");
            let prep_open = engine
                .prepare_scene(&make_room(backend, true), Path::new("."))
                .expect("prep open");
            let out_open = engine
                .render_frame_diagnosed(&prep_open, render_req, &diag_req)
                .expect("render open");

            let l_closed = mean_luma(out_closed.beauty_neutral.as_ref().unwrap());
            let l_open = mean_luma(out_open.beauty_neutral.as_ref().unwrap());
            assert!(
                l_open > l_closed * 2.2 + 8.0,
                "{backend:?}: opening door must brighten adjacent room significantly (closed={l_closed:.1}, open={l_open:.1})"
            );
            open_lumas.push(l_open);
        }
        let ratio = open_lumas[0] / open_lumas[1].max(1.0);
        assert!(
            ratio > 0.55 && ratio < 1.85,
            "Raster and PathTrace door-open physical lumen exposure should match closely (raster={:.1}, pt={:.1}, ratio={ratio:.2})",
            open_lumas[0],
            open_lumas[1]
        );
    }

    #[test]
    fn m12_glass_refraction_is_camera_orientation_invariant() {
        use vstruc_core::{
            Camera3dSpec, Environment3dSpec, Material3dSpec, Object3dSpec, Post3dSpec,
            Primitive3dKind, Render3dBackendKind, ShadingModel3d, SkyPreset3d,
        };

        let mut engine = Render3dEngine::new().expect("gpu init");
        // Camera looking along +X (yaw = -90°!) through a curved glass cylinder at a split Red/Blue wall!
        // Under old `n.x` world-space refraction bug, looking along +X bent refraction in the wrong axis.
        let spec = Scene3dLayerSpec {
            backend: Render3dBackendKind::RasterPbr,
            quality: Quality3dPreset::Standard,
            world_preset: None,
            environment: Environment3dSpec {
                sky: SkyPreset3d::StudioNeutral,
                ibl_intensity: 0.35,
                fog_density: 0.0,
                volumetric_intensity: 0.0,
                ..Default::default()
            },
            post: Post3dSpec {
                bloom_intensity: 0.0,
                vignette: 0.0,
                gtao_intensity: 0.0,
                ssr_intensity: 0.0,
                ..Default::default()
            },
            camera: Camera3dSpec {
                pos: [-2.4, 0.0, 0.0],
                target: [0.0, 0.0, 0.0],
                focal_length_mm: 35.0,
                ..Default::default()
            },
            objects: vec![
                // Split backdrop at x = +1.8: red on -Z (left of screen), blue on +Z (right of screen)
                Object3dSpec::Primitive {
                    kind: Primitive3dKind::Box,
                    pos: [1.8, 0.0, -1.5],
                    rot_deg: [0.0; 3],
                    scale: [0.1, 4.0, 3.0],
                    keyframes: vec![],
                    instances: vec![],
                    cast_shadow: false,
                    material: Material3dSpec {
                        base_color: [1.0, 0.05, 0.05, 1.0],
                        emissive: [1.0, 0.05, 0.05],
                        emissive_strength: 2.5,
                        ..Default::default()
                    },
                    world_opts: Default::default(),
                },
                Object3dSpec::Primitive {
                    kind: Primitive3dKind::Box,
                    pos: [1.8, 0.0, 1.5],
                    rot_deg: [0.0; 3],
                    scale: [0.1, 4.0, 3.0],
                    keyframes: vec![],
                    instances: vec![],
                    cast_shadow: false,
                    material: Material3dSpec {
                        base_color: [0.05, 0.15, 1.0, 1.0],
                        emissive: [0.05, 0.15, 1.0],
                        emissive_strength: 2.5,
                        ..Default::default()
                    },
                    world_opts: Default::default(),
                },
                // Curved glass sphere centered at origin
                Object3dSpec::Primitive {
                    kind: Primitive3dKind::Sphere,
                    pos: [0.0, 0.0, 0.0],
                    rot_deg: [0.0; 3],
                    scale: [1.3, 1.3, 1.3],
                    keyframes: vec![],
                    instances: vec![],
                    cast_shadow: false,
                    material: Material3dSpec {
                        shading_model: ShadingModel3d::ClearcoatGlass,
                        base_color: [0.95, 0.98, 1.0, 1.0],
                        roughness: 0.02,
                        ior: 1.52,
                        transmission: 0.96,
                        ..Default::default()
                    },
                    world_opts: Default::default(),
                },
            ],
            ..Default::default()
        };

        let prep = engine
            .prepare_scene(&spec, Path::new("."))
            .expect("prep glass +X");
        let rgba = engine
            .render_frame(
                &prep,
                FrameRenderRequest {
                    width: 160,
                    height: 90,
                    progress: 0.0,
                    time_sec: 0.0,
                    quality_override: Some(Quality3dPreset::Standard),
                },
            )
            .expect("render glass +X");
        // Left side of glass (x=66, y=45) refracts toward +Z (blue) or red cleanly; right side (x=94, y=45) must differ!
        let l_idx = (45 * 160 + 66) * 4;
        let r_idx = (45 * 160 + 94) * 4;
        let left_rb = rgba[l_idx] as i32 - rgba[l_idx + 2] as i32;
        let right_rb = rgba[r_idx] as i32 - rgba[r_idx + 2] as i32;
        assert!(
            (left_rb - right_rb).abs() > 40,
            "3D Snell glass refraction along +X view must preserve strong horizontal color separation (left R-B={left_rb}, right R-B={right_rb})"
        );
    }

    #[test]
    fn m13_temporal_reprojection_reduces_low_spp_flicker_and_resets_on_cut_and_seek() {
        use vstruc_core::{
            Light3dSpec, Material3dSpec, Pathtrace3dSpec, Post3dSpec, ProceduralMaterialKind,
            ShadingModel3d,
        };

        let make_spec = |temporal: bool| Scene3dLayerSpec {
            backend: Render3dBackendKind::PathTrace,
            quality: Quality3dPreset::Preview,
            world_preset: None,
            seed: 13001,
            pathtrace: Pathtrace3dSpec {
                spp: Some(6),
                max_bounces: 4,
                firefly_clamp: 12.0,
                denoise: true,
                temporal_denoise: temporal,
                adaptive_sampling: false,
                adaptive_noise_threshold: 0.028,
                temporal_alpha_min: 0.08,
            },
            environment: Environment3dSpec {
                sky: SkyPreset3d::NightOvercast,
                ibl_intensity: 0.12,
                fog_density: 0.0,
                volumetric_intensity: 0.0,
                ..Default::default()
            },
            post: Post3dSpec {
                bloom_intensity: 0.0,
                vignette: 0.0,
                film_grain: 0.0,
                ..Default::default()
            },
            camera: Camera3dSpec {
                focal_length_mm: 35.0,
                pos: [0.0, 1.4, 4.2],
                target: [0.0, 0.9, -1.0],
                keyframes: vec![
                    Camera3dKeyframe {
                        at: 0.0,
                        pos: [-0.25, 1.4, 4.2],
                        target: [0.0, 0.9, -1.0],
                        roll_deg: 0.0,
                        focal_length_mm: None,
                        focus_distance: None,
                    },
                    Camera3dKeyframe {
                        at: 1.0,
                        pos: [0.25, 1.4, 4.2],
                        target: [0.0, 0.9, -1.0],
                        roll_deg: 0.0,
                        focal_length_mm: None,
                        focus_distance: None,
                    },
                ],
                ..Default::default()
            },
            lights: vec![
                Light3dSpec::Point {
                    pos: [-1.8, 2.3, 0.4],
                    color: [1.0, 0.82, 0.62],
                    color_end: None,
                    intensity: 18.0,
                    lumens: Some(900.0),
                    candela: None,
                    temperature_k: Some(2700.0),
                    radius: Some(0.08),
                    range: 12.0,
                    cast_shadow: true,
                    ies_profile: None,
                    shadow_priority: None,
                    flicker: 0.0,
                },
                Light3dSpec::Point {
                    pos: [1.9, 2.1, -0.8],
                    color: [0.75, 0.86, 1.0],
                    color_end: None,
                    intensity: 14.0,
                    lumens: Some(700.0),
                    candela: None,
                    temperature_k: Some(5200.0),
                    radius: Some(0.08),
                    range: 12.0,
                    cast_shadow: true,
                    ies_profile: None,
                    shadow_priority: None,
                    flicker: 0.0,
                },
            ],
            objects: vec![
                Object3dSpec::Primitive {
                    kind: Primitive3dKind::Plane,
                    pos: [0.0, 0.0, 0.0],
                    rot_deg: [0.0; 3],
                    scale: [12.0, 1.0, 12.0],
                    keyframes: vec![],
                    instances: vec![],
                    cast_shadow: false,
                    material: Material3dSpec {
                        procedural: Some(ProceduralMaterialKind::PolishedMarble),
                        roughness: 0.35,
                        ..Default::default()
                    },
                    world_opts: Default::default(),
                },
                Object3dSpec::Primitive {
                    kind: Primitive3dKind::Box,
                    pos: [0.0, 1.5, -2.6],
                    rot_deg: [0.0; 3],
                    scale: [8.0, 3.0, 0.2],
                    keyframes: vec![],
                    instances: vec![],
                    cast_shadow: true,
                    material: Material3dSpec {
                        base_color: [0.58, 0.56, 0.52, 1.0],
                        roughness: 0.82,
                        ..Default::default()
                    },
                    world_opts: Default::default(),
                },
                Object3dSpec::Primitive {
                    kind: Primitive3dKind::Box,
                    pos: [-0.8, 0.55, -0.6],
                    rot_deg: [0.0, 18.0, 0.0],
                    scale: [0.9, 1.1, 0.9],
                    keyframes: vec![],
                    instances: vec![],
                    cast_shadow: true,
                    material: Material3dSpec {
                        base_color: [0.64, 0.44, 0.32, 1.0],
                        roughness: 0.65,
                        ..Default::default()
                    },
                    world_opts: Default::default(),
                },
                Object3dSpec::Primitive {
                    kind: Primitive3dKind::Sphere,
                    pos: [0.85, 0.65, -0.4],
                    rot_deg: [0.0; 3],
                    scale: [1.1, 1.1, 1.1],
                    keyframes: vec![],
                    instances: vec![],
                    cast_shadow: true,
                    material: Material3dSpec {
                        shading_model: ShadingModel3d::ClearcoatGlass,
                        base_color: [0.92, 0.97, 0.98, 1.0],
                        roughness: 0.04,
                        ior: 1.52,
                        transmission: 0.95,
                        ..Default::default()
                    },
                    world_opts: Default::default(),
                },
            ],
            ..Default::default()
        };

        let mean_abs_diff = |a: &[u8], b: &[u8]| -> f64 {
            let sum: f64 = a
                .chunks_exact(4)
                .zip(b.chunks_exact(4))
                .map(|(p, q)| {
                    ((p[0] as f64 - q[0] as f64).abs()
                        + (p[1] as f64 - q[1] as f64).abs()
                        + (p[2] as f64 - q[2] as f64).abs())
                        / 3.0
                })
                .sum();
            sum / (a.len() / 4).max(1) as f64
        };

        let diag_req = FrameDiagnosticRequest {
            aovs: vec![AovKind::Beauty],
            include_neutral_beauty: false,
            include_post_beauty: true,
        };

        let mut eng_off = Render3dEngine::new().expect("gpu init off");
        let prep_off = eng_off
            .prepare_scene(&make_spec(false), Path::new("."))
            .expect("prep off");
        let mut frames_off = Vec::new();
        for i in 0..7u32 {
            let t = i as f32 / 30.0;
            let p = t / 4.0;
            let out = eng_off
                .render_frame_diagnosed(
                    &prep_off,
                    FrameRenderRequest {
                        width: 240,
                        height: 135,
                        progress: p,
                        time_sec: t,
                        quality_override: None,
                    },
                    &diag_req,
                )
                .expect("render off");
            assert!(!out.timing.temporal_enabled);
            frames_off.push(out.beauty_post.unwrap());
        }

        let mut eng_on = Render3dEngine::new().expect("gpu init on");
        let prep_on = eng_on
            .prepare_scene(&make_spec(true), Path::new("."))
            .expect("prep on");
        let mut frames_on = Vec::new();
        let mut last_valid_ratio = 0.0f32;
        for i in 0..7u32 {
            let t = i as f32 / 30.0;
            let p = t / 4.0;
            let out = eng_on
                .render_frame_diagnosed(
                    &prep_on,
                    FrameRenderRequest {
                        width: 240,
                        height: 135,
                        progress: p,
                        time_sec: t,
                        quality_override: None,
                    },
                    &diag_req,
                )
                .expect("render on");
            assert!(out.timing.temporal_enabled);
            if i == 0 {
                assert!(
                    out.timing.temporal_history_reset,
                    "frame 0 must initialize history"
                );
            } else {
                assert!(
                    !out.timing.temporal_history_reset,
                    "sequential frame {i} must preserve temporal history"
                );
                last_valid_ratio = out.timing.temporal_valid_ratio;
            }
            frames_on.push(out.beauty_post.unwrap());
        }

        let flicker_off = (mean_abs_diff(&frames_off[4], &frames_off[5])
            + mean_abs_diff(&frames_off[5], &frames_off[6]))
            * 0.5;
        let flicker_on = (mean_abs_diff(&frames_on[4], &frames_on[5])
            + mean_abs_diff(&frames_on[5], &frames_on[6]))
            * 0.5;
        assert!(
            last_valid_ratio > 0.55,
            "expected high temporal reprojection valid ratio during smooth pan, got {last_valid_ratio:.3}"
        );
        assert!(
            flicker_on < flicker_off * 0.92,
            "SVGF temporal accumulation must measurably reduce low-SPP frame-to-frame flicker (off={flicker_off:.3}, on={flicker_on:.3})"
        );

        // Time jump (random-access cut) -> must auto-reset temporal history!
        let jump_out = eng_on
            .render_frame_diagnosed(
                &prep_on,
                FrameRenderRequest {
                    width: 240,
                    height: 135,
                    progress: 0.75,
                    time_sec: 3.0,
                    quality_override: None,
                },
                &diag_req,
            )
            .expect("render jump");
        assert!(
            jump_out.timing.temporal_history_reset,
            "large time jump (dt > 0.15s) must auto-reset temporal history"
        );

        // Backwards random-access seek to t=0.0 -> must auto-reset AND match frame 0 bit-for-bit!
        let seek_out = eng_on
            .render_frame_diagnosed(
                &prep_on,
                FrameRenderRequest {
                    width: 240,
                    height: 135,
                    progress: 0.0,
                    time_sec: 0.0,
                    quality_override: None,
                },
                &diag_req,
            )
            .expect("render seek");
        assert!(
            seek_out.timing.temporal_history_reset,
            "backwards seek must auto-reset temporal history"
        );
        assert_eq!(
            seek_out.beauty_post.unwrap(),
            frames_on[0],
            "random-access seek to t=0.0 must be 100% bit-reproducible"
        );
    }

    #[test]
    fn m13_dynamic_bvh_refit_avoids_full_rebuild_and_tracks_moving_object() {
        use vstruc_core::{Light3dSpec, Material3dSpec, Pathtrace3dSpec, Transform3dKeyframe};

        let mut engine = Render3dEngine::new().expect("gpu init");
        let spec = Scene3dLayerSpec {
            backend: Render3dBackendKind::PathTrace,
            quality: Quality3dPreset::Preview,
            world_preset: None,
            seed: 13002,
            pathtrace: Pathtrace3dSpec {
                spp: Some(6),
                max_bounces: 3,
                firefly_clamp: 10.0,
                denoise: true,
                temporal_denoise: true,
                adaptive_sampling: false,
                ..Default::default()
            },
            environment: Environment3dSpec {
                sky: SkyPreset3d::StudioNeutral,
                ibl_intensity: 0.7,
                fog_density: 0.0,
                ..Default::default()
            },
            camera: Camera3dSpec {
                pos: [0.0, 1.8, 5.2],
                target: [0.0, 0.7, 0.0],
                ..Default::default()
            },
            lights: vec![Light3dSpec::Directional {
                direction: [-0.4, -0.85, -0.35],
                color: [1.0, 0.96, 0.90],
                intensity: 3.0,
                lux: None,
                temperature_k: None,
                angular_diameter_deg: Some(1.5),
                cast_shadow: true,
                shadow_priority: None,
            }],
            objects: vec![
                // Static floor
                Object3dSpec::Primitive {
                    kind: Primitive3dKind::Plane,
                    pos: [0.0, 0.0, 0.0],
                    rot_deg: [0.0; 3],
                    scale: [12.0, 1.0, 12.0],
                    keyframes: vec![],
                    instances: vec![],
                    cast_shadow: false,
                    material: Material3dSpec {
                        base_color: [0.65, 0.65, 0.62, 1.0],
                        roughness: 0.75,
                        ..Default::default()
                    },
                    world_opts: Default::default(),
                },
                // Dynamic keyframed moving box crossing the frame
                Object3dSpec::Primitive {
                    kind: Primitive3dKind::Box,
                    pos: [-1.4, 0.5, 0.0],
                    rot_deg: [0.0; 3],
                    scale: [0.9, 0.9, 0.9],
                    keyframes: vec![
                        Transform3dKeyframe {
                            at: 0.0,
                            pos: [-1.4, 0.5, 0.0],
                            rot_deg: Some([0.0, 0.0, 0.0]),
                            scale: None,
                        },
                        Transform3dKeyframe {
                            at: 1.0,
                            pos: [1.4, 0.5, 0.0],
                            rot_deg: Some([0.0, 90.0, 0.0]),
                            scale: None,
                        },
                    ],
                    instances: vec![],
                    cast_shadow: true,
                    material: Material3dSpec {
                        base_color: [0.85, 0.22, 0.14, 1.0],
                        roughness: 0.32,
                        ..Default::default()
                    },
                    world_opts: Default::default(),
                },
            ],
            ..Default::default()
        };

        let prep = engine
            .prepare_scene(&spec, Path::new("."))
            .expect("prep dyn");
        assert!(
            prep.pathtrace_data().expect("pt data").has_dynamic_geometry,
            "keyframed object must be classified as dynamic geometry"
        );
        let diag_req = FrameDiagnosticRequest {
            aovs: vec![AovKind::Beauty],
            include_neutral_beauty: false,
            include_post_beauty: true,
        };

        let mut imgs = Vec::new();
        for i in 0..5u32 {
            let t = i as f32 / 30.0;
            let p = i as f32 / 4.0;
            let out = engine
                .render_frame_diagnosed(
                    &prep,
                    FrameRenderRequest {
                        width: 240,
                        height: 135,
                        progress: p,
                        time_sec: t,
                        quality_override: None,
                    },
                    &diag_req,
                )
                .expect("render dyn frame");
            if i == 0 {
                assert_eq!(
                    out.timing.bvh_rebuild_count, 1,
                    "first dynamic frame builds dynamic BVH"
                );
            } else {
                assert_eq!(
                    out.timing.bvh_rebuild_count, 0,
                    "frame {i} should refit dynamic BVH instead of rebuilding"
                );
                assert_eq!(
                    out.timing.bvh_refit_count, 1,
                    "frame {i} must perform O(N) dynamic BVH refit"
                );
            }
            imgs.push(out.beauty_post.unwrap());
        }
        assert_ne!(
            imgs[0], imgs[4],
            "moving dynamic object must visibly translate across rendered frames"
        );
    }

    #[test]
    fn m13_multilight_is_hdri_mis_and_adaptive_spp_converge_efficiently() {
        use vstruc_core::{Light3dSpec, Material3dSpec, Pathtrace3dSpec, Post3dSpec};

        let mut engine = Render3dEngine::new().expect("gpu init");
        let mut lights = vec![Light3dSpec::Point {
            pos: [0.0, 2.2, 0.4],
            color: [1.0, 0.90, 0.78],
            color_end: None,
            intensity: 28.0,
            lumens: Some(1400.0),
            candela: None,
            temperature_k: Some(3000.0),
            radius: Some(0.06),
            range: 12.0,
            cast_shadow: true,
            ies_profile: None,
            shadow_priority: None,
            flicker: 0.0,
        }];
        // Add 9 distant / dim lights to exercise local irradiance-weighted discrete CDF light picking
        for i in 0..9 {
            lights.push(Light3dSpec::Point {
                pos: [18.0 + (i as f32) * 3.0, 3.0, -20.0],
                color: [0.6, 0.7, 1.0],
                color_end: None,
                intensity: 1.5,
                lumens: Some(80.0),
                candela: None,
                temperature_k: Some(5000.0),
                radius: Some(0.05),
                range: 8.0,
                cast_shadow: false,
                ies_profile: None,
                shadow_priority: None,
                flicker: 0.0,
            });
        }

        let make_spec = |spp: u32, adaptive: bool| Scene3dLayerSpec {
            backend: Render3dBackendKind::PathTrace,
            quality: Quality3dPreset::Standard,
            world_preset: None,
            seed: 13003,
            pathtrace: Pathtrace3dSpec {
                spp: Some(spp),
                max_bounces: 4,
                firefly_clamp: 12.0,
                denoise: true,
                temporal_denoise: false,
                adaptive_sampling: adaptive,
                adaptive_noise_threshold: 0.032,
                temporal_alpha_min: 0.08,
            },
            environment: Environment3dSpec {
                sky: SkyPreset3d::GoldenHour,
                ibl_intensity: 0.85,
                fog_density: 0.0,
                ..Default::default()
            },
            post: Post3dSpec {
                bloom_intensity: 0.0,
                vignette: 0.0,
                film_grain: 0.0,
                ..Default::default()
            },
            camera: Camera3dSpec {
                pos: [0.0, 1.5, 4.4],
                target: [0.0, 0.8, 0.0],
                ..Default::default()
            },
            lights: lights.clone(),
            objects: vec![
                Object3dSpec::Primitive {
                    kind: Primitive3dKind::Plane,
                    pos: [0.0, 0.0, 0.0],
                    rot_deg: [0.0; 3],
                    scale: [14.0, 1.0, 14.0],
                    keyframes: vec![],
                    instances: vec![],
                    cast_shadow: false,
                    material: Material3dSpec {
                        base_color: [0.62, 0.60, 0.56, 1.0],
                        roughness: 0.72,
                        ..Default::default()
                    },
                    world_opts: Default::default(),
                },
                Object3dSpec::Primitive {
                    kind: Primitive3dKind::Sphere,
                    pos: [0.0, 0.7, 0.0],
                    rot_deg: [0.0; 3],
                    scale: [1.3, 1.3, 1.3],
                    keyframes: vec![],
                    instances: vec![],
                    cast_shadow: true,
                    material: Material3dSpec {
                        base_color: [0.76, 0.72, 0.68, 1.0],
                        roughness: 0.35,
                        ..Default::default()
                    },
                    world_opts: Default::default(),
                },
            ],
            ..Default::default()
        };

        let diag_req = FrameDiagnosticRequest {
            aovs: vec![AovKind::Beauty],
            include_neutral_beauty: true,
            include_post_beauty: false,
        };
        let prep_adapt = engine
            .prepare_scene(&make_spec(24, true), Path::new("."))
            .expect("prep adaptive");
        let out_adapt = engine
            .render_frame_diagnosed(
                &prep_adapt,
                FrameRenderRequest {
                    width: 240,
                    height: 135,
                    progress: 0.0,
                    time_sec: 0.0,
                    quality_override: None,
                },
                &diag_req,
            )
            .expect("render adaptive");

        let prep_ref = engine
            .prepare_scene(&make_spec(48, false), Path::new("."))
            .expect("prep ref");
        let out_ref = engine
            .render_frame_diagnosed(
                &prep_ref,
                FrameRenderRequest {
                    width: 240,
                    height: 135,
                    progress: 0.0,
                    time_sec: 0.0,
                    quality_override: None,
                },
                &diag_req,
            )
            .expect("render ref");

        assert_eq!(out_adapt.timing.spp_requested, 24);
        assert!(
            out_adapt.timing.spp_effective_avg < 23.5,
            "variance-guided adaptive sampling should early-out converged sky/floor pixels (effective_avg={:.2})",
            out_adapt.timing.spp_effective_avg
        );
        let metric = compute_rgba_parity_metric(
            "m13_adapt_vs_ref",
            0.0,
            240,
            135,
            48,
            out_adapt.beauty_neutral.as_ref().unwrap(),
            out_ref.beauty_neutral.as_ref().unwrap(),
        );
        assert!(
            metric.rgb_rmse < 0.045,
            "adaptive 24spp with multi-light IS + HDRI MIS must closely match 48spp reference (rgb_rmse={:.4})",
            metric.rgb_rmse
        );
    }

    #[test]
    fn m14_gpu_instancing_frustum_lod_and_screen_size_culling_work_accurately() {
        use vstruc_core::{Instance3dSpec, Light3dSpec, Material3dSpec, ObjectWorld3dSpec};

        let mut engine = Render3dEngine::new().expect("gpu init");
        // Build 500 instances spread across a wide 60m x 60m grid (many behind camera or far beyond max_distance_m!)
        let mut instances = Vec::with_capacity(500);
        for iz in -12..13 {
            for ix in -10..10 {
                instances.push(Instance3dSpec {
                    pos: [ix as f32 * 2.4, 0.5, iz as f32 * 2.4],
                    rot_deg: [0.0, ((ix * 37 + iz * 19) % 360) as f32, 0.0],
                    scale: [0.6, 1.0, 0.6],
                });
            }
        }
        assert_eq!(instances.len(), 500);

        let spec = Scene3dLayerSpec {
            backend: Render3dBackendKind::RasterPbr,
            quality: Quality3dPreset::Preview,
            world_preset: None,
            seed: 14001,
            environment: Environment3dSpec {
                sky: SkyPreset3d::GoldenHour,
                ibl_intensity: 0.9,
                fog_density: 0.0,
                ..Default::default()
            },
            camera: Camera3dSpec {
                focal_length_mm: 35.0,
                pos: [0.0, 2.2, 6.0],
                target: [0.0, 1.0, -14.0],
                ..Default::default()
            },
            lights: vec![Light3dSpec::Directional {
                direction: [-0.4, -0.85, -0.35],
                color: [1.0, 0.95, 0.88],
                intensity: 3.0,
                lux: None,
                temperature_k: None,
                angular_diameter_deg: Some(1.0),
                cast_shadow: true,
                shadow_priority: None,
            }],
            objects: vec![
                // Ground plane
                Object3dSpec::Primitive {
                    kind: Primitive3dKind::Plane,
                    pos: [0.0, 0.0, 0.0],
                    rot_deg: [0.0; 3],
                    scale: [80.0, 1.0, 80.0],
                    keyframes: vec![],
                    instances: vec![],
                    cast_shadow: false,
                    material: Material3dSpec {
                        base_color: [0.45, 0.48, 0.40, 1.0],
                        roughness: 0.85,
                        ..Default::default()
                    },
                    world_opts: Default::default(),
                },
                // 500 hardware-instanced pillars with max_distance_m = 26.0
                Object3dSpec::Primitive {
                    kind: Primitive3dKind::Box,
                    pos: [0.0, 0.0, 0.0],
                    rot_deg: [0.0; 3],
                    scale: [1.0, 1.0, 1.0],
                    keyframes: vec![],
                    instances,
                    cast_shadow: true,
                    material: Material3dSpec {
                        base_color: [0.68, 0.56, 0.44, 1.0],
                        roughness: 0.62,
                        ..Default::default()
                    },
                    world_opts: ObjectWorld3dSpec {
                        min_distance_m: None,
                        max_distance_m: Some(26.0),
                        min_screen_px: Some(4.0),
                        wind_sway: None,
                    },
                },
                // Tiny pebble far away that must be screen-size culled!
                Object3dSpec::Primitive {
                    kind: Primitive3dKind::Sphere,
                    pos: [0.0, 0.1, -22.0],
                    rot_deg: [0.0; 3],
                    scale: [0.02, 0.02, 0.02],
                    keyframes: vec![],
                    instances: vec![],
                    cast_shadow: false,
                    material: Material3dSpec::default(),
                    world_opts: ObjectWorld3dSpec {
                        min_distance_m: None,
                        max_distance_m: None,
                        min_screen_px: Some(8.0),
                        wind_sway: None,
                    },
                },
            ],
            ..Default::default()
        };

        let prep = engine
            .prepare_scene(&spec, Path::new("."))
            .expect("prep m14 instanced");
        let diag_req = FrameDiagnosticRequest {
            aovs: vec![AovKind::Beauty],
            include_neutral_beauty: false,
            include_post_beauty: true,
        };
        let out = engine
            .render_frame_diagnosed(
                &prep,
                FrameRenderRequest {
                    width: 320,
                    height: 180,
                    progress: 0.0,
                    time_sec: 0.0,
                    quality_override: Some(Quality3dPreset::Preview),
                },
                &diag_req,
            )
            .expect("render m14 instanced");

        assert_eq!(out.timing.instances_total, 502);
        // 500 instanced pillars MUST collapse into 1 draw call (+ 1 ground plane = 2 total draw calls!)
        assert!(
            out.timing.draw_calls <= 2,
            "500 instanced pillars + floor must merge into <= 2 GPU draw calls, got {}",
            out.timing.draw_calls
        );
        assert!(
            out.timing.culled_frustum > 100,
            "spatial chunk + frustum culling must drop off-screen instances, got {}",
            out.timing.culled_frustum
        );
        assert!(
            out.timing.culled_distance_lod > 20,
            "distance LOD must drop instances beyond max_distance_m, got {}",
            out.timing.culled_distance_lod
        );
        assert!(
            out.timing.culled_screen_size >= 1,
            "tiny distant pebble must be screen-size culled, got {}",
            out.timing.culled_screen_size
        );
        assert!(
            out.timing.instances_visible > 5 && out.timing.instances_visible < 200,
            "expected subset of visible instances, got {}",
            out.timing.instances_visible
        );
        assert!(
            out.timing.peak_rss_mb > 1.0,
            "peak_rss_mb telemetry should report real process RSS, got {}",
            out.timing.peak_rss_mb
        );
    }

    #[test]
    fn m14_wind_sway_and_water_current_animate_consistently_across_both_backends() {
        use vstruc_core::{
            Light3dSpec, Material3dSpec, ObjectWorld3dSpec, Pathtrace3dSpec, ShadingModel3d,
            WindSway3dSpec,
        };

        let mut engine = Render3dEngine::new().expect("gpu init");
        for backend in [
            Render3dBackendKind::RasterPbr,
            Render3dBackendKind::PathTrace,
        ] {
            let spec = Scene3dLayerSpec {
                backend,
                quality: Quality3dPreset::Preview,
                world_preset: None,
                seed: 14002,
                pathtrace: Pathtrace3dSpec {
                    spp: Some(6),
                    max_bounces: 3,
                    denoise: true,
                    temporal_denoise: false,
                    adaptive_sampling: false,
                    ..Default::default()
                },
                environment: Environment3dSpec {
                    sky: SkyPreset3d::GoldenHour,
                    ibl_intensity: 0.9,
                    fog_density: 0.0,
                    wind_direction: [1.0, 0.0, 0.2],
                    wind_speed: 6.5,
                    wind_gust: 0.6,
                    water_current: [1.2, 0.4],
                    ..Default::default()
                },
                camera: Camera3dSpec {
                    pos: [0.0, 1.8, 5.0],
                    target: [0.0, 1.0, 0.0],
                    ..Default::default()
                },
                lights: vec![Light3dSpec::Directional {
                    direction: [-0.4, -0.8, -0.4],
                    color: [1.0, 0.95, 0.88],
                    intensity: 3.0,
                    lux: None,
                    temperature_k: None,
                    angular_diameter_deg: Some(1.0),
                    cast_shadow: true,
                    shadow_priority: None,
                }],
                objects: vec![
                    // Flowing river surface
                    Object3dSpec::Primitive {
                        kind: Primitive3dKind::Plane,
                        pos: [0.0, 0.0, 0.0],
                        rot_deg: [0.0; 3],
                        scale: [16.0, 1.0, 16.0],
                        keyframes: vec![],
                        instances: vec![],
                        cast_shadow: false,
                        material: Material3dSpec {
                            shading_model: ShadingModel3d::OceanWater,
                            base_color: [0.4, 0.25, 0.2, 1.0],
                            roughness: 0.08,
                            ..Default::default()
                        },
                        world_opts: Default::default(),
                    },
                    // Tall wind-swaying reed/tree pole
                    Object3dSpec::Primitive {
                        kind: Primitive3dKind::Cylinder,
                        pos: [0.0, 1.2, 0.0],
                        rot_deg: [0.0; 3],
                        scale: [0.22, 2.4, 0.22],
                        keyframes: vec![],
                        instances: vec![],
                        cast_shadow: true,
                        material: Material3dSpec {
                            shading_model: ShadingModel3d::FoliageSubsurface,
                            base_color: [0.24, 0.56, 0.20, 1.0],
                            roughness: 0.65,
                            ..Default::default()
                        },
                        world_opts: ObjectWorld3dSpec {
                            wind_sway: Some(WindSway3dSpec {
                                amplitude_m: 0.35,
                                frequency_hz: 1.5,
                                stiffness: 0.7,
                                height_exponent: 1.4,
                            }),
                            ..Default::default()
                        },
                    },
                ],
                ..Default::default()
            };

            let prep = engine
                .prepare_scene(&spec, Path::new("."))
                .expect("prep wind");
            let f0 = engine
                .render_frame(
                    &prep,
                    FrameRenderRequest {
                        width: 240,
                        height: 135,
                        progress: 0.0,
                        time_sec: 0.0,
                        quality_override: Some(Quality3dPreset::Preview),
                    },
                )
                .expect("render wind t0");
            let f1 = engine
                .render_frame(
                    &prep,
                    FrameRenderRequest {
                        width: 240,
                        height: 135,
                        progress: 0.0,
                        time_sec: 0.35,
                        quality_override: Some(Quality3dPreset::Preview),
                    },
                )
                .expect("render wind t1");
            assert_ne!(
                f0, f1,
                "wind sway + water current must produce visible temporal motion in {backend:?}"
            );
        }
    }

    #[test]
    fn m14_physical_camera_sensor_stabilizer_and_shutter_motion_blur_are_deterministic() {
        use crate::math::evaluate_camera;
        use vstruc_core::{Light3dSpec, Material3dSpec};

        // 1. Sensor height changes FOV physically (Super35 18.66mm < Full-Frame 24mm < IMAX 52mm)
        let mut cam_s35 = Camera3dSpec {
            focal_length_mm: 35.0,
            sensor_height_mm: 18.66,
            ..Default::default()
        };
        let cam_ff = Camera3dSpec {
            focal_length_mm: 35.0,
            sensor_height_mm: 24.0,
            ..Default::default()
        };
        let cam_imax = Camera3dSpec {
            focal_length_mm: 35.0,
            sensor_height_mm: 52.0,
            ..Default::default()
        };
        let e_s35 = evaluate_camera(&cam_s35, 0.0, 0.0, 16.0 / 9.0, 1);
        let e_ff = evaluate_camera(&cam_ff, 0.0, 0.0, 16.0 / 9.0, 1);
        let e_imax = evaluate_camera(&cam_imax, 0.0, 0.0, 16.0 / 9.0, 1);
        assert!(e_s35.fov_y_rad < e_ff.fov_y_rad && e_ff.fov_y_rad < e_imax.fov_y_rad);

        // 2. Stabilizer damping smoothly rounds sharp corner keyframes & stays 100% deterministic
        cam_s35.keyframes = vec![
            Camera3dKeyframe {
                at: 0.0,
                pos: [-4.0, 1.5, 4.0],
                target: [0.0, 1.0, 0.0],
                roll_deg: 0.0,
                focal_length_mm: None,
                focus_distance: None,
            },
            Camera3dKeyframe {
                at: 0.5,
                pos: [0.0, 3.5, 4.0],
                target: [0.0, 1.0, 0.0],
                roll_deg: 0.0,
                focal_length_mm: None,
                focus_distance: None,
            },
            Camera3dKeyframe {
                at: 1.0,
                pos: [4.0, 1.5, 4.0],
                target: [0.0, 1.0, 0.0],
                roll_deg: 0.0,
                focal_length_mm: None,
                focus_distance: None,
            },
        ];
        let raw_peak = evaluate_camera(&cam_s35, 0.5, 1.0, 16.0 / 9.0, 1);
        cam_s35.stabilizer_damping = 0.8;
        let damped_a = evaluate_camera(&cam_s35, 0.5, 1.0, 16.0 / 9.0, 1);
        let damped_b = evaluate_camera(&cam_s35, 0.5, 1.0, 16.0 / 9.0, 1);
        assert_eq!(
            damped_a.pos, damped_b.pos,
            "stabilizer damping must be deterministic"
        );
        assert!(
            damped_a.pos.y < raw_peak.pos.y - 0.005,
            "stabilizer damping should round peak corner height ({:.3} < {:.3})",
            damped_a.pos.y,
            raw_peak.pos.y
        );

        // 3. Shutter angle motion blur (180 deg) visibly blurs fast lateral pan vs shutter=0, and resets on seek
        let make_pan_scene = |shutter_deg: f32| Scene3dLayerSpec {
            backend: Render3dBackendKind::RasterPbr,
            quality: Quality3dPreset::Preview,
            world_preset: None,
            seed: 14003,
            environment: Environment3dSpec {
                sky: SkyPreset3d::StudioNeutral,
                ibl_intensity: 0.9,
                fog_density: 0.0,
                ..Default::default()
            },
            camera: Camera3dSpec {
                focal_length_mm: 35.0,
                shutter_angle_deg: shutter_deg,
                motion_blur_samples: 8,
                keyframes: vec![
                    Camera3dKeyframe {
                        at: 0.0,
                        pos: [-3.0, 1.5, 5.0],
                        target: [-3.0, 1.0, 0.0],
                        roll_deg: 0.0,
                        focal_length_mm: None,
                        focus_distance: None,
                    },
                    Camera3dKeyframe {
                        at: 1.0,
                        pos: [3.0, 1.5, 5.0],
                        target: [3.0, 1.0, 0.0],
                        roll_deg: 0.0,
                        focal_length_mm: None,
                        focus_distance: None,
                    },
                ],
                ..Default::default()
            },
            lights: vec![Light3dSpec::Directional {
                direction: [-0.3, -1.0, -0.3],
                color: [1.0, 1.0, 1.0],
                intensity: 3.0,
                lux: None,
                temperature_k: None,
                angular_diameter_deg: None,
                cast_shadow: false,
                shadow_priority: None,
            }],
            objects: vec![Object3dSpec::Primitive {
                kind: Primitive3dKind::Box,
                pos: [0.0, 1.0, 0.0],
                rot_deg: [0.0; 3],
                scale: [0.7, 2.0, 0.7],
                keyframes: vec![],
                instances: vec![],
                cast_shadow: false,
                material: Material3dSpec {
                    base_color: [0.95, 0.12, 0.12, 1.0],
                    roughness: 0.4,
                    ..Default::default()
                },
                world_opts: Default::default(),
            }],
            ..Default::default()
        };

        let mut eng = Render3dEngine::new().expect("gpu init mb");
        let prep_off = eng
            .prepare_scene(&make_pan_scene(0.0), Path::new("."))
            .expect("prep mb off");
        let _ = eng
            .render_frame(
                &prep_off,
                FrameRenderRequest {
                    width: 240,
                    height: 135,
                    progress: 0.45,
                    time_sec: 0.45,
                    quality_override: Some(Quality3dPreset::Preview),
                },
            )
            .unwrap();
        let f_off = eng
            .render_frame(
                &prep_off,
                FrameRenderRequest {
                    width: 240,
                    height: 135,
                    progress: 0.50,
                    time_sec: 0.50,
                    quality_override: Some(Quality3dPreset::Preview),
                },
            )
            .unwrap();

        let prep_on = eng
            .prepare_scene(&make_pan_scene(180.0), Path::new("."))
            .expect("prep mb on");
        let _ = eng
            .render_frame(
                &prep_on,
                FrameRenderRequest {
                    width: 240,
                    height: 135,
                    progress: 0.45,
                    time_sec: 0.45,
                    quality_override: Some(Quality3dPreset::Preview),
                },
            )
            .unwrap();
        let f_on = eng
            .render_frame(
                &prep_on,
                FrameRenderRequest {
                    width: 240,
                    height: 135,
                    progress: 0.50,
                    time_sec: 0.50,
                    quality_override: Some(Quality3dPreset::Preview),
                },
            )
            .unwrap();
        assert_ne!(
            f_off, f_on,
            "180-deg shutter motion blur must visibly streak a fast lateral camera pan"
        );
    }
}
