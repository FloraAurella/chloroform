//! Backend-agnostic `RenderBackend` trait decoupling scene graph evaluation from rendering algorithm.
//! Supports both `PbrRasterBackend` and `PathTraceBackend`, plus M8 optional diagnostic & AOV capture.

use crate::diagnostics::{
    FrameDiagnosticOutput, FrameDiagnosticRequest, FrameTimingReport,
};
use crate::scene::PreparedScene;
use anyhow::{bail, Result};
use std::collections::BTreeMap;
use std::time::Instant;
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

    /// M8: Renders a frame with optional neutral/post Beauty separation, AOV outputs, and stage timings.
    fn render_frame_diagnosed(
        &mut self,
        scene: &PreparedScene,
        req: FrameRenderRequest,
        diag: &FrameDiagnosticRequest,
    ) -> Result<FrameDiagnosticOutput> {
        let t0 = Instant::now();
        let beauty = self.render_frame(scene, req)?;
        let total_ms = t0.elapsed().as_secs_f64() * 1000.0;
        Ok(FrameDiagnosticOutput {
            width: req.width,
            height: req.height,
            beauty_post: if diag.include_post_beauty {
                Some(beauty)
            } else {
                None
            },
            beauty_neutral: None,
            aovs: BTreeMap::new(),
            timing: FrameTimingReport {
                total_ms,
                ..Default::default()
            },
        })
    }
}

/// Placeholder backend kept for backward API compatibility.
pub struct PathTraceStubBackend;

impl RenderBackend for PathTraceStubBackend {
    fn name(&self) -> &'static str {
        "pathtrace (stub)"
    }

    fn render_frame(
        &mut self,
        _scene: &PreparedScene,
        _req: FrameRenderRequest,
    ) -> Result<Vec<u8>> {
        bail!("PathTraceStubBackend cannot render; use PathTraceBackend instead.")
    }
}
