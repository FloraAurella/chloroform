//! Backend-agnostic declarative 3D scene IR embedded directly inside `vstruc_core::Layer::Scene3d`.
//! Designed so both the primary `wgpu` PBR rasterizer (M1–M3) and the future WGSL Compute
//! Path Tracer (M4) consume the exact same scene graph, material, light, and camera specs.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Rendering backend selector for native 3D layers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Render3dBackendKind {
    /// Real-time / cinema-grade `wgpu` PBR rasterization pipeline (Metal / Vulkan / DX12).
    #[default]
    RasterPbr,
    /// WGSL GPU Compute BVH Path Tracing backend (M4).
    #[serde(alias = "pathtrace")]
    PathTrace,
}

/// Quality preset controlling MSAA, shadow map resolution, texture page budget, IBL resolution, and post-processing tap counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Quality3dPreset {
    /// Fast preview quality (1x MSAA, 1024 shadows, compact IBL/atlas) — used automatically by `chl preview`.
    Preview,
    /// Balanced film render quality (4x MSAA, 2048 shadows, 1 hero page, full bloom + AgX).
    #[default]
    Standard,
    /// High-resolution mastering quality (4x MSAA, 4096 shadows, 2K/4K hero pages, 1024 IBL).
    Cinema,
    /// Reference offline mastering quality (maximum hero page & IBL budget, higher PathTrace SPP).
    Reference,
}

/// M9: Asset / material fidelity tier controlling texture retention and PathTrace hero page allocation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AssetQualityTier {
    Preview,
    #[default]
    Standard,
    High,
    Hero,
    Cinema,
    Reference,
}

impl AssetQualityTier {
    pub fn is_hero_priority(self) -> bool {
        matches!(
            self,
            AssetQualityTier::Hero | AssetQualityTier::Cinema | AssetQualityTier::Reference
        )
    }
}

/// Physical tone-mapping curve applied to linear HDR output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ToneMapMode {
    /// Modern filmic AgX tone mapper (natural highlight desaturation; Blender 4.2+ parity).
    #[default]
    Agx,
    /// ACES Filmic approximation (high contrast cinema look).
    Aces,
    /// Neutral Reinhard-extended curve.
    Reinhard,
}

/// M6: One-line cinematic atmospheric grading & optical filter presets (applied in GPU linear HDR).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CinemaLookPreset {
    /// Neutral AgX baseline (zero color cast; default for backward compatibility).
    #[default]
    Neutral,
    /// Cool Nordic winter cinema: indigo-slate shadows, crisp ice-cyan aerial wash, warm amber practicals, gentle Pro-Mist.
    NordicWinter,
    /// Classic Kodak 2383 35mm print film: deep teal shadows, creamy golden highlights, red-orange halation & fine grain.
    #[serde(rename = "kodak_2383", alias = "kodak2383")]
    Kodak2383,
    /// Fujifilm Eterna cinema stock: soft low-contrast pastel shadows, delicate emerald-cyan midtones, creamy highlight rolloff.
    FujiEterna,
    /// Neo-noir Blade Runner cyberpunk: rich teal-orange split toning, horizontal anamorphic lens streaks & moody contrast.
    BladeRunner,
    /// Wong Kar-Wai neon rain cinema: nostalgic emerald shadows, sodium-gold midtones, heavy Pro-Mist & 35mm halation.
    WongKarWai,
    /// Warm golden-hour nostalgia: 5800K amber highlights, soft sepia-violet shadows, dreamy Pro-Mist glow.
    GoldenNostalgia,
    /// Crisp moonlit neo-noir: desaturated silver-steel palette, punchy contrast, deep optical vignette & subtle grain.
    MoonlitNoir,
    /// Luminous Makoto Shinkai / dreamy anime atmosphere: high vibrance, airy cyan shadows & radiant Pro-Mist bloom.
    DreamyAnime,
    /// Eerie liminal / sickly fluorescent atmosphere: cold green-cyan cast, desaturated shadows, subtle barrel warp & grain.
    EerieLiminal,
}

/// Built-in procedural physical sky presets (used when no custom `.hdr` HDRI is provided).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SkyPreset3d {
    /// Late-night overcast urban sky with subtle sodium/cyan cloud bounce.
    #[default]
    NightOvercast,
    /// Clear daytime Rayleigh-Mie sky with bright sun.
    ClearDay,
    /// Low-angle warm sunset / golden hour horizon.
    GoldenHour,
    /// Cool overcast rainy daylight.
    RainyOvercast,
    /// Clean studio softbox gradient (ideal for `.glb` product / character showcases).
    StudioNeutral,
}

/// Material shading model (M1 uses `StandardPbr`; M3 extends Skin/Eye/Hair; M4 uses `ior`/`transmission`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ShadingModel3d {
    #[default]
    StandardPbr,
    /// Animated multi-wave coastal ocean water with Fresnel, shallow absorption, sun glitter & foam.
    OceanWater,
    /// Two-sided backlit foliage translucency for trees, leaves, and coastal vegetation.
    FoliageSubsurface,
    /// World-space triplanar coastal rock/cliff/grass terrain shader (zero vertical cliff UV stretching).
    TerrainTriplanar,
    /// M3: Separable Subsurface Scattering + dual-lobe skin specular.
    SkinSss,
    /// M3: Cornea refraction + iris parallax + wet tear-line.
    Eye,
    /// M3: Kajiya-Kay / Marschner anisotropic hair shading.
    Hair,
    /// Clearcoat / glass material (M4 path tracer supports full refraction).
    ClearcoatGlass,
}

/// Procedural real-world PBR texture material preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ProceduralMaterialKind {
    WetAsphalt,
    WeatheredConcrete,
    RedBrick,
    BrushedMetal,
    RustedIron,
    WetWood,
    StudioPlaster,
    /// M4: Honed/polished Carrara marble with domain-warped mineral veining.
    PolishedMarble,
    /// M4: Satin-finished dark walnut hardwood grain.
    DarkWalnutWood,
    /// M4: Architectural honed terrazzo limestone with basalt/terracotta aggregate flecks.
    TerrazzoStone,
    /// M4: Soft woven natural linen fabric twill.
    WovenLinen,
    /// M5: Compacted winter snow with micro-crystalline normal sparkle and cool subsurface tint.
    PackedSnow,
    /// M7: 1990s glazed exterior ceramic mosaic tile with recessed dark grout & vertical rain stains.
    CeramicMosaicTile,
    /// M7: Sand-cast iron under glossy orange-peel enamel paint with subtle oxidized micro-pits.
    PaintedCastIron,
    /// M7: Ribbed galvanized corrugated shutter/sheet metal with oily valley grime & brushed crests.
    CorrugatedMetal,
    /// M7: Interlocking beveled granite sidewalk pavers with mineral flecks & damp sandy joints.
    GranitePaver,
    /// M7: High-density micro-grooved black vinyl LP surface with crisp radial specular sheen.
    VinylGrooves,
    /// M7: Heavy tactile waterproof canvas/nylon weave for awnings, umbrellas & acoustic foam.
    TactileFabric,
    /// M7: Aged weathered stucco plaster with Voronoi hairline cracks & damp patches.
    CrackedPlaster,
    /// M7: Patinated directional brushed brass with micro-scratches & warm roughness breakup.
    BrushedBrass,
    /// M15+: Continuous satin walnut solid-wood grain for furniture (no floor-plank tile seams).
    WalnutFurniture,
}

/// M11: Real-world layered surface response presets (combinable with any base texture/procedural material).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SurfaceLayerPreset {
    /// Subtle neutral world-space macro/micro breakup without explicit aging or wetness.
    #[default]
    None,
    /// Weathered architectural concrete: chipped pale edges, wall-foot damp stains, crevice grime & porous rain darkening.
    AgedConcrete,
    /// Aged exterior/interior timber: rubbed sapwood edges, dusty ledges, grain micro-relief & porous darkening.
    WeatheredWood,
    /// Painted industrial/architectural metal: chipped paint revealing bare steel along convex edges & rust in cavities.
    PaintedRustedMetal,
    /// Wet asphalt road: porous aggregate darkening, organic reflective puddles & macro tar breakup.
    WetAsphaltRoad,
    /// Heavy canvas / linen fabric: tactile high-frequency weave micro-normal, faded folds & crevice dirt.
    TactileFabric,
    /// Architectural glass: subtle frame-edge dust/grime & condensation roughness modulation.
    ArchitecturalGlass,
}

