# M11 Neutral Daylight Six-Material Surface Layers Acceptance Scene

> Milestone 11 Benchmark (`ROADMAP_3D_PHOTOREALISM_M8_M15.md` §7.5)

This standalone engineering showcase evaluates all **6 required real-world material classes** plus **Alpha-Cutout Decals** under **strictly neutral daylight** (zero LUT, zero Halation, zero Pro-Mist, zero atmospheric fog, zero bloom) across both **`raster_pbr`** and **`pathtrace`** backends:

1. **Concrete (`aged_concrete`)** — thick recessed facade wall, chamfered pilasters, wall-foot damp/grime band (`y = 0..1.1m`), macro color/roughness breakup, and an alpha-cutout wall crack decal.
2. **Aged Wood (`weathered_wood`)** — upgraded straight-grain staggered hardwood planks (`dark_walnut_wood`) on a recessed timber door and foreground workbench with rubbed sapwood edge wear and upward dust.
3. **Painted & Rusted Metal (`painted_rusted_metal`)** — chamfered panelized steel cabinet & AC unit with convex edge paint chipping revealing bare high-metallic steel, concave cavity iron-oxide rust, and a weathered hazard sticker decal.
4. **Architectural Glass (`architectural_glass`)** — recessed glazed window + thick chamfered foreground glass block with subtle frame-edge grime and crisp reflections/refraction.
5. **Fabric (`tactile_fabric`)** — storefront canvas canopy + lofted draped cloth folds with distance-filtered weave micro-normals, crevice grime, and `paintSurfaceMask` rain-shelter masking.
6. **Wet Asphalt Road (`wet_asphalt_road`)** — 28 m roadway with granite curbs, manhole cover, porous damp asphalt darkening, organic standing water puddles, and alpha-cutout road marking / crosswalk decals.

## Running Dual-Backend Diagnostics

```bash
./target/release/chl render3d diagnose examples/render3d_m11/m11_surface_layers.yaml \
  --backend raster_pbr --width 1280 --height 720 --quality standard \
  --at 1.5,4.5,7.5,10.5 \
  --aov beauty,albedo,normal,roughness,depth \
  --out /tmp/chl-m11-raster

./target/release/chl render3d diagnose examples/render3d_m11/m11_surface_layers.yaml \
  --backend pathtrace --width 960 --height 540 --quality standard \
  --at 1.5,4.5,7.5,10.5 \
  --aov beauty,albedo,normal,roughness,depth \
  --out /tmp/chl-m11-pathtrace
```
