//! Headless offscreen `wgpu` GPU context (Metal on macOS, Vulkan on Linux, DX12/Vulkan on Windows).

use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuAdapterInfo {
    pub name: String,
    pub vendor: u32,
    pub device: u32,
    pub device_type: String,
    pub backend: String,
    pub driver: String,
    pub driver_info: String,
    pub max_texture_dimension_2d: u32,
    pub max_storage_buffer_binding_size: u32,
}

pub struct GpuContext {
    pub device: Arc<wgpu::Device>,
    pub queue: Arc<wgpu::Queue>,
    pub info: GpuAdapterInfo,
}

impl GpuContext {
    /// Initializes a headless `wgpu` GPU device without creating any OS window.
    pub fn new_headless() -> Result<Self> {
        pollster::block_on(Self::new_headless_async())
    }

    async fn new_headless_async() -> Result<Self> {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::PRIMARY,
            ..Default::default()
        });

        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: None,
                force_fallback_adapter: false,
            })
            .await
            .or_else(|| {
                pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::LowPower,
                    compatible_surface: None,
                    force_fallback_adapter: true,
                }))
            })
            .ok_or_else(|| {
                anyhow!(
                    "No compatible GPU adapter found for native 3D rendering (Metal/Vulkan/DX12)"
                )
            })?;

        let raw_info = adapter.get_info();
        let limits = adapter.limits();

        let mut req_limits = wgpu::Limits::default()
            .using_resolution(limits.clone())
            .using_alignment(limits.clone());
        req_limits.max_storage_buffers_per_shader_stage =
            limits.max_storage_buffers_per_shader_stage.min(16);
        req_limits.max_storage_buffer_binding_size = limits
            .max_storage_buffer_binding_size
            .min(256 * 1024 * 1024);

        let (device, queue) = adapter
            .request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("vstruc-render3d-headless"),
                    required_features: wgpu::Features::empty(),
                    required_limits: req_limits,
                    memory_hints: wgpu::MemoryHints::Performance,
                },
                None,
            )
            .await
            .context("Failed to request headless wgpu GPU device")?;

        let info = GpuAdapterInfo {
            name: raw_info.name,
            vendor: raw_info.vendor,
            device: raw_info.device,
            device_type: format!("{:?}", raw_info.device_type),
            backend: format!("{:?}", raw_info.backend),
            driver: raw_info.driver,
            driver_info: raw_info.driver_info,
            max_texture_dimension_2d: limits.max_texture_dimension_2d,
            max_storage_buffer_binding_size: limits.max_storage_buffer_binding_size,
        };

        Ok(Self {
            device: Arc::new(device),
            queue: Arc::new(queue),
            info,
        })
    }
}