/// M11: Optional per-layer surface overrides layered on top of a `SurfaceLayerPreset` (or neutral baseline).
/// Unspecified (`None`) fields inherit cleanly from `surface_preset`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct SurfaceLayers3dSpec {
    // 1. Macro Layer (world-space low-frequency anti-tiling variation)
    #[serde(default)]
    pub macro_scale: Option<f32>,
    #[serde(default)]
    pub macro_albedo_var: Option<f32>,
    #[serde(default)]
    pub macro_roughness_var: Option<f32>,

    // 2. Micro Layer (distance-filtered high-frequency normal & roughness micro-relief)
    #[serde(default)]
    pub micro_scale: Option<f32>,
    #[serde(default)]
    pub micro_normal_strength: Option<f32>,
    #[serde(default)]
    pub micro_roughness_var: Option<f32>,
    #[serde(default)]
    pub micro_fade_distance: Option<f32>,

    // 3. Wear Layer (convex curvature edge chipping / rubbed paint / exposed substrate)
    #[serde(default)]
    pub wear_strength: Option<f32>,
    #[serde(default)]
    pub wear_edge_bias: Option<f32>,
    #[serde(default)]
    pub wear_color: Option<[f32; 3]>,
    #[serde(default)]
    pub wear_roughness: Option<f32>,
    #[serde(default)]
    pub wear_metallic: Option<f32>,

    // 4. Dirt Layer (upward dust, wall-foot splash/damp band, concave cavity grime/rust)
    #[serde(default)]
    pub dirt_strength: Option<f32>,
    #[serde(default)]
    pub dirt_color: Option<[f32; 3]>,
    #[serde(default)]
    pub dirt_roughness: Option<f32>,
    #[serde(default)]
    pub dust_up_strength: Option<f32>,
    #[serde(default)]
    pub wall_foot_height: Option<f32>,
    #[serde(default)]
    pub wall_foot_strength: Option<f32>,
    #[serde(default)]
    pub cavity_dirt_strength: Option<f32>,

    // 5. Wetness Layer (local wetness, rain exposure masking, puddles & porous darkening)
    #[serde(default)]
    pub wetness: Option<f32>,
    #[serde(default)]
    pub rain_exposure: Option<f32>,
    #[serde(default)]
    pub puddle_strength: Option<f32>,
    #[serde(default)]
    pub puddle_level: Option<f32>,
    #[serde(default)]
    pub porosity: Option<f32>,
}

/// M11: Fully resolved concrete 7-layer surface parameters packed identically for Raster PBR and PathTrace.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResolvedSurfaceLayers {
    pub macro_scale: f32,
    pub macro_albedo_var: f32,
    pub macro_roughness_var: f32,
    pub micro_scale: f32,
    pub micro_normal_strength: f32,
    pub micro_roughness_var: f32,
    pub micro_fade_distance: f32,
    pub wear_strength: f32,
    pub wear_edge_bias: f32,
    pub wear_color: [f32; 3],
    pub wear_roughness: f32,
    pub wear_metallic: f32,
    pub dirt_strength: f32,
    pub dirt_color: [f32; 3],
    pub dirt_roughness: f32,
    pub dust_up_strength: f32,
    pub wall_foot_height: f32,
    pub wall_foot_strength: f32,
    pub cavity_dirt_strength: f32,
    pub wetness: f32,
    pub rain_exposure: f32,
    pub puddle_strength: f32,
    pub puddle_level: f32,
    pub porosity: f32,
}

impl Default for ResolvedSurfaceLayers {
    fn default() -> Self {
        SurfaceLayerPreset::None.defaults()
    }
}

impl SurfaceLayerPreset {
    pub fn defaults(self) -> ResolvedSurfaceLayers {
        match self {
            SurfaceLayerPreset::None => ResolvedSurfaceLayers {
                macro_scale: 0.38,
                macro_albedo_var: 0.08,
                macro_roughness_var: 0.10,
                micro_scale: 11.5,
                micro_normal_strength: 0.035,
                micro_roughness_var: 0.04,
                micro_fade_distance: 18.0,
                wear_strength: 0.0,
                wear_edge_bias: 0.85,
                wear_color: [0.68, 0.68, 0.70],
                wear_roughness: 0.32,
                wear_metallic: 0.0,
                dirt_strength: 0.0,
                dirt_color: [0.14, 0.13, 0.11],
                dirt_roughness: 0.90,
                dust_up_strength: 0.0,
                wall_foot_height: 0.95,
                wall_foot_strength: 0.0,
                cavity_dirt_strength: 0.0,
                wetness: 0.0,
                rain_exposure: 1.0,
                puddle_strength: 0.0,
                puddle_level: 0.48,
                porosity: 0.65,
            },
            SurfaceLayerPreset::AgedConcrete => ResolvedSurfaceLayers {
                macro_scale: 0.32,
                macro_albedo_var: 0.14,
                macro_roughness_var: 0.16,
                micro_scale: 14.0,
                micro_normal_strength: 0.065,
                micro_roughness_var: 0.06,
                micro_fade_distance: 16.0,
                wear_strength: 0.30,
                wear_edge_bias: 0.85,
                wear_color: [0.58, 0.56, 0.52],
                wear_roughness: 0.72,
                wear_metallic: 0.0,
                dirt_strength: 0.55,
                dirt_color: [0.10, 0.095, 0.085],
                dirt_roughness: 0.92,
                dust_up_strength: 0.25,
                wall_foot_height: 1.10,
                wall_foot_strength: 0.65,
                cavity_dirt_strength: 0.58,
                wetness: 0.0,
                rain_exposure: 1.0,
                puddle_strength: 0.18,
                puddle_level: 0.45,
                porosity: 0.88,
            },
            SurfaceLayerPreset::WeatheredWood => ResolvedSurfaceLayers {
                macro_scale: 0.42,
                macro_albedo_var: 0.14,
                macro_roughness_var: 0.15,
                micro_scale: 16.0,
                micro_normal_strength: 0.055,
                micro_roughness_var: 0.06,
                micro_fade_distance: 14.0,
                wear_strength: 0.45,
                wear_edge_bias: 0.82,
                wear_color: [0.46, 0.34, 0.22],
                wear_roughness: 0.68,
                wear_metallic: 0.0,
                dirt_strength: 0.42,
                dirt_color: [0.09, 0.08, 0.065],
                dirt_roughness: 0.90,
                dust_up_strength: 0.28,
                wall_foot_height: 0.70,
                wall_foot_strength: 0.38,
                cavity_dirt_strength: 0.52,
                wetness: 0.0,
                rain_exposure: 1.0,
                puddle_strength: 0.08,
                puddle_level: 0.44,
                porosity: 0.78,
            },
            SurfaceLayerPreset::PaintedRustedMetal => ResolvedSurfaceLayers {
                macro_scale: 0.48,
                macro_albedo_var: 0.11,
                macro_roughness_var: 0.16,
                micro_scale: 18.0,
                micro_normal_strength: 0.048,
                micro_roughness_var: 0.05,
                micro_fade_distance: 14.0,
                wear_strength: 0.62,
                wear_edge_bias: 0.92,
                wear_color: [0.64, 0.66, 0.69],
                wear_roughness: 0.26,
                wear_metallic: 0.92,
                dirt_strength: 0.52,
                dirt_color: [0.22, 0.085, 0.035],
                dirt_roughness: 0.88,
                dust_up_strength: 0.22,
                wall_foot_height: 0.75,
                wall_foot_strength: 0.42,
                cavity_dirt_strength: 0.68,
                wetness: 0.0,
                rain_exposure: 1.0,
                puddle_strength: 0.05,
                puddle_level: 0.42,
                porosity: 0.22,
            },
            SurfaceLayerPreset::WetAsphaltRoad => ResolvedSurfaceLayers {
                macro_scale: 0.24,
                macro_albedo_var: 0.16,
                macro_roughness_var: 0.18,
                micro_scale: 22.0,
                micro_normal_strength: 0.075,
                micro_roughness_var: 0.07,
                micro_fade_distance: 18.0,
                wear_strength: 0.18,
                wear_edge_bias: 0.70,
                wear_color: [0.22, 0.22, 0.23],
                wear_roughness: 0.65,
                wear_metallic: 0.0,
                dirt_strength: 0.30,
                dirt_color: [0.12, 0.115, 0.105],
                dirt_roughness: 0.90,
                dust_up_strength: 0.08,
                wall_foot_height: 0.0,
                wall_foot_strength: 0.0,
                cavity_dirt_strength: 0.35,
                wetness: 0.68,
                rain_exposure: 1.0,
                puddle_strength: 0.82,
                puddle_level: 0.52,
                porosity: 0.92,
            },
            SurfaceLayerPreset::TactileFabric => ResolvedSurfaceLayers {
                macro_scale: 0.55,
                macro_albedo_var: 0.12,
                macro_roughness_var: 0.10,
                micro_scale: 28.0,
                micro_normal_strength: 0.085,
                micro_roughness_var: 0.06,
                micro_fade_distance: 12.0,
                wear_strength: 0.22,
                wear_edge_bias: 0.75,
                wear_color: [0.68, 0.66, 0.62],
                wear_roughness: 0.92,
                wear_metallic: 0.0,
                dirt_strength: 0.38,
                dirt_color: [0.13, 0.12, 0.10],
                dirt_roughness: 0.94,
                dust_up_strength: 0.20,
                wall_foot_height: 0.45,
                wall_foot_strength: 0.25,
                cavity_dirt_strength: 0.45,
                wetness: 0.0,
                rain_exposure: 1.0,
                puddle_strength: 0.0,
                puddle_level: 0.50,
                porosity: 0.85,
            },
            SurfaceLayerPreset::ArchitecturalGlass => ResolvedSurfaceLayers {
                macro_scale: 0.45,
                macro_albedo_var: 0.02,
                macro_roughness_var: 0.05,
                micro_scale: 12.0,
                micro_normal_strength: 0.008,
                micro_roughness_var: 0.02,
                micro_fade_distance: 12.0,
                wear_strength: 0.0,
                wear_edge_bias: 0.5,
                wear_color: [0.90, 0.92, 0.94],
                wear_roughness: 0.15,
                wear_metallic: 0.0,
                dirt_strength: 0.22,
                dirt_color: [0.36, 0.35, 0.33],
                dirt_roughness: 0.42,
                dust_up_strength: 0.18,
                wall_foot_height: 0.35,
                wall_foot_strength: 0.22,
                cavity_dirt_strength: 0.35,
                wetness: 0.0,
                rain_exposure: 1.0,
                puddle_strength: 0.0,
                puddle_level: 0.50,
                porosity: 0.0,
            },
        }
    }

