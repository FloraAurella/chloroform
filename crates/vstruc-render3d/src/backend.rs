//! Backend-agnostic `RenderBackend` trait decoupling scene graph evaluation from rendering algorithm.
//! M1–M3 uses `PbrRasterBackend`; M4 plugs in `PathTraceBackend` implementing this exact trait.

use crate::scene::PreparedScene;
use anyhow::{bail, Result};
use vstruc_core::Quality3dPreset;

#[derive(Debug, Clone, Copy)]
pub struct FrameRenderRequest {
    pub width: u32,
    pub height: u32,
    pub progress: f32,
    pub time_sec: f32,
    pub quality_override: Option<Quality3dPreset>,
}

pub trait RenderBackend {
    fn name(&self) -> &'static str;

    fn render_frame(
        &mut self,
        scene: &PreparedScene,
        req: FrameRenderRequest,
    ) -> Result<Vec<u8>>;
}

/// Placeholder backend for Milestone 4 WGSL Compute Path Tracing.
pub struct PathTraceStubBackend;

impl RenderBackend for PathTraceStubBackend {
    fn name(&self) -> &'static str {
        "pathtrace (M4 planned)"
    }

    fn render_frame(
        &mut self,
        _scene: &PreparedScene,
        _req: FrameRenderRequest,
    ) -> Result<Vec<u8>> {
        bail!(
            "Render3dBackendKind::PathTrace is scheduled for Milestone 4 (WGSL Compute BVH Path Tracer). \
             Use `backend: raster_pbr` for Milestone 1–3 real-time PBR rendering."
        )
    }
}