    pub fn resolve(self, overrides: Option<&SurfaceLayers3dSpec>) -> ResolvedSurfaceLayers {
        let mut r = self.defaults();
        if let Some(o) = overrides {
            if let Some(v) = o.macro_scale {
                r.macro_scale = v.clamp(0.02, 16.0);
            }
            if let Some(v) = o.macro_albedo_var {
                r.macro_albedo_var = v.clamp(0.0, 0.6);
            }
            if let Some(v) = o.macro_roughness_var {
                r.macro_roughness_var = v.clamp(0.0, 0.6);
            }
            if let Some(v) = o.micro_scale {
                r.micro_scale = v.clamp(0.5, 96.0);
            }
            if let Some(v) = o.micro_normal_strength {
                r.micro_normal_strength = v.clamp(0.0, 0.35);
            }
            if let Some(v) = o.micro_roughness_var {
                r.micro_roughness_var = v.clamp(0.0, 0.4);
            }
            if let Some(v) = o.micro_fade_distance {
                r.micro_fade_distance = v.clamp(1.0, 120.0);
            }
            if let Some(v) = o.wear_strength {
                r.wear_strength = v.clamp(0.0, 1.0);
            }
            if let Some(v) = o.wear_edge_bias {
                r.wear_edge_bias = v.clamp(0.0, 1.0);
            }
            if let Some(v) = o.wear_color {
                r.wear_color = [
                    v[0].clamp(0.0, 1.0),
                    v[1].clamp(0.0, 1.0),
                    v[2].clamp(0.0, 1.0),
                ];
            }
            if let Some(v) = o.wear_roughness {
                r.wear_roughness = v.clamp(0.02, 1.0);
            }
            if let Some(v) = o.wear_metallic {
                r.wear_metallic = v.clamp(0.0, 1.0);
            }
            if let Some(v) = o.dirt_strength {
                r.dirt_strength = v.clamp(0.0, 1.0);
            }
            if let Some(v) = o.dirt_color {
                r.dirt_color = [
                    v[0].clamp(0.0, 1.0),
                    v[1].clamp(0.0, 1.0),
                    v[2].clamp(0.0, 1.0),
                ];
            }
            if let Some(v) = o.dirt_roughness {
                r.dirt_roughness = v.clamp(0.05, 1.0);
            }
            if let Some(v) = o.dust_up_strength {
                r.dust_up_strength = v.clamp(0.0, 1.0);
            }
            if let Some(v) = o.wall_foot_height {
                r.wall_foot_height = v.clamp(0.0, 12.0);
            }
            if let Some(v) = o.wall_foot_strength {
                r.wall_foot_strength = v.clamp(0.0, 1.0);
            }
            if let Some(v) = o.cavity_dirt_strength {
                r.cavity_dirt_strength = v.clamp(0.0, 1.0);
            }
            if let Some(v) = o.wetness {
                r.wetness = v.clamp(0.0, 1.0);
            }
            if let Some(v) = o.rain_exposure {
                r.rain_exposure = v.clamp(0.0, 1.0);
            }
            if let Some(v) = o.puddle_strength {
                r.puddle_strength = v.clamp(0.0, 1.0);
            }
            if let Some(v) = o.puddle_level {
                r.puddle_level = v.clamp(0.05, 0.95);
            }
            if let Some(v) = o.porosity {
                r.porosity = v.clamp(0.0, 1.0);
            }
        }
        r
    }
}

/// Complete PBR material description for procedural objects or glTF overrides.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Material3dSpec {
    #[serde(default)]
    pub shading_model: ShadingModel3d,
    #[serde(default)]
    pub procedural: Option<ProceduralMaterialKind>,
    #[serde(default = "default_albedo")]
    pub base_color: [f32; 4],
    #[serde(default = "default_roughness")]
    pub roughness: f32,
    #[serde(default)]
    pub metallic: f32,
    #[serde(default)]
    pub emissive: [f32; 3],
    #[serde(default = "default_one")]
    pub emissive_strength: f32,
    #[serde(default = "default_one")]
    pub uv_scale: f32,
    /// Optional external image texture paths (relative to script dir).
    #[serde(default)]
    pub albedo_map: Option<PathBuf>,
    #[serde(default)]
    pub normal_map: Option<PathBuf>,
    #[serde(default)]
    pub roughness_metallic_map: Option<PathBuf>,
    /// Index of refraction (default 1.5; used by Fresnel / M4 PathTrace).
    #[serde(default = "default_ior")]
    pub ior: f32,
    /// Transmission factor [0..1] (used by ClearcoatGlass / M4 PathTrace).
    #[serde(default)]
    pub transmission: f32,
    /// M4 clearcoat lacquer layer strength [0..1] (ceramic glaze, varnished wood, car paint).
    #[serde(default)]
    pub clearcoat: f32,
    /// M4 clearcoat top-coat roughness [0.02..0.5].
    #[serde(default = "default_clearcoat_roughness")]
    pub clearcoat_roughness: f32,
    /// M4 Beer-Lambert absorption distance in meters for tinted glass/crystal (`base_color` at this thickness).
    #[serde(default = "default_absorption_distance")]
    pub absorption_distance: f32,
    /// M11: Alpha cutout threshold in `(0..1]` for transparent decals (road markings, cracks, posters, foliage cards).
    #[serde(default)]
    pub alpha_cutoff: f32,
    /// M11: Optional real-world layered surface preset (`aged_concrete`, `weathered_wood`, `painted_rusted_metal`, `wet_asphalt_road`, `tactile_fabric`, `architectural_glass`).
    #[serde(default)]
    pub surface_preset: SurfaceLayerPreset,
    /// M11: Optional explicit per-layer overrides (Macro / Micro / Wear / Dirt / Wetness).
    #[serde(default)]
    pub layers: Option<SurfaceLayers3dSpec>,
    /// M9: Optional quality tier for texture page allocation (`preview|standard|high|hero|cinema|reference`).
    #[serde(default)]
    pub quality_tier: Option<AssetQualityTier>,
    /// M9: Explicitly mark this material as a near-camera hero asset to protect 2K/4K texture fidelity.
    #[serde(default)]
    pub hero: bool,
    /// M9: Physical real-world tile coverage in meters (informational / UV calibration).
    #[serde(default)]
    pub meters_per_tile: Option<f32>,
    /// M9: Optional logical asset ID from `assets/catalog.yaml`.
    #[serde(default)]
    pub asset_id: Option<String>,
}

impl Default for Material3dSpec {
    fn default() -> Self {
        Self {
            shading_model: ShadingModel3d::StandardPbr,
            procedural: None,
            base_color: default_albedo(),
            roughness: default_roughness(),
            metallic: 0.0,
            emissive: [0.0, 0.0, 0.0],
            emissive_strength: 1.0,
            uv_scale: 1.0,
            albedo_map: None,
            normal_map: None,
            roughness_metallic_map: None,
            ior: default_ior(),
            transmission: 0.0,
            clearcoat: 0.0,
            clearcoat_roughness: default_clearcoat_roughness(),
            absorption_distance: default_absorption_distance(),
            alpha_cutoff: 0.0,
            surface_preset: SurfaceLayerPreset::None,
            layers: None,
            quality_tier: None,
            hero: false,
            meters_per_tile: None,
            asset_id: None,
        }
    }
}

/// Milestone 4 + M13 WGSL GPU Compute Path Tracing configuration.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Pathtrace3dSpec {
    /// Samples per pixel override (`None` uses Quality preset default: Preview=8, Standard=24, Cinema=64).
    #[serde(default)]
    pub spp: Option<u32>,
    /// Maximum Monte Carlo bounce depth (default 6; crystal/glass benefits from 6–8).
    #[serde(default = "default_max_bounces")]
    pub max_bounces: u32,
    /// Indirect radiance firefly clamp (default 12.0; suppresses caustic hot-pixel speckles).
    #[serde(default = "default_firefly_clamp")]
    pub firefly_clamp: f32,
    /// Enable 4-pass À-Trous albedo/normal/depth edge-aware wavelet denoiser (default true).
    #[serde(default = "default_true")]
    pub denoise: bool,
    /// M13: Enable SVGF-style cross-frame temporal reprojection & variance-guided denoising (default true).
    /// Automatically resets on shot cuts, time jumps / random-access seeks, or camera teleports.
    #[serde(default = "default_true")]
    pub temporal_denoise: bool,
    /// M13: Enable two-pass variance-guided adaptive sampling (skips already-converged pixels; default true).
    #[serde(default = "default_true")]
    pub adaptive_sampling: bool,
    /// M13: Relative standard error convergence threshold for adaptive sampling (default 0.028).
    #[serde(default = "default_adaptive_noise_threshold")]
    pub adaptive_noise_threshold: f32,
    /// M13: Minimum exponential moving average blend weight for temporal history (default 0.08 ≈ 12 frames).
    #[serde(default = "default_temporal_alpha_min")]
    pub temporal_alpha_min: f32,
}

impl Default for Pathtrace3dSpec {
    fn default() -> Self {
        Self {
            spp: None,
            max_bounces: default_max_bounces(),
            firefly_clamp: default_firefly_clamp(),
            denoise: true,
            temporal_denoise: true,
            adaptive_sampling: true,
            adaptive_noise_threshold: default_adaptive_noise_threshold(),
            temporal_alpha_min: default_temporal_alpha_min(),
        }
    }
}

/// Environment lighting, sky, atmospheric fog, and precipitation settings.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Environment3dSpec {
    #[serde(default)]
    pub sky: SkyPreset3d,
    /// Optional `.hdr` (Radiance RGBE) equirectangular environment map for real IBL lighting.
    #[serde(default)]
    pub hdri_path: Option<PathBuf>,
    /// M9: Optional quality override for IBL cubemap & prefilter baking (defaults to scene quality).
    #[serde(default)]
    pub hdri_quality: Option<Quality3dPreset>,
    /// Environment / IBL intensity multiplier (default 1.0).
    #[serde(default = "default_one")]
    pub ibl_intensity: f32,
    /// Sun elevation angle in degrees (used by physical sky presets).
    #[serde(default = "default_sun_elevation")]
    pub sun_elevation_deg: f32,
    /// Sun azimuth angle in degrees (0 = +Z, 90 = +X).
    #[serde(default = "default_sun_azimuth")]
    pub sun_azimuth_deg: f32,
    /// Exponential distance/height fog density (0 = off, typical 0.01..0.06).
    #[serde(default)]
    pub fog_density: f32,
    /// Exponential height fog vertical falloff rate.
    #[serde(default = "default_fog_falloff")]
    pub fog_height_falloff: f32,
    /// Fog scattering color in linear RGB.
    #[serde(default = "default_fog_color")]
    pub fog_color: [f32; 3],
    /// Rain streak intensity [0.0..1.0] (used by outdoor worlds & weather pass).
    #[serde(default)]
    pub rain_intensity: f32,
    /// Animated concentric rain-ripple normal perturbation on wet puddles [0.0..1.0].
    #[serde(default)]
    pub rain_ripples: f32,
    /// Shadow-sampled volumetric fog & god-ray scattering intensity [0.0..2.0].
    #[serde(default = "default_volumetric_intensity")]
    pub volumetric_intensity: f32,
    /// Henyey-Greenstein Mie forward-scattering anisotropy g in [-0.2..0.92].
    #[serde(default = "default_volumetric_anisotropy")]
    pub volumetric_anisotropy: f32,
    /// M5: Procedural night sky starfield intensity [0.0..2.0].
    #[serde(default)]
    pub starfield_intensity: f32,
    /// M5: Procedural polar aurora curtain intensity [0.0..2.0].
    #[serde(default)]
    pub aurora_intensity: f32,
    /// M5: Primary aurora emission color (default emerald green).
    #[serde(default = "default_aurora_a")]
    pub aurora_color_a: [f32; 3],
    /// M5: Secondary upper aurora emission color (default ice violet/cyan).
    #[serde(default = "default_aurora_b")]
    pub aurora_color_b: [f32; 3],
    /// M5: Procedural storm lightning flash intensity [0.0..2.0].
    #[serde(default)]
    pub lightning_intensity: f32,
    /// M5: Deterministic seed for storm lightning flash cadence.
    #[serde(default = "default_scene_seed")]
    pub lightning_seed: u64,
    /// M14: Global wind direction vector in world XZ (normalized automatically in shaders).
    #[serde(default = "default_wind_direction")]
    pub wind_direction: [f32; 3],
    /// M14: Global wind speed in m/s (0.0 = calm; drives foliage/wire sway, particles, and fog drift).
    #[serde(default)]
    pub wind_speed: f32,
    /// M14: Wind gust turbulence intensity [0.0..1.0].
    #[serde(default = "default_wind_gust")]
    pub wind_gust: f32,
    /// M14: Surface water/river current velocity vector in XZ (m/s).
    #[serde(default = "default_water_current")]
    pub water_current: [f32; 2],
    /// M14: Volumetric fog drift multiplier along `wind_direction`.
    #[serde(default = "default_fog_flow_speed")]
    pub fog_flow_speed: f32,
}

impl Default for Environment3dSpec {
    fn default() -> Self {
        Self {
            sky: SkyPreset3d::NightOvercast,
            hdri_path: None,
            hdri_quality: None,
            ibl_intensity: 1.0,
            sun_elevation_deg: default_sun_elevation(),
            sun_azimuth_deg: default_sun_azimuth(),
            fog_density: 0.015,
            fog_height_falloff: default_fog_falloff(),
            fog_color: default_fog_color(),
            rain_intensity: 0.0,
            rain_ripples: 0.0,
            volumetric_intensity: default_volumetric_intensity(),
            volumetric_anisotropy: default_volumetric_anisotropy(),
            starfield_intensity: 0.0,
            aurora_intensity: 0.0,
            aurora_color_a: default_aurora_a(),
            aurora_color_b: default_aurora_b(),
            lightning_intensity: 0.0,
            lightning_seed: default_scene_seed(),
            wind_direction: default_wind_direction(),
            wind_speed: 0.0,
            wind_gust: default_wind_gust(),
            water_current: default_water_current(),
            fog_flow_speed: default_fog_flow_speed(),
        }
    }
}

/// M5: Declarative GPU-accelerated, depth-tested 3D venue & atmospheric VFX emitter.
/// Works identically in both `raster_pbr` and `pathtrace` backends (composited into HDR before Bloom & AgX).
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SceneVfx3dSpec {
    /// Camera-following 3D swirling snowfall volume with foreground bokeh flakes and light scattering.
    Snowfall {
        #[serde(default = "default_vfx_density")]
        density: f32,
        #[serde(default = "default_snow_size")]
        size: f32,
        #[serde(default = "default_snow_wind")]
        wind: [f32; 3],
        #[serde(default = "default_one")]
        turbulence: f32,
        #[serde(default = "default_snow_color")]
        color: [f32; 3],
        #[serde(default = "default_volume_radius")]
        volume_radius: f32,
    },
    /// Camera-following 3D velocity-aligned rain streaks lit by scene lights.
    Rain {
        #[serde(default = "default_vfx_density")]
        density: f32,
        #[serde(default = "default_rain_streak_len")]
        streak_length: f32,
        #[serde(default = "default_rain_wind")]
        wind: [f32; 3],
        #[serde(default = "default_rain_color")]
        color: [f32; 3],
        #[serde(default = "default_volume_radius")]
        volume_radius: f32,
    },
    /// Positioned soft billowing smoke / chimney plume / fountain steam emitter with soft depth feathering.
    Smoke {
        pos: [f32; 3],
        #[serde(default = "default_smoke_emit_radius")]
        emit_radius: f32,
        #[serde(default = "default_smoke_rise_height")]
        rise_height: f32,
        #[serde(default = "default_smoke_rise_speed")]
        rise_speed: f32,
        #[serde(default = "default_smoke_spread")]
        spread: f32,
        #[serde(default = "default_smoke_wind")]
        wind: [f32; 3],
        #[serde(default = "default_smoke_color")]
        color: [f32; 3],
        #[serde(default = "default_smoke_opacity")]
        opacity: f32,
        #[serde(default = "default_smoke_size")]
        particle_size: f32,
        #[serde(default = "default_smoke_count")]
        count: u32,
    },
    /// High-HDR glowing embers, sparks, fireflies, or magic motes that trigger real Bloom halos.
    Embers {
        #[serde(default)]
        pos: [f32; 3],
        #[serde(default = "default_ember_spread")]
        spread_radius: f32,
        #[serde(default = "default_ember_height")]
        height: f32,
        #[serde(default = "default_ember_rise")]
        rise_speed: f32,
        #[serde(default = "default_ember_color")]
        color: [f32; 3],
        #[serde(default = "default_ember_intensity")]
        intensity: f32,
        #[serde(default = "default_ember_size")]
        size: f32,
        #[serde(default = "default_ember_count")]
        count: u32,
        #[serde(default = "default_ember_pulse")]
        pulse_speed: f32,
    },
    /// Subtle drifting sunlit or lamplit dust motes inside a camera-following 3D volume.
    DustMotes {
        #[serde(default = "default_vfx_density")]
        density: f32,
        #[serde(default = "default_dust_color")]
        color: [f32; 3],
        #[serde(default = "default_dust_intensity")]
        intensity: f32,
        #[serde(default = "default_dust_size")]
        size: f32,
        #[serde(default = "default_dust_radius")]
        volume_radius: f32,
    },
    /// Low-lying drifting ground mist / dry-ice fog bank hugging a horizontal surface.
    GroundMist {
        #[serde(default = "default_mist_height")]
        height: f32,
        #[serde(default = "default_mist_thickness")]
        thickness: f32,
        #[serde(default = "default_mist_radius")]
        radius: f32,
        #[serde(default)]
        center: [f32; 3],
        #[serde(default = "default_mist_color")]
        color: [f32; 3],
        #[serde(default = "default_mist_opacity")]
        opacity: f32,
        #[serde(default = "default_mist_drift")]
        drift_speed: f32,
    },
}

/// Keyframe along a 3D camera motion path (normalized clip progress `at` in [0.0..1.0]).
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Camera3dKeyframe {
    pub at: f32,
    pub pos: [f32; 3],
    pub target: [f32; 3],
    #[serde(default)]
    pub roll_deg: f32,
    /// Optional per-keyframe focal length override in mm (35mm full-frame equivalent).
    #[serde(default)]
    pub focal_length_mm: Option<f32>,
    /// Optional per-keyframe focus distance in meters (enables smooth cinematic rack focus).
    #[serde(default)]
    pub focus_distance: Option<f32>,
}

/// Physical 3D camera specification (right-handed Y-up coordinate system).
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Camera3dSpec {
    /// 35mm full-frame equivalent focal length (default 35mm cinema lens).
    #[serde(default = "default_focal_mm")]
    pub focal_length_mm: f32,
    /// M14: Physical camera sensor height in mm (default 24.0mm = 35mm full-frame; Super35 = 18.66mm; IMAX = 52.0mm).
    #[serde(default = "default_sensor_height_mm")]
    pub sensor_height_mm: f32,
    /// Optional explicit vertical FOV in degrees (overrides `focal_length_mm` & `sensor_height_mm` when set).
    #[serde(default)]
    pub fov_y_deg: Option<f32>,
    #[serde(default = "default_near")]
    pub near: f32,
    #[serde(default = "default_far")]
    pub far: f32,
    /// Physical exposure compensation in EV stops (0.0 neutral, negative darker, positive brighter).
    #[serde(default)]
    pub exposure_ev: f32,
    /// Organic handheld camera micro-shake intensity [0.0..1.0].
    #[serde(default)]
    pub handheld_shake: f32,
    /// M14: Deterministic gimbal/dolly stabilizer damping [0.0..1.0] (smooths camera inertia along motion path).
    #[serde(default)]
    pub stabilizer_damping: f32,
    /// M14: Cinema shutter angle in degrees (`0.0` = disabled; `180.0` = standard film shutter motion blur; max `360.0`).
    #[serde(default)]
    pub shutter_angle_deg: f32,
    /// M14: Sample count for depth-aware shutter motion blur (`4..=16`, default `8`).
    #[serde(default = "default_motion_blur_samples")]
    pub motion_blur_samples: u32,
    /// Physical lens aperture f-stop (e.g. `1.8`, `2.8`, `4.0`). Set to enable Bokeh Depth of Field.
    #[serde(default)]
    pub aperture_fstop: Option<f32>,
    /// Explicit manual focus distance in meters (overrides auto-focus to camera target).
    #[serde(default)]
    pub focus_distance: Option<f32>,
    /// When `aperture_fstop` is set and `focus_distance` is None, automatically tracks `distance(pos, target)`.
    #[serde(default = "default_true")]
    pub auto_focus_target: bool,
    /// Static position fallback if `keyframes` is empty.
    #[serde(default = "default_cam_pos")]
    pub pos: [f32; 3],
    /// Static look-at target fallback if `keyframes` is empty.
    #[serde(default = "default_cam_target")]
    pub target: [f32; 3],
    #[serde(default)]
    pub roll_deg: f32,
    /// Ordered camera keyframes (interpolated smoothly with cubic Hermite / Catmull-Rom easing).
    #[serde(default)]
    pub keyframes: Vec<Camera3dKeyframe>,
}

impl Default for Camera3dSpec {
    fn default() -> Self {
        Self {
            focal_length_mm: default_focal_mm(),
            sensor_height_mm: default_sensor_height_mm(),
            fov_y_deg: None,
            near: default_near(),
            far: default_far(),
            exposure_ev: 0.0,
            handheld_shake: 0.0,
            stabilizer_damping: 0.0,
            shutter_angle_deg: 0.0,
            motion_blur_samples: default_motion_blur_samples(),
            aperture_fstop: None,
            focus_distance: None,
            auto_focus_target: true,
            pos: default_cam_pos(),
            target: default_cam_target(),
            roll_deg: 0.0,
            keyframes: Vec::new(),
        }
    }
}

/// Dynamic 3D light sources (supports both legacy unitless `intensity` and M12 physical SI units).
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Light3dSpec {
    Directional {
        /// Direction the light rays travel (e.g. `[0.4, -1.0, -0.3]`).
        direction: [f32; 3],
        #[serde(default = "default_white_rgb")]
        color: [f32; 3],
        #[serde(default = "default_dir_intensity")]
        intensity: f32,
        /// M12: Physical illuminance in lux at receiver (overrides `intensity` when set; 1 scene_unit = 10 lux).
        #[serde(default)]
        lux: Option<f32>,
        /// M12: Blackbody correlated color temperature in Kelvin (1500..20000K; multiplies `color`).
        #[serde(default)]
        temperature_k: Option<f32>,
        /// M12: Angular diameter of the sun/moon disk in degrees (default 0.53° sun disk; controls soft penumbra).
        #[serde(default)]
        angular_diameter_deg: Option<f32>,
        #[serde(default = "default_true")]
        cast_shadow: bool,
        /// M12: Optional relative shadow budget priority multiplier (default 1.0).
        #[serde(default)]
        shadow_priority: Option<f32>,
    },
    Point {
        pos: [f32; 3],
        #[serde(default = "default_white_rgb")]
        color: [f32; 3],
        /// Optional target color at clip end (enables dramatic sodium -> crimson shifts).
        #[serde(default)]
        color_end: Option<[f32; 3]>,
        #[serde(default = "default_point_intensity")]
        intensity: f32,
        /// M12: Physical luminous flux in lumens (Φ; converted via I = Φ / 4π cd).
        #[serde(default)]
        lumens: Option<f32>,
        /// M12: Physical luminous intensity in candela (overrides `lumens` / `intensity` when set).
        #[serde(default)]
        candela: Option<f32>,
        /// M12: Blackbody correlated color temperature in Kelvin (1500..20000K; multiplies `color`).
        #[serde(default)]
        temperature_k: Option<f32>,
        /// M12: Physical emitter sphere radius in meters (e.g. 0.045m A60 bulb; drives inverse-square floor & soft penumbra).
        #[serde(default)]
        radius: Option<f32>,
        #[serde(default = "default_light_range")]
        range: f32,
        /// M12: Enable omnidirectional 6-face point cubemap shadow (default `false` for backward compatibility).
        #[serde(default)]
        cast_shadow: bool,
        /// M12: Optional IES photometric distribution (`downlight_narrow`, `downlight_wide`, `wall_washer`, `street_cobra`, `pendant_cone`, or path to `.ies`).
        #[serde(default)]
        ies_profile: Option<String>,
        /// M12: Optional relative shadow budget priority multiplier (default 1.0).
        #[serde(default)]
        shadow_priority: Option<f32>,
        /// Optional subtle fluorescent flicker strength [0..1].
        #[serde(default)]
        flicker: f32,
    },
    Spot {
        pos: [f32; 3],
        target: [f32; 3],
        #[serde(default = "default_white_rgb")]
        color: [f32; 3],
        #[serde(default)]
        color_end: Option<[f32; 3]>,
        #[serde(default = "default_spot_intensity")]
        intensity: f32,
        /// M12: Physical luminous flux in lumens (converted via cone solid angle Ω = 2π(1 - cos θ_outer)).
        #[serde(default)]
        lumens: Option<f32>,
        /// M12: Physical peak luminous intensity in candela.
        #[serde(default)]
        candela: Option<f32>,
        /// M12: Blackbody correlated color temperature in Kelvin (1500..20000K; multiplies `color`).
        #[serde(default)]
        temperature_k: Option<f32>,
        /// M12: Physical aperture radius in meters (controls soft shadow penumbra & specular highlight size).
        #[serde(default)]
        radius: Option<f32>,
        #[serde(default = "default_spot_range")]
        range: f32,
        #[serde(default = "default_inner_cone")]
        inner_cone_deg: f32,
        #[serde(default = "default_outer_cone")]
        outer_cone_deg: f32,
        #[serde(default = "default_true")]
        cast_shadow: bool,
        /// M12: Optional IES photometric distribution preset name or `.ies` file path.
        #[serde(default)]
        ies_profile: Option<String>,
        /// M12: Optional relative shadow budget priority multiplier (default 1.0).
        #[serde(default)]
        shadow_priority: Option<f32>,
        #[serde(default)]
        flicker: f32,
    },
    /// Physical rectangular studio softbox / architectural window area light (casts real soft penumbra shadows in both Raster & PathTrace).
    AreaRect {
        pos: [f32; 3],
        target: [f32; 3],
        #[serde(default = "default_one")]
        width: f32,
        #[serde(default = "default_one")]
        height: f32,
        #[serde(default = "default_white_rgb")]
        color: [f32; 3],
        #[serde(default = "default_area_intensity")]
        intensity: f32,
        /// M12: Physical luminous flux in lumens (converted via Lambertian luminance L = Φ / (π·W·H) cd/m²).
        #[serde(default)]
        lumens: Option<f32>,
        /// M12: Physical surface luminance in nits (cd/m²).
        #[serde(default)]
        nits: Option<f32>,
        /// M12: Blackbody correlated color temperature in Kelvin (1500..20000K; multiplies `color`).
        #[serde(default)]
        temperature_k: Option<f32>,
        /// M12: Optional effective shadow/falloff range in meters (default 24.0m).
        #[serde(default)]
        range: Option<f32>,
        /// M12: Enable budgeted soft area shadow mapping in Raster (default `true`).
        #[serde(default = "default_true")]
        cast_shadow: bool,
        /// M12: Optional relative shadow budget priority multiplier (default 1.0).
        #[serde(default)]
        shadow_priority: Option<f32>,
        /// When true, renders the glowing softbox panel geometry in reflections & camera rays.
        #[serde(default)]
        visible: bool,
    },
}

/// Primitive geometry kinds for declarative composition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Primitive3dKind {
    Plane,
    Box,
    Sphere,
    Cylinder,
}

/// Declarative per-instance transform for stamping arrays of columns, tiles, tableware, etc. in YAML.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Instance3dSpec {
    #[serde(default)]
    pub pos: [f32; 3],
    #[serde(default)]
    pub rot_deg: [f32; 3],
    #[serde(default = "default_scale_vec")]
    pub scale: [f32; 3],
}

/// High-precision parametric 3D geometry generators authored 100% declaratively in YAML scripts.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ParametricShape3d {
    /// Chamfered architectural/product box with smooth 26-region beveled edges and corners.
    BeveledBox {
        size: [f32; 3],
        #[serde(default = "default_bevel")]
        bevel: f32,
        #[serde(default = "default_one")]
        uv_per_meter: f32,
        /// M10: Apply face-area-weighted normals so flat faces stay flat and bevels roll smoothly.
        #[serde(default = "default_true")]
        weighted_normals: bool,
    },
    /// M10: Hollow beveled rectangular architectural/mechanical frame (real cutout opening, zero box overlap).
    RoundedFrame {
        width: f32,
        height: f32,
        depth: f32,
        #[serde(default = "default_frame_border")]
        border: f32,
        #[serde(default = "default_bevel")]
        bevel: f32,
        #[serde(default = "default_one")]
        uv_per_meter: f32,
    },
    /// Smooth axisymmetric solid of revolution around Y axis (`[radius, y]` profile points).
    Lathe {
        profile: Vec<[f32; 2]>,
        #[serde(default = "default_lathe_segments")]
        segments: u32,
        /// Catmull-Rom profile smoothing subdivisions per span (0 = linear, 3 = silky smooth).
        #[serde(default = "default_profile_subdiv")]
        profile_subdivisions: u32,
        #[serde(default = "default_true")]
        close_caps: bool,
    },
    /// Ear-clipped 2D polygon extruded along Z with optional front/back chamfered bevels (arches, frames, moldings).
    Extrude {
        polygon: Vec<[f32; 2]>,
        depth: f32,
        #[serde(default)]
        bevel: f32,
        #[serde(default = "default_bevel_segs")]
        bevel_segments: u32,
    },
    /// High-tessellation smooth torus ring.
    Torus {
        major_radius: f32,
        minor_radius: f32,
        #[serde(default = "default_torus_major")]
        major_segments: u32,
        #[serde(default = "default_torus_minor")]
        minor_segments: u32,
    },
    /// 3D Catmull-Rom parallel-transport swept tube (curved lamp arms, pipes, handrails, neon tubes).
    Tube {
        points: Vec<[f32; 3]>,
        radius: f32,
        #[serde(default = "default_tube_segs")]
        tubular_segments: u32,
        #[serde(default = "default_radial_segs")]
        radial_segments: u32,
        #[serde(default)]
        closed: bool,
    },
    /// Subdivided displaced surface (draped linen runner, hammered metal, organic stone slab).
    SubdivPlane {
        width: f32,
        depth: f32,
        #[serde(default = "default_subdiv_grid")]
        segs_x: u32,
        #[serde(default = "default_subdiv_grid")]
        segs_z: u32,
        #[serde(default)]
        displacement_amp: f32,
        #[serde(default = "default_one")]
        displacement_freq: f32,
        #[serde(default)]
        seed: u64,
    },
}

/// Optional glTF skeletal / node animation playback parameters.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct GltfAnimSpec {
    /// Animation clip name or index string (defaults to first animation in `.glb`).
    #[serde(default)]
    pub clip_name: Option<String>,
    #[serde(default = "default_one")]
    pub speed: f32,
    #[serde(default)]
    pub start_sec: f32,
    #[serde(default = "default_true")]
    pub loop_anim: bool,
}

/// Keyframed Morph Target / ARKit Blendshape weight track (M1 vertex pipeline + M3 facial performance).
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct BlendshapeTrack {
    pub name: String,
    #[serde(default)]
    pub start_weight: f32,
    #[serde(default)]
    pub end_weight: f32,
}

/// Transform keyframe for animated objects.
/// Omitted `rot_deg` / `scale` inherit the parent object's base `rot_deg` / `scale`.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Transform3dKeyframe {
    pub at: f32,
    pub pos: [f32; 3],
    #[serde(default)]
    pub rot_deg: Option<[f32; 3]>,
    #[serde(default)]
    pub scale: Option<[f32; 3]>,
}

/// M14: Procedural coherent wind-sway parameters for foliage, cables, cloth, and banners.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct WindSway3dSpec {
    /// Peak sway displacement amplitude in meters at reference height (default `0.08`).
    #[serde(default = "default_wind_sway_amp")]
    pub amplitude_m: f32,
    /// Primary oscillation frequency in Hz (default `1.2`).
    #[serde(default = "default_wind_sway_freq")]
    pub frequency_hz: f32,
    /// Structural stiffness damping (`0.1..=4.0`, higher = stiffer trunk/pole, default `1.0`).
    #[serde(default = "default_one")]
    pub stiffness: f32,
    /// Vertical height weight exponent (default `1.6`; anchors base at `y <= 0` with zero displacement).
    #[serde(default = "default_wind_height_exp")]
    pub height_exponent: f32,
}

impl Default for WindSway3dSpec {
    fn default() -> Self {
        Self {
            amplitude_m: default_wind_sway_amp(),
            frequency_hz: default_wind_sway_freq(),
            stiffness: 1.0,
            height_exponent: default_wind_height_exp(),
        }
    }
}

/// M14: Large-world visibility, distance-LOD band, screen-size culling, and wind-sway controls.
/// Flattened into `Object3dSpec` variants so YAML exposes `min_distance_m`, `max_distance_m`,
/// `min_screen_px`, and `wind_sway` directly as top-level object keys.
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct ObjectWorld3dSpec {
    /// Minimum camera distance in meters for this LOD representation (inclusive; `None` = 0m).
    #[serde(default)]
    pub min_distance_m: Option<f32>,
    /// Maximum camera distance in meters before culling / switching to coarser LOD (`None` = infinite).
    #[serde(default)]
    pub max_distance_m: Option<f32>,
    /// Minimum projected screen height in pixels; instances smaller than this are culled (`None` = no screen cull).
    #[serde(default)]
    pub min_screen_px: Option<f32>,
    /// Optional wind-sway animation applied coherently in raster, shadow, and pathtrace backends.
    #[serde(default)]
    pub wind_sway: Option<WindSway3dSpec>,
}

/// Scene object placed inside the 3D world.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Object3dSpec {
    /// External `glTF 2.0 / .glb` asset (meshes, PBR textures, skinning, morph targets, animations).
    Gltf {
        path: PathBuf,
        #[serde(default)]
        pos: [f32; 3],
        #[serde(default)]
        rot_deg: [f32; 3],
        #[serde(default = "default_scale_vec")]
        scale: [f32; 3],
        #[serde(default)]
        keyframes: Vec<Transform3dKeyframe>,
        #[serde(default)]
        instances: Vec<Instance3dSpec>,
        #[serde(default)]
        animation: Option<GltfAnimSpec>,
        #[serde(default)]
        blendshapes: Vec<BlendshapeTrack>,
        #[serde(default)]
        material_overrides: BTreeMap<String, Material3dSpec>,
        #[serde(default = "default_true")]
        cast_shadow: bool,
        #[serde(default, flatten)]
        world_opts: ObjectWorld3dSpec,
    },
    /// Procedural primitive mesh with full PBR material (supports procedural asphalt/concrete/metal textures).
    Primitive {
        kind: Primitive3dKind,
        #[serde(default)]
        pos: [f32; 3],
        #[serde(default)]
        rot_deg: [f32; 3],
        #[serde(default = "default_scale_vec")]
        scale: [f32; 3],
        #[serde(default)]
        keyframes: Vec<Transform3dKeyframe>,
        #[serde(default)]
        instances: Vec<Instance3dSpec>,
        #[serde(default)]
        material: Material3dSpec,
        #[serde(default = "default_true")]
        cast_shadow: bool,
        #[serde(default, flatten)]
        world_opts: ObjectWorld3dSpec,
    },
    /// High-precision parametric geometry authored 100% declaratively in YAML (`lathe`, `extrude`, `beveled_box`, `torus`, `tube`, `subdiv_plane`).
    Parametric {
        shape: ParametricShape3d,
        #[serde(default)]
        pos: [f32; 3],
        #[serde(default)]
        rot_deg: [f32; 3],
        #[serde(default = "default_scale_vec")]
        scale: [f32; 3],
        #[serde(default)]
        keyframes: Vec<Transform3dKeyframe>,
        #[serde(default)]
        instances: Vec<Instance3dSpec>,
        #[serde(default)]
        material: Material3dSpec,
        #[serde(default = "default_true")]
        cast_shadow: bool,
        #[serde(default, flatten)]
        world_opts: ObjectWorld3dSpec,
    },
}

/// Post-processing tone mapping, bloom, cinema atmospheric grading, and optical lens filters.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Post3dSpec {
    #[serde(default)]
    pub tone_map: ToneMapMode,
    #[serde(default = "default_bloom_intensity")]
    pub bloom_intensity: f32,
    #[serde(default = "default_bloom_threshold")]
    pub bloom_threshold: f32,
    #[serde(default = "default_vignette")]
    pub vignette: f32,
    #[serde(default = "default_chroma")]
    pub chromatic_aberration: f32,
    #[serde(default = "default_one")]
    pub saturation: f32,
    #[serde(default = "default_one")]
    pub contrast: f32,
    /// Ground-Truth Ambient Occlusion (GTAO) contact shadow intensity [0.0..1.5].
    #[serde(default = "default_gtao_intensity")]
    pub gtao_intensity: f32,
    /// Screen-Space Reflections (SSR) intensity on wet puddles / glossy surfaces [0.0..1.5].
    #[serde(default = "default_ssr_intensity")]
    pub ssr_intensity: f32,
    /// Maximum physical Bokeh DoF blur radius in pixels at 720p reference height.
    #[serde(default = "default_max_dof_blur")]
    pub max_dof_blur_px: f32,

    // --- M6: One-line Cinema Look Preset ---
    /// Built-in filmic color grading & optical filter look preset (`neutral`, `nordic_winter`, `kodak_2383`, etc.).
    #[serde(default)]
    pub look: CinemaLookPreset,
    /// Blend intensity of the selected `look` preset [0.0..1.5] (default 1.0).
    #[serde(default = "default_one")]
    pub look_strength: f32,

    // --- M6: Cinema Color Grading Suite ---
    /// White balance color temperature shift [-1.0 cool blue .. +1.0 warm golden].
    #[serde(default)]
    pub temperature: f32,
    /// White balance green-magenta tint shift [-1.0 green .. +1.0 magenta].
    #[serde(default)]
    pub tint: f32,
    /// Smart vibrance boost [-1.0..1.0] (lifts muted hues without clipping neon/windows).
    #[serde(default)]
    pub vibrance: f32,
    /// Filmic matte black toe lift [0.0..0.14] (faded 35mm print blacks).
    #[serde(default)]
    pub black_lift: f32,
    /// Local midtone clarity / micro-contrast [-0.6 dreamy soft .. +1.0 crisp punch].
    #[serde(default)]
    pub clarity: f32,
    /// Split-toning shadow color tint (linear RGB).
    #[serde(default = "default_pure_white")]
    pub shadow_tint: [f32; 3],
    /// Split-toning shadow strength [0.0..1.0].
    #[serde(default)]
    pub shadow_tint_strength: f32,
    /// Split-toning highlight color tint (linear RGB).
    #[serde(default = "default_pure_white")]
    pub highlight_tint: [f32; 3],
    /// Split-toning highlight strength [0.0..1.0].
    #[serde(default)]
    pub highlight_tint_strength: f32,
    /// 3-Way Color Wheel Lift (additive shadow offset, default `[0, 0, 0]`).
    #[serde(default)]
    pub lift: [f32; 3],
    /// 3-Way Color Wheel Gamma (midtone power multiplier, default `[1, 1, 1]`).
    #[serde(default = "default_pure_white")]
    pub gamma: [f32; 3],
    /// 3-Way Color Wheel Gain (highlight multiplier, default `[1, 1, 1]`).
    #[serde(default = "default_pure_white")]
    pub gain: [f32; 3],

    // --- M6: Physical Optical Cinema Lens Filters ---
    /// 35mm celluloid red-orange film halation aura around intense highlights [0.0..1.5].
    #[serde(default)]
    pub halation_intensity: f32,
    /// Tiffen Black Pro-Mist soft optical diffusion veil [0.0..1.0].
    #[serde(default)]
    pub promist_intensity: f32,
    /// Anamorphic horizontal lens flare streak intensity across bright lights [0.0..1.5].
    #[serde(default)]
    pub anamorphic_flare: f32,
    /// Anamorphic streak tint color (default cool cinema cyan `[0.42, 0.72, 1.0]`).
    #[serde(default = "default_anamorphic_tint")]
    pub anamorphic_tint: [f32; 3],
    /// Radial optical lens distortion [-0.25 pincushion .. +0.25 barrel] with edge auto-zoom.
    #[serde(default)]
    pub lens_distortion: f32,
    /// Organic luminance-weighted 35mm photographic film grain [0.0..1.0] (default 0.0).
    #[serde(default)]
    pub film_grain: f32,
    /// Tinted vignette edge color (default pure black `[0, 0, 0]`).
    #[serde(default)]
    pub vignette_color: [f32; 3],

    // --- M6: Depth-Based Aerial Perspective Atmosphere ---
    /// Distance-graded atmospheric tint density [0.0..1.0] driven by exact scene depth.
    #[serde(default)]
    pub aerial_density: f32,
    /// Distance in meters where aerial perspective begins blending (default 10.0m).
    #[serde(default = "default_aerial_start")]
    pub aerial_start_m: f32,
    /// Atmospheric aerial perspective color tint (linear RGB).
    #[serde(default = "default_aerial_tint")]
    pub aerial_tint: [f32; 3],

    // --- M6: Custom Industry `.cube` 3D LUT Import ---
    /// Optional path to a standard Adobe/DaVinci `.cube` 3D LUT file (relative to script dir).
    #[serde(default)]
    pub lut_path: Option<PathBuf>,
    /// 3D LUT blend strength [0.0..1.0] (default 1.0 when `lut_path` is set).
    #[serde(default = "default_one")]
    pub lut_intensity: f32,
}

impl Default for Post3dSpec {
    fn default() -> Self {
        Self {
            tone_map: ToneMapMode::Agx,
            bloom_intensity: default_bloom_intensity(),
            bloom_threshold: default_bloom_threshold(),
            vignette: default_vignette(),
            chromatic_aberration: default_chroma(),
            saturation: 1.0,
            contrast: 1.0,
            gtao_intensity: default_gtao_intensity(),
            ssr_intensity: default_ssr_intensity(),
            max_dof_blur_px: default_max_dof_blur(),
            look: CinemaLookPreset::Neutral,
            look_strength: 1.0,
            temperature: 0.0,
            tint: 0.0,
            vibrance: 0.0,
            black_lift: 0.0,
            clarity: 0.0,
            shadow_tint: default_pure_white(),
            shadow_tint_strength: 0.0,
            highlight_tint: default_pure_white(),
            highlight_tint_strength: 0.0,
            lift: [0.0, 0.0, 0.0],
            gamma: default_pure_white(),
            gain: default_pure_white(),
            halation_intensity: 0.0,
            promist_intensity: 0.0,
            anamorphic_flare: 0.0,
            anamorphic_tint: default_anamorphic_tint(),
            lens_distortion: 0.0,
            film_grain: 0.0,
            vignette_color: [0.0, 0.0, 0.0],
            aerial_density: 0.0,
            aerial_start_m: default_aerial_start(),
            aerial_tint: default_aerial_tint(),
            lut_path: None,
            lut_intensity: 1.0,
        }
    }
}

/// Self-contained specification for a `Layer::Scene3d` clip layer.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Scene3dLayerSpec {
    #[serde(default)]
    pub backend: Render3dBackendKind,
    #[serde(default)]
    pub quality: Quality3dPreset,
    /// M5: Optional shared world cache key so multiple shots reuse one GPU upload, IBL bake & SAH BVH.
    #[serde(default)]
    pub world_id: Option<String>,
    /// Optional built-in procedural world preset (`rainy_alley_2008`, `studio_showcase`, `harbor_island`).
    #[serde(default)]
    pub world_preset: Option<String>,
    #[serde(default)]
    pub environment: Environment3dSpec,
    #[serde(default)]
    pub camera: Camera3dSpec,
    #[serde(default)]
    pub lights: Vec<Light3dSpec>,
    /// M5: Shared world geometry objects (cached under `world_id` when present).
    #[serde(default)]
    pub world_objects: Vec<Object3dSpec>,
    /// Shot-local objects (or all objects when `world_id` is None).
    #[serde(default)]
    pub objects: Vec<Object3dSpec>,
    #[serde(default)]
    pub post: Post3dSpec,
    /// M6: Optional target post-processing / mood filter spec at clip end (enables smooth look transitions across long takes).
    #[serde(default)]
    pub post_end: Option<Post3dSpec>,
    #[serde(default)]
    pub pathtrace: Pathtrace3dSpec,
    /// M5: Declarative GPU 3D venue & atmospheric VFX emitters.
    #[serde(default)]
    pub vfx: Vec<SceneVfx3dSpec>,
    /// M5: Timeline-continuous world time offset in seconds (eliminates cut-boundary particle/water resets).
    #[serde(default)]
    pub time_offset_sec: f32,
    /// M5: Optional override for camera-following directional shadow frustum radius (meters).
    #[serde(default)]
    pub dynamic_shadow_radius: Option<f32>,
    #[serde(default = "default_scene_seed")]
    pub seed: u64,
}

impl Default for Scene3dLayerSpec {
    fn default() -> Self {
        Self {
            backend: Render3dBackendKind::RasterPbr,
            quality: Quality3dPreset::Standard,
            world_id: None,
            world_preset: Some("rainy_alley_2008".into()),
            environment: Environment3dSpec::default(),
            camera: Camera3dSpec::default(),
            lights: Vec::new(),
            world_objects: Vec::new(),
            objects: Vec::new(),
            post: Post3dSpec::default(),
            post_end: None,
            pathtrace: Pathtrace3dSpec::default(),
            vfx: Vec::new(),
            time_offset_sec: 0.0,
            dynamic_shadow_radius: None,
            seed: default_scene_seed(),
        }
    }
}

fn default_albedo() -> [f32; 4] {
    [0.8, 0.8, 0.8, 1.0]
}
fn default_roughness() -> f32 {
    0.55
}
fn default_one() -> f32 {
    1.0
}
fn default_ior() -> f32 {
    1.5
}
fn default_sun_elevation() -> f32 {
    24.0
}
fn default_sun_azimuth() -> f32 {
    35.0
}
fn default_fog_falloff() -> f32 {
    0.16
}
fn default_fog_color() -> [f32; 3] {
    [0.08, 0.11, 0.16]
}
fn default_focal_mm() -> f32 {
    35.0
}
fn default_near() -> f32 {
    0.1
}
fn default_far() -> f32 {
    250.0
}
fn default_cam_pos() -> [f32; 3] {
    [0.0, 1.65, 10.0]
}
fn default_cam_target() -> [f32; 3] {
    [0.0, 1.4, 0.0]
}
fn default_white_rgb() -> [f32; 3] {
    [1.0, 0.96, 0.9]
}
fn default_dir_intensity() -> f32 {
    3.5
}
fn default_point_intensity() -> f32 {
    35.0
}
fn default_light_range() -> f32 {
    22.0
}
fn default_spot_intensity() -> f32 {
    85.0
}
fn default_spot_range() -> f32 {
    32.0
}
fn default_inner_cone() -> f32 {
    22.0
}
fn default_outer_cone() -> f32 {
    44.0
}
fn default_true() -> bool {
    true
}
fn default_scale_vec() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}
fn default_bloom_intensity() -> f32 {
    0.22
}
fn default_bloom_threshold() -> f32 {
    1.05
}
fn default_vignette() -> f32 {
    0.26
}
fn default_chroma() -> f32 {
    0.0012
}
fn default_scene_seed() -> u64 {
    20080512
}
fn default_volumetric_intensity() -> f32 {
    0.55
}
fn default_volumetric_anisotropy() -> f32 {
    0.62
}
fn default_gtao_intensity() -> f32 {
    0.78
}
fn default_ssr_intensity() -> f32 {
    0.88
}
fn default_max_dof_blur() -> f32 {
    14.0
}
fn default_clearcoat_roughness() -> f32 {
    0.08
}
fn default_absorption_distance() -> f32 {
    0.25
}
fn default_max_bounces() -> u32 {
    6
}
fn default_firefly_clamp() -> f32 {
    12.0
}
fn default_adaptive_noise_threshold() -> f32 {
    0.028
}
fn default_temporal_alpha_min() -> f32 {
    0.08
}
fn default_area_intensity() -> f32 {
    18.0
}
fn default_bevel() -> f32 {
    0.02
}
fn default_frame_border() -> f32 {
    0.08
}
fn default_lathe_segments() -> u32 {
    64
}
fn default_profile_subdiv() -> u32 {
    3
}
fn default_bevel_segs() -> u32 {
    3
}
fn default_torus_major() -> u32 {
    64
}
fn default_torus_minor() -> u32 {
    24
}
fn default_tube_segs() -> u32 {
    48
}
fn default_radial_segs() -> u32 {
    20
}
fn default_subdiv_grid() -> u32 {
    48
}
fn default_aurora_a() -> [f32; 3] {
    [0.14, 0.92, 0.56]
}
fn default_aurora_b() -> [f32; 3] {
    [0.24, 0.42, 0.96]
}
fn default_vfx_density() -> f32 {
    0.85
}
fn default_snow_size() -> f32 {
    0.048
}
fn default_snow_wind() -> [f32; 3] {
    [0.9, -1.65, 0.35]
}
fn default_snow_color() -> [f32; 3] {
    [0.92, 0.96, 1.0]
}
fn default_volume_radius() -> f32 {
    22.0
}
fn default_rain_streak_len() -> f32 {
    0.58
}
fn default_rain_wind() -> [f32; 3] {
    [0.8, -13.5, 0.25]
}
fn default_rain_color() -> [f32; 3] {
    [0.68, 0.78, 0.92]
}
fn default_smoke_emit_radius() -> f32 {
    0.42
}
fn default_smoke_rise_height() -> f32 {
    7.5
}
fn default_smoke_rise_speed() -> f32 {
    0.85
}
fn default_smoke_spread() -> f32 {
    2.4
}
fn default_smoke_wind() -> [f32; 3] {
    [0.65, 0.0, 0.2]
}
fn default_smoke_color() -> [f32; 3] {
    [0.72, 0.76, 0.84]
}
fn default_smoke_opacity() -> f32 {
    0.34
}
fn default_smoke_size() -> f32 {
    1.15
}
fn default_smoke_count() -> u32 {
    72
}
fn default_ember_spread() -> f32 {
    5.5
}
fn default_ember_height() -> f32 {
    4.5
}
fn default_ember_rise() -> f32 {
    0.45
}
fn default_ember_color() -> [f32; 3] {
    [1.0, 0.62, 0.22]
}
fn default_ember_intensity() -> f32 {
    6.5
}
fn default_ember_size() -> f32 {
    0.055
}
fn default_ember_count() -> u32 {
    160
}
fn default_ember_pulse() -> f32 {
    2.2
}
fn default_dust_color() -> [f32; 3] {
    [1.0, 0.88, 0.70]
}
fn default_dust_intensity() -> f32 {
    1.8
}
fn default_dust_size() -> f32 {
    0.032
}
fn default_dust_radius() -> f32 {
    14.0
}
fn default_mist_height() -> f32 {
    0.35
}
fn default_mist_thickness() -> f32 {
    0.95
}
fn default_mist_radius() -> f32 {
    11.0
}
fn default_mist_color() -> [f32; 3] {
    [0.62, 0.74, 0.90]
}
fn default_mist_opacity() -> f32 {
    0.22
}
fn default_mist_drift() -> f32 {
    0.35
}
fn default_pure_white() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}
fn default_anamorphic_tint() -> [f32; 3] {
    [0.42, 0.74, 1.0]
}
fn default_aerial_start() -> f32 {
    10.0
}
fn default_aerial_tint() -> [f32; 3] {
    [0.24, 0.38, 0.56]
}
fn default_wind_direction() -> [f32; 3] {
    [1.0, 0.0, 0.35]
}
fn default_wind_gust() -> f32 {
    0.35
}
fn default_water_current() -> [f32; 2] {
    [0.35, 0.15]
}
fn default_fog_flow_speed() -> f32 {
    0.25
}
fn default_sensor_height_mm() -> f32 {
    24.0
}
fn default_motion_blur_samples() -> u32 {
    8
}
fn default_wind_sway_amp() -> f32 {
    0.08
}
fn default_wind_sway_freq() -> f32 {
    1.2
}
fn default_wind_height_exp() -> f32 {
    1.6
}
