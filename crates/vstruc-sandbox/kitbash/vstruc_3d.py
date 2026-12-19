"""
vstruc_3d — Built-in Blender 4.2/5.2 EEVEE Metal PBR Modeling & Scene Kitbash Library.
Executed inside an isolated headless Blender subprocess by `vstruc-sandbox`.
Coordinate system (Blender standard): X = right, Y = forward, Z = up.
"""
import bpy
import bmesh
import json
import math
import os
import random
import sys
from mathutils import Vector, Euler


# ---------------------------------------------------------------------------
# Core Scene & Material Helpers (exposed to both presets and custom scripts!)
# ---------------------------------------------------------------------------

def clear_scene():
    bpy.ops.wm.read_factory_settings(use_empty=True)


def setup_scene(
    width=1280,
    height=720,
    fps=30,
    frames=150,
    samples=16,
    fog_density=0.022,
    ambient_color=(0.014, 0.019, 0.032),
):
    scene = bpy.context.scene
    # Auto-select EEVEE Next (Blender 4.2-4.5) or BLENDER_EEVEE (Blender 5.0+)
    engines = [e.identifier for e in bpy.types.RenderSettings.bl_rna.properties["engine"].enum_items]
    scene.render.engine = "BLENDER_EEVEE_NEXT" if "BLENDER_EEVEE_NEXT" in engines else "BLENDER_EEVEE"

    scene.render.resolution_x = int(width)
    scene.render.resolution_y = int(height)
    scene.render.resolution_percentage = 100
    scene.render.fps = int(fps)
    scene.frame_start = 1
    scene.frame_end = max(1, int(frames))

    eevee = scene.eevee
    if hasattr(eevee, "taa_render_samples"):
        eevee.taa_render_samples = max(4, int(samples))
    if hasattr(eevee, "use_raytracing"):
        # Disable full-frame raytracing during multi-frame animation for ~5x faster Metal EEVEE throughput
        eevee.use_raytracing = False
    if hasattr(eevee, "use_shadows"):
        eevee.use_shadows = True
    if hasattr(eevee, "volumetric_tile_size"):
        eevee.volumetric_tile_size = "16"
    if hasattr(eevee, "volumetric_samples"):
        eevee.volumetric_samples = 16
    if hasattr(eevee, "volumetric_end"):
        eevee.volumetric_end = 60.0

    # Modern filmic color management
    try:
        scene.view_settings.view_transform = "AgX"
    except Exception:
        try:
            scene.view_settings.view_transform = "Filmic"
        except Exception:
            pass
    scene.view_settings.exposure = 0.25

    # Atmospheric dark stormy world with subtle volumetric fog
    world = bpy.data.worlds.new("VstrucWorld")
    scene.world = world
    world.use_nodes = True
    nt = world.node_tree
    nt.nodes.clear()

    out = nt.nodes.new("ShaderNodeOutputWorld")
    bg = nt.nodes.new("ShaderNodeBackground")
    bg.inputs["Color"].default_value = (ambient_color[0], ambient_color[1], ambient_color[2], 1.0)
    bg.inputs["Strength"].default_value = 0.75
    nt.links.new(bg.outputs["Background"], out.inputs["Surface"])

    if fog_density > 0.0005:
        vol = nt.nodes.new("ShaderNodeVolumeScatter")
        vol.inputs["Color"].default_value = (0.62, 0.66, 0.78, 1.0)
        vol.inputs["Density"].default_value = min(0.12, float(fog_density))
        vol.inputs["Anisotropy"].default_value = 0.52
        nt.links.new(vol.outputs["Volume"], out.inputs["Volume"])

    return scene


def make_pbr_mat(name, base_color=(0.3, 0.3, 0.3), roughness=0.6, metallic=0.0, bump_scale=0.0, bump_strength=0.15):
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    nt = mat.node_tree
    bsdf = nt.nodes.get("Principled BSDF")
    bsdf.inputs["Base Color"].default_value = (base_color[0], base_color[1], base_color[2], 1.0)
    bsdf.inputs["Roughness"].default_value = float(roughness)
    bsdf.inputs["Metallic"].default_value = float(metallic)

    if bump_scale > 0.0:
        tex_coord = nt.nodes.new("ShaderNodeTexCoord")
        noise = nt.nodes.new("ShaderNodeTexNoise")
        noise.inputs["Scale"].default_value = float(bump_scale)
        noise.inputs["Detail"].default_value = 6.0
        noise.inputs["Roughness"].default_value = 0.65
        bump = nt.nodes.new("ShaderNodeBump")
        bump.inputs["Strength"].default_value = float(bump_strength)
        nt.links.new(tex_coord.outputs["Object"], noise.inputs["Vector"])
        nt.links.new(noise.outputs["Fac"], bump.inputs["Height"])
        nt.links.new(bump.outputs["Normal"], bsdf.inputs["Normal"])

    return mat


def make_emission_mat(name, color=(1.0, 0.85, 0.6), strength=6.0):
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    nt = mat.node_tree
    nt.nodes.clear()
    out = nt.nodes.new("ShaderNodeOutputMaterial")
    em = nt.nodes.new("ShaderNodeEmission")
    em.inputs["Color"].default_value = (color[0], color[1], color[2], 1.0)
    em.inputs["Strength"].default_value = float(strength)
    nt.links.new(em.outputs["Emission"], out.inputs["Surface"])
    return mat


def add_box(name, loc, scale, mat=None, rot=(0.0, 0.0, 0.0)):
    bpy.ops.mesh.primitive_cube_add(size=1.0, location=loc, rotation=rot)
    obj = bpy.context.active_object
    obj.name = name
    obj.scale = scale
    if mat is not None:
        obj.data.materials.append(mat)
    return obj


def add_wet_asphalt(size=80.0, z=0.0):
    """Creates a rain-slicked dark asphalt courtyard ground with procedural wet puddle reflections."""
    bpy.ops.mesh.primitive_plane_add(size=size, location=(0.0, size * 0.35, z))
    obj = bpy.context.active_object
    obj.name = "WetAsphalt"

    mat = bpy.data.materials.new("WetAsphaltPBR")
    mat.use_nodes = True
    nt = mat.node_tree
    bsdf = nt.nodes.get("Principled BSDF")
    bsdf.inputs["Base Color"].default_value = (0.045, 0.050, 0.062, 1.0)
    if "Specular IOR Level" in bsdf.inputs:
        bsdf.inputs["Specular IOR Level"].default_value = 0.65

    tc = nt.nodes.new("ShaderNodeTexCoord")
    # Large puddle mask
    n_puddle = nt.nodes.new("ShaderNodeTexNoise")
    n_puddle.inputs["Scale"].default_value = 0.14
    n_puddle.inputs["Detail"].default_value = 4.0
    mr = nt.nodes.new("ShaderNodeMapRange")
    mr.inputs["From Min"].default_value = 0.42
    mr.inputs["From Max"].default_value = 0.60
    mr.inputs["To Min"].default_value = 0.035  # mirror-like wet puddle!
    mr.inputs["To Max"].default_value = 0.56   # damp matte asphalt
    nt.links.new(tc.outputs["Object"], n_puddle.inputs["Vector"])
    nt.links.new(n_puddle.outputs["Fac"], mr.inputs["Value"])
    nt.links.new(mr.outputs["Result"], bsdf.inputs["Roughness"])

    # Fine asphalt grit bump
    n_grit = nt.nodes.new("ShaderNodeTexNoise")
    n_grit.inputs["Scale"].default_value = 18.0
    n_grit.inputs["Detail"].default_value = 8.0
    bump = nt.nodes.new("ShaderNodeBump")
    bump.inputs["Strength"].default_value = 0.14
    nt.links.new(tc.outputs["Object"], n_grit.inputs["Vector"])
    nt.links.new(n_grit.outputs["Fac"], bump.inputs["Height"])
    nt.links.new(bump.outputs["Normal"], bsdf.inputs["Normal"])

    obj.data.materials.append(mat)
    return obj


def add_apartment_block(
    name,
    center_xy,
    width=14.0,
    depth=10.0,
    floors=6,
    cols=4,
    facing_angle=0.0,
    seed=42,
    crimson_window=False,
):
    """Builds a 1990s Chinese residential concrete apartment block with balconies, recessed windows & AC units."""
    rng = random.Random(seed)
    height = floors * 3.1 + 1.4
    concrete_mat = make_pbr_mat(
        f"{name}_Concrete",
        base_color=(0.14, 0.155, 0.175),
        roughness=0.82,
        bump_scale=4.5,
        bump_strength=0.22,
    )
    trim_mat = make_pbr_mat(f"{name}_Trim", base_color=(0.08, 0.09, 0.10), roughness=0.75)
    dark_glass = make_pbr_mat(f"{name}_DarkGlass", base_color=(0.015, 0.02, 0.03), roughness=0.08, metallic=0.1)
    warm_glass = make_emission_mat(f"{name}_WarmWin", color=(1.0, 0.78, 0.42), strength=4.2)
    red_glass = make_emission_mat(f"{name}_RedWin", color=(1.0, 0.12, 0.09), strength=5.5)

    parent = bpy.data.objects.new(name, None)
    bpy.context.collection.objects.link(parent)
    parent.location = (center_xy[0], center_xy[1], 0.0)
    parent.rotation_euler = (0.0, 0.0, facing_angle)

    body = add_box(f"{name}_Body", (0.0, 0.0, height * 0.5), (width, depth, height), concrete_mat)
    body.parent = parent

    # Roof parapet ledge
    ledge = add_box(f"{name}_Parapet", (0.0, 0.0, height + 0.35), (width + 0.45, depth + 0.45, 0.7), trim_mat)
    ledge.parent = parent

    # Horizontal floor slab bands + recessed windows + protruding balconies on front face (-Y side)
    front_y = -depth * 0.5
    col_step = (width - 1.8) / max(1, cols)
    for fl in range(floors):
        z_floor = 1.6 + fl * 3.1
        band = add_box(f"{name}_Band_{fl}", (0.0, front_y - 0.10, z_floor - 0.9), (width + 0.18, 0.24, 0.26), trim_mat)
        band.parent = parent

        for c in range(cols):
            wx = -width * 0.5 + 0.9 + (c + 0.5) * col_step
            roll = rng.random()
            if crimson_window and fl == 2 and c == 1:
                wmat = red_glass
            elif roll < 0.045:
                wmat = red_glass
            elif roll < 0.19:
                wmat = warm_glass
            else:
                wmat = dark_glass

            # Window pane slightly proud of facade with sill & dark frame
            win = add_box(f"{name}_W_{fl}_{c}", (wx, front_y - 0.04, z_floor + 0.35), (1.35, 0.12, 1.55), wmat)
            win.parent = parent
            sill = add_box(f"{name}_Sill_{fl}_{c}", (wx, front_y - 0.14, z_floor - 0.48), (1.55, 0.28, 0.14), trim_mat)
            sill.parent = parent

            # Alternate protruding balcony railing or AC outdoor unit
            if c % 2 == 0 and fl > 0:
                bal = add_box(f"{name}_Bal_{fl}_{c}", (wx, front_y - 0.42, z_floor - 0.35), (1.85, 0.72, 0.95), concrete_mat)
                bal.parent = parent
            elif rng.random() < 0.55:
                ac = add_box(f"{name}_AC_{fl}_{c}", (wx + 0.85, front_y - 0.22, z_floor - 0.25), (0.58, 0.34, 0.44), trim_mat)
                ac.parent = parent

    return parent


def add_volumetric_streetlamp(
    pos=(0.8, 17.5, 0.0),
    height=6.8,
    color_start=(1.0, 0.46, 0.15),
    color_end=(1.0, 0.05, 0.04),
    frames=150,
    flicker=True,
):
    """Builds a 3D courtyard streetlamp with animated sodium->blood-red SpotLight + volumetric beam cone."""
    px, py, pz = pos
    metal_mat = make_pbr_mat("LampMetal", base_color=(0.06, 0.065, 0.075), roughness=0.42, metallic=0.82)

    # Tapered steel pole
    bpy.ops.mesh.primitive_cylinder_add(vertices=12, radius=0.09, depth=height, location=(px, py, pz + height * 0.5))
    pole = bpy.context.active_object
    pole.name = "StreetLampPole"
    pole.data.materials.append(metal_mat)

    # Lamp arm & head overhanging toward courtyard center
    arm = add_box("StreetLampArm", (px - 0.55, py - 0.15, pz + height - 0.05), (1.25, 0.14, 0.12), metal_mat)
    head_x, head_y, head_z = px - 1.05, py - 0.20, pz + height - 0.18
    head = add_box("StreetLampHead", (head_x, head_y, head_z + 0.06), (0.62, 0.32, 0.16), metal_mat)

    # Emissive bulb
    bulb_mat = make_emission_mat("StreetLampBulbMat", color=color_start, strength=28.0)
    bulb = add_box("StreetLampBulb", (head_x, head_y, head_z - 0.04), (0.42, 0.22, 0.08), bulb_mat)

    # Main downward SpotLight casting real shadows + volumetric scatter
    ldata = bpy.data.lights.new("StreetLampSpot", type="SPOT")
    ldata.energy = 6200.0
    ldata.spot_size = math.radians(96.0)
    ldata.spot_blend = 0.55
    ldata.shadow_soft_size = 0.35
    ldata.color = color_start
    lobj = bpy.data.objects.new("StreetLampSpot", ldata)
    bpy.context.collection.objects.link(lobj)
    lobj.location = (head_x, head_y, head_z - 0.12)
    lobj.rotation_euler = (0.0, 0.0, 0.0)

    # Secondary point light for rich wet asphalt bounce & facade rim light
    pdata = bpy.data.lights.new("StreetLampBounce", type="POINT")
    pdata.energy = 1100.0
    pdata.shadow_soft_size = 0.65
    pdata.color = color_start
    pobj = bpy.data.objects.new("StreetLampBounce", pdata)
    bpy.context.collection.objects.link(pobj)
    pobj.location = (head_x, head_y, head_z - 0.5)

    # Animate warm sodium orange -> oppressive blood-red shift across clip + electrical flicker!
    f_start = max(1, int(frames * 0.18))
    f_end = max(f_start + 1, int(frames * 0.62))
    em_node = bulb_mat.node_tree.nodes.get("Emission")

    for light_data in (ldata, pdata):
        light_data.color = color_start
        light_data.keyframe_insert(data_path="color", frame=1)
        light_data.keyframe_insert(data_path="color", frame=f_start)
        light_data.color = color_end
        light_data.keyframe_insert(data_path="color", frame=f_end)
        light_data.keyframe_insert(data_path="color", frame=frames)

    if em_node is not None:
        em_node.inputs["Color"].default_value = (*color_start, 1.0)
        em_node.inputs["Color"].keyframe_insert(data_path="default_value", frame=f_start)
        em_node.inputs["Color"].default_value = (*color_end, 1.0)
        em_node.inputs["Color"].keyframe_insert(data_path="default_value", frame=f_end)

    if flicker and frames >= 60:
        f_dip1 = int(frames * 0.38)
        f_dip2 = int(frames * 0.72)
        for fd in (f_dip1, f_dip2):
            ldata.energy = 6200.0
            ldata.keyframe_insert(data_path="energy", frame=fd - 2)
            ldata.energy = 1400.0
            ldata.keyframe_insert(data_path="energy", frame=fd)
            ldata.energy = 6800.0
            ldata.keyframe_insert(data_path="energy", frame=fd + 3)

    return pole, lobj


def add_humanoid_figure(
    name="RedRaincoatFigure",
    pos=(-0.3, 16.4, 0.0),
    coat_color=(0.38, 0.025, 0.028),
    walk_to=None,
    tilt_head_frame=None,
    frames=150,
):
    """Builds an articulated 3D hooded figure in glossy wet raincoat with optional walk or head-snap animation."""
    coat_mat = make_pbr_mat(f"{name}_Coat", base_color=coat_color, roughness=0.22, bump_scale=12.0, bump_strength=0.06)
    dark_mat = make_pbr_mat(f"{name}_Dark", base_color=(0.02, 0.02, 0.025), roughness=0.65)
    pale_mat = make_pbr_mat(f"{name}_Face", base_color=(0.72, 0.68, 0.64), roughness=0.55)
    eye_mat = make_emission_mat(f"{name}_Eye", color=(0.88, 0.94, 0.90), strength=2.6)

    root = bpy.data.objects.new(name, None)
    bpy.context.collection.objects.link(root)
    root.location = pos

    # Raincoat body (smoothly shaded organic draped cloak/coat grounded cleanly to floor)
    bpy.ops.mesh.primitive_cone_add(
        vertices=32, radius1=0.44, radius2=0.19, depth=1.32, location=(0.0, 0.0, 0.78)
    )
    torso = bpy.context.active_object
    torso.name = f"{name}_Torso"
    for p in torso.data.polygons:
        p.use_smooth = True
    torso.data.materials.append(coat_mat)
    torso.parent = root

    # Smooth rounded shoulders + draped sleeves (no blocky cubes!)
    bpy.ops.mesh.primitive_uv_sphere_add(segments=24, ring_count=14, radius=0.28, location=(0.0, 0.0, 1.40))
    shoulders = bpy.context.active_object
    shoulders.name = f"{name}_Shoulders"
    shoulders.scale = (1.18, 0.62, 0.56)
    for p in shoulders.data.polygons:
        p.use_smooth = True
    shoulders.data.materials.append(coat_mat)
    shoulders.parent = root

    for sx, side in ((-0.26, "L"), (0.26, "R")):
        bpy.ops.mesh.primitive_cylinder_add(vertices=16, radius=0.075, depth=0.68, location=(sx, 0.0, 1.04))
        arm = bpy.context.active_object
        arm.name = f"{name}_Arm_{side}"
        arm.rotation_euler = (0.0, math.radians(7.0 if sx < 0 else -7.0), 0.0)
        for p in arm.data.polygons:
            p.use_smooth = True
        arm.data.materials.append(coat_mat)
        arm.parent = root

    # Boots grounded firmly at z = 0.0
    for lx, side in ((-0.12, "L"), (0.12, "R")):
        bpy.ops.mesh.primitive_cylinder_add(vertices=14, radius=0.078, depth=0.34, location=(lx, 0.0, 0.17))
        leg = bpy.context.active_object
        leg.name = f"{name}_Leg_{side}"
        for p in leg.data.polygons:
            p.use_smooth = True
        leg.data.materials.append(dark_mat)
        leg.parent = root

    # Head pivot (allows eerie upward head snap!)
    head_pivot = bpy.data.objects.new(f"{name}_HeadPivot", None)
    bpy.context.collection.objects.link(head_pivot)
    head_pivot.parent = root
    head_pivot.location = (0.0, 0.0, 1.52)

    # Draped raincoat hood
    bpy.ops.mesh.primitive_uv_sphere_add(segments=24, ring_count=16, radius=0.195, location=(0.0, 0.02, 0.14))
    hood = bpy.context.active_object
    hood.name = f"{name}_Hood"
    hood.scale = (0.98, 1.12, 1.18)
    for p in hood.data.polygons:
        p.use_smooth = True
    hood.data.materials.append(coat_mat)
    hood.parent = head_pivot

    # Recessed pale uncanny face shadowed inside hood
    bpy.ops.mesh.primitive_uv_sphere_add(segments=20, ring_count=14, radius=0.132, location=(0.0, -0.055, 0.13))
    face = bpy.context.active_object
    face.name = f"{name}_Face"
    face.scale = (0.86, 0.84, 1.10)
    for p in face.data.polygons:
        p.use_smooth = True
    face.data.materials.append(pale_mat)
    face.parent = head_pivot

    # Hollow dark eye sockets (far creepier & more realistic than bright cartoon dots!)
    socket_mat = make_pbr_mat(f"{name}_Socket", base_color=(0.008, 0.008, 0.010), roughness=0.95)
    for ex, side in ((-0.044, "L"), (0.044, "R")):
        bpy.ops.mesh.primitive_uv_sphere_add(segments=10, ring_count=8, radius=0.024, location=(ex, -0.158, 0.148))
        eye = bpy.context.active_object
        eye.name = f"{name}_Socket_{side}"
        eye.scale = (1.1, 0.65, 0.85)
        eye.data.materials.append(socket_mat)
        eye.parent = head_pivot

    if tilt_head_frame is not None:
        # Initially head bowed downward (-25 deg), then snaps straight UP (+62 deg) toward 6th floor!
        head_pivot.rotation_euler = (math.radians(-28.0), 0.0, 0.0)
        head_pivot.keyframe_insert(data_path="rotation_euler", frame=1)
        head_pivot.keyframe_insert(data_path="rotation_euler", frame=max(2, tilt_head_frame - 6))
        head_pivot.rotation_euler = (math.radians(64.0), 0.0, 0.0)
        head_pivot.keyframe_insert(data_path="rotation_euler", frame=min(frames, tilt_head_frame + 5))

    if walk_to is not None:
        # Steadily walks from `pos` to `walk_to` with realistic heavy step bob
        steps = max(4, frames // 12)
        for s in range(steps + 1):
            fr = 1 + int((frames - 1) * s / steps)
            u = s / steps
            wx = pos[0] + (walk_to[0] - pos[0]) * u
            wy = pos[1] + (walk_to[1] - pos[1]) * u
            wz = pos[2] + (0.065 if s % 2 == 1 else 0.0)
            root.location = (wx, wy, wz)
            root.keyframe_insert(data_path="location", frame=fr)
            root.rotation_euler = (0.0, math.radians(2.2 if s % 2 == 1 else -2.2), 0.0)
            root.keyframe_insert(data_path="rotation_euler", frame=fr)

    return root


def add_curtain_window(cam_pos=(0.0, 0.0, 15.8), open_curtains=True, frames=150):
    """Builds dark bedroom window frame + pleated velvet curtains right in front of the camera."""
    cx, cy, cz = cam_pos
    frame_y = cy + 1.15
    frame_mat = make_pbr_mat("WindowFrame", base_color=(0.04, 0.045, 0.055), roughness=0.45, metallic=0.4)
    curtain_mat = make_pbr_mat("CurtainVelvet", base_color=(0.035, 0.032, 0.042), roughness=0.92, bump_scale=24.0, bump_strength=0.12)

    # Sill + top header + side mullions (kept low so downward pitch isn't obscured)
    add_box("WindowSill", (cx, frame_y, cz - 1.72), (3.8, 0.42, 0.14), frame_mat)
    add_box("WindowTop", (cx, frame_y, cz + 1.35), (3.8, 0.35, 0.16), frame_mat)
    add_box("WindowLeftFrame", (cx - 1.72, frame_y, cz - 0.15), (0.14, 0.28, 3.2), frame_mat)
    add_box("WindowRightFrame", (cx + 1.72, frame_y, cz - 0.15), (0.14, 0.28, 3.2), frame_mat)

    # Pleated left & right curtain panels using sine-wave displaced mesh
    panels = []
    for side_idx, sign in enumerate((-1.0, 1.0)):
        bm = bmesh.new()
        nx, nz = 18, 6
        w_pan, h_pan = 1.65, 2.55
        verts = []
        for iz in range(nz + 1):
            row = []
            zv = (iz / nz - 0.5) * h_pan
            for ix in range(nx + 1):
                u = ix / nx
                xv = (u - 0.5) * w_pan
                yv = math.sin(u * math.pi * 7.0) * 0.065
                row.append(bm.verts.new((xv, yv, zv)))
            verts.append(row)
        for iz in range(nz):
            for ix in range(nx):
                bm.faces.new((verts[iz][ix], verts[iz][ix + 1], verts[iz + 1][ix + 1], verts[iz + 1][ix]))
        mesh = bpy.data.meshes.new(f"CurtainMesh_{side_idx}")
        bm.to_mesh(mesh)
        bm.free()
        for poly in mesh.polygons:
            poly.use_smooth = True

        obj = bpy.data.objects.new(f"Curtain_{side_idx}", mesh)
        bpy.context.collection.objects.link(obj)
        obj.data.materials.append(curtain_mat)

        # Start nearly closed, then slide smoothly apart over first 35% of clip
        start_x = cx + sign * 0.72
        end_x = cx + sign * 1.48
        obj.location = (start_x if open_curtains else end_x, frame_y - 0.22, cz + 0.05)
        if open_curtains:
            obj.keyframe_insert(data_path="location", frame=1)
            obj.scale = (1.0, 1.0, 1.0)
            obj.keyframe_insert(data_path="scale", frame=1)

            f_open = max(12, int(frames * 0.34))
            obj.location = (end_x, frame_y - 0.22, cz + 0.05)
            obj.keyframe_insert(data_path="location", frame=f_open)
            obj.scale = (0.52, 1.15, 1.0)
            obj.keyframe_insert(data_path="scale", frame=f_open)
        panels.append(obj)

    return panels


def add_rain_system(center=(0.0, 14.0, 10.0), span=(18.0, 20.0, 18.0), count=220, frames=150, seed=77):
    """Creates fine, hair-thin semi-transparent 3D falling rain streaks."""
    if count <= 0:
        return []
    rng = random.Random(seed)
    rain_mat = bpy.data.materials.new("RainStreakMat")
    rain_mat.use_nodes = True
    nt = rain_mat.node_tree
    bsdf = nt.nodes.get("Principled BSDF")
    bsdf.inputs["Base Color"].default_value = (0.68, 0.76, 0.88, 1.0)
    bsdf.inputs["Roughness"].default_value = 0.15
    if "Alpha" in bsdf.inputs:
        bsdf.inputs["Alpha"].default_value = 0.28
    if "Emission Color" in bsdf.inputs:
        bsdf.inputs["Emission Color"].default_value = (0.62, 0.70, 0.84, 1.0)
        bsdf.inputs["Emission Strength"].default_value = 0.55

    bm = bmesh.new()
    sx, sy, sz = span
    cx, cy, cz = center
    for _ in range(count):
        rx = cx + rng.uniform(-sx * 0.5, sx * 0.5)
        ry = max(5.5, cy + rng.uniform(-sy * 0.5, sy * 0.5))  # keep rain > 5.5m from camera lens
        rz = cz + rng.uniform(-sz * 0.5, sz * 0.5)
        w = 0.0038
        h = rng.uniform(0.38, 0.78)
        v0 = bm.verts.new((rx - w, ry, rz))
        v1 = bm.verts.new((rx + w, ry, rz))
        v2 = bm.verts.new((rx + w + 0.025, ry, rz + h))
        v3 = bm.verts.new((rx - w + 0.025, ry, rz + h))
        bm.faces.new((v0, v1, v2, v3))

    mesh = bpy.data.meshes.new("RainFieldMesh")
    bm.to_mesh(mesh)
    bm.free()

    # Duplicate vertically so looping drop stays seamless (Blender 4.x/5.x safe linear interpolation)
    objs = []
    prev_interp = bpy.context.preferences.edit.keyframe_new_interpolation_type
    bpy.context.preferences.edit.keyframe_new_interpolation_type = "LINEAR"
    try:
        for k in (0, 1):
            obj = bpy.data.objects.new(f"RainField_{k}", mesh)
            bpy.context.collection.objects.link(obj)
            obj.data.materials.append(rain_mat)
            obj.location = (0.0, 0.0, k * sz)
            obj.keyframe_insert(data_path="location", frame=1)
            obj.location = (0.0, 0.0, k * sz - sz)
            obj.keyframe_insert(data_path="location", frame=frames)
            objs.append(obj)
    finally:
        bpy.context.preferences.edit.keyframe_new_interpolation_type = prev_interp
    return objs


def set_camera_track(keyframes, lens=28.0, shake=0.3, dof_distance=None):
    """Creates main camera with smooth keyframes `(frame, loc_xyz, target_xyz)` + optional handheld micro-shake."""
    cam_data = bpy.data.cameras.new("VstrucCam")
    cam_data.lens = float(lens)
    cam_data.clip_start = 0.1
    cam_data.clip_end = 250.0
    if dof_distance is not None:
        cam_data.dof.use_dof = True
        cam_data.dof.focus_distance = float(dof_distance)
        cam_data.dof.aperture_fstop = 2.8

    cam_obj = bpy.data.objects.new("VstrucCam", cam_data)
    bpy.context.collection.objects.link(cam_obj)
    bpy.context.scene.camera = cam_obj

    rng = random.Random(1998)
    for fr, loc, target in keyframes:
        direction = Vector(target) - Vector(loc)
        rot_quat = direction.to_track_quat("-Z", "Y")
        eul = rot_quat.to_euler()
        if shake > 0.005:
            eul.x += rng.uniform(-0.008, 0.008) * shake
            eul.y += rng.uniform(-0.008, 0.008) * shake
            eul.z += rng.uniform(-0.010, 0.010) * shake
        cam_obj.location = loc
        cam_obj.rotation_euler = eul
        cam_obj.keyframe_insert(data_path="location", frame=int(fr))
        cam_obj.keyframe_insert(data_path="rotation_euler", frame=int(fr))

    return cam_obj


def import_glb(path, location=(0.0, 12.0, 0.0), rotation=(0.0, 0.0, 0.0), scale=(1.0, 1.0, 1.0)):
    """Imports an external .glb / .gltf 3D model into the scene."""
    if not path or not os.path.exists(path):
        return None
    before = set(bpy.data.objects)
    bpy.ops.import_scene.gltf(filepath=path)
    added = list(set(bpy.data.objects) - before)
    root = bpy.data.objects.new("ImportedGLBRoot", None)
    bpy.context.collection.objects.link(root)
    root.location = location
    root.rotation_euler = rotation
    root.scale = scale
    for obj in added:
        if obj.parent is None:
            obj.parent = root
    return root


# ---------------------------------------------------------------------------
# Built-in Cinema PBR Presets
# ---------------------------------------------------------------------------

def build_rainy_courtyard(cfg):
    frames = max(1, int(round(cfg["duration_sec"] * cfg["fps"])))
    setup_scene(
        width=cfg["width"],
        height=cfg["height"],
        fps=cfg["fps"],
        frames=frames,
        samples=cfg["samples"],
        fog_density=cfg["fog_density"],
        ambient_color=(0.014, 0.018, 0.032),
    )

    add_wet_asphalt(size=90.0, z=0.0)
    # Courtyard concrete curbs
    curb_mat = make_pbr_mat("Curb", base_color=(0.12, 0.13, 0.15), roughness=0.72)
    add_box("CurbLeft", (-5.5, 19.0, 0.12), (0.35, 32.0, 0.24), curb_mat)
    add_box("CurbRight", (5.5, 19.0, 0.12), (0.35, 32.0, 0.24), curb_mat)

    # Surrounding 1990s Chinese residential apartment blocks
    seed = int(cfg["seed"])
    add_apartment_block("BlockCenter", (0.0, 34.0), width=16.5, depth=10.0, floors=6, cols=5, facing_angle=0.0, seed=seed + 1, crimson_window=True)
    add_apartment_block("BlockLeft", (-14.5, 22.0), width=14.0, depth=9.5, floors=6, cols=4, facing_angle=math.radians(-62.0), seed=seed + 2)
    add_apartment_block("BlockRight", (14.5, 22.0), width=14.0, depth=9.5, floors=6, cols=4, facing_angle=math.radians(62.0), seed=seed + 3)

    # Streetlamp transitioning sodium orange -> blood red + volumetric scatter
    add_volumetric_streetlamp(
        pos=(1.4, 17.5, 0.0),
        height=6.8,
        color_start=tuple(cfg["lamp_color_start"]),
        color_end=tuple(cfg["lamp_color_end"]),
        frames=frames,
        flicker=True,
    )

    # Red raincoat figure standing directly under streetlamp, snapping head upward at 62% of clip!
    tilt_frame = int(frames * 0.60) if cfg.get("figure_animate", True) else None
    add_humanoid_figure(
        name="CourtyardFigure",
        pos=(-0.35, 16.5, 0.0),
        coat_color=(0.42, 0.025, 0.028),
        tilt_head_frame=tilt_frame,
        frames=frames,
    )

    if cfg.get("glb_model"):
        import_glb(cfg["glb_model"], location=(2.2, 16.0, 0.0))

    # Foreground dark bedroom window & parting curtains
    cam_origin = (0.0, 0.0, 15.8)
    add_curtain_window(cam_pos=cam_origin, open_curtains=cfg.get("curtain_open", True), frames=frames)

    # Cold stormy moonlight rim light so 3D balconies, concrete facades & wet asphalt show crisp depth!
    moon = bpy.data.lights.new("StormMoon", type="SUN")
    moon.energy = 0.55
    moon.color = (0.48, 0.62, 0.92)
    moon.angle = math.radians(4.5)
    moon_obj = bpy.data.objects.new("StormMoon", moon)
    bpy.context.collection.objects.link(moon_obj)
    moon_obj.rotation_euler = (math.radians(52.0), math.radians(-18.0), math.radians(32.0))

    # Subtle cold interior rim light so curtain folds read cleanly
    rim = bpy.data.lights.new("BedroomRim", type="POINT")
    rim.energy = 24.0
    rim.color = (0.45, 0.58, 0.84)
    rim_obj = bpy.data.objects.new("BedroomRim", rim)
    bpy.context.collection.objects.link(rim_obj)
    rim_obj.location = (0.0, -1.6, 16.6)

    # 3D falling rain
    rain_n = int(240 * float(cfg.get("rain_intensity", 0.75)))
    add_rain_system(center=(0.0, 15.0, 11.0), span=(18.0, 20.0, 18.0), count=rain_n, frames=frames, seed=seed + 9)

    # Smooth first-person camera leaning toward window & pitching down onto the red streetlamp figure
    shake = float(cfg.get("camera_shake", 0.35))
    mid_f = max(2, int(frames * 0.48))
    set_camera_track(
        [
            (1, (0.0, -0.35, 15.85), (0.0, 22.0, 11.2)),
            (mid_f, (0.05, 0.45, 15.65), (-0.10, 18.5, 4.6)),
            (frames, (-0.04, 0.78, 15.45), (-0.25, 17.0, 2.2)),
        ],
        lens=24.0,
        shake=shake,
        dof_distance=18.5,
    )


def build_dark_corridor(cfg):
    frames = max(1, int(round(cfg["duration_sec"] * cfg["fps"])))
    setup_scene(
        width=cfg["width"],
        height=cfg["height"],
        fps=cfg["fps"],
        frames=frames,
        samples=cfg["samples"],
        fog_density=max(0.018, cfg["fog_density"]),
        ambient_color=(0.008, 0.012, 0.011),
    )

    length = 20.0
    width = 3.4
    height = 3.1

    floor_mat = make_pbr_mat("TileFloor", base_color=(0.14, 0.16, 0.15), roughness=0.22, bump_scale=10.0, bump_strength=0.08)
    wall_low = make_pbr_mat("WallGreenPaint", base_color=(0.11, 0.18, 0.14), roughness=0.52, bump_scale=8.0, bump_strength=0.10)
    wall_high = make_pbr_mat("WallPlaster", base_color=(0.24, 0.26, 0.24), roughness=0.82, bump_scale=5.0, bump_strength=0.16)
    ceil_mat = make_pbr_mat("Ceiling", base_color=(0.14, 0.15, 0.15), roughness=0.88)
    pillar_mat = make_pbr_mat("Pillar", base_color=(0.09, 0.11, 0.10), roughness=0.72)

    # Floor, ceiling, two-tone Chinese residential corridor walls (green dado wainscoting + white plaster)
    add_box("Floor", (0.0, length * 0.5, -0.05), (width, length, 0.1), floor_mat)
    add_box("Ceiling", (0.0, length * 0.5, height + 0.05), (width, length, 0.1), ceil_mat)
    for sx, side in ((-width * 0.5, "L"), (width * 0.5, "R")):
        add_box(f"WallLow_{side}", (sx, length * 0.5, 0.65), (0.12, length, 1.3), wall_low)
        add_box(f"WallHigh_{side}", (sx, length * 0.5, 2.2), (0.12, length, 1.8), wall_high)

    # Structural pillars & apartment doors along corridor
    door_mat = make_pbr_mat("SteelDoor", base_color=(0.14, 0.09, 0.08), roughness=0.45, metallic=0.6)
    for yi in range(3, 18, 3):
        for sx in (-width * 0.5 + 0.14, width * 0.5 - 0.14):
            add_box(f"Pillar_{yi}_{sx:.1f}", (sx, float(yi), height * 0.5), (0.24, 0.28, height), pillar_mat)
        if yi in (6, 12):
            add_box(f"UnitDoor_{yi}", (-width * 0.5 + 0.08, float(yi) + 1.3, 1.15), (0.10, 1.05, 2.2), door_mat)

    # Far glass entrance door bathed in blood-red exterior streetlamp glow + steel doorframe & green exit sign!
    red_door_mat = make_emission_mat("FarRedGlass", color=tuple(cfg["lamp_color_end"]), strength=5.0)
    add_box("FarEntranceGlass", (0.0, length - 0.15, 1.25), (1.9, 0.10, 2.45), red_door_mat)
    add_box("FarDoorMullionV", (0.0, length - 0.21, 1.25), (0.08, 0.12, 2.48), pillar_mat)
    add_box("FarDoorMullionH", (0.0, length - 0.21, 1.15), (1.92, 0.12, 0.10), pillar_mat)
    add_box("FarWallBack", (0.0, length, height * 0.5), (width + 0.4, 0.2, height), pillar_mat)
    exit_mat = make_emission_mat("ExitSignGreen", color=(0.08, 0.95, 0.32), strength=5.5)
    add_box("ExitSign", (0.0, length - 0.24, 2.74), (0.58, 0.08, 0.22), exit_mat)
    # Ceiling industrial conduit pipe
    pipe_mat = make_pbr_mat("ConduitPipe", base_color=(0.14, 0.15, 0.16), roughness=0.35, metallic=0.8)
    add_box("CeilingPipe", (-1.25, length * 0.5, height - 0.12), (0.07, length, 0.07), pipe_mat)

    # Red rim Area light pouring through entrance glass
    rl = bpy.data.lights.new("EntranceRedBacklight", type="AREA")
    rl.energy = 320.0
    rl.size = 1.8
    rl.color = tuple(cfg["lamp_color_end"])
    ro = bpy.data.objects.new("EntranceRedBacklight", rl)
    bpy.context.collection.objects.link(ro)
    ro.location = (0.0, length - 0.6, 1.5)
    ro.rotation_euler = (math.radians(90.0), 0.0, 0.0)

    # Overhead flickering fluorescent tube fixtures
    tube_mat = make_emission_mat("FluorescentTube", color=(0.76, 0.98, 0.84), strength=14.0)
    for idx, ly in enumerate((5.5, 11.5, 16.5)):
        add_box(f"TubeMesh_{idx}", (0.0, ly, height - 0.06), (1.35, 0.12, 0.06), tube_mat)
        fl_data = bpy.data.lights.new(f"FluorescentArea_{idx}", type="AREA")
        fl_data.energy = 85.0 if idx < 2 else 45.0
        fl_data.size = 1.2
        fl_data.color = (0.76, 0.96, 0.84)
        fl_obj = bpy.data.objects.new(f"FluorescentArea_{idx}", fl_data)
        bpy.context.collection.objects.link(fl_obj)
        fl_obj.location = (0.0, ly, height - 0.16)
        if idx == 1 and frames >= 45:
            # Classic dying fluorescent tube flicker
            for dip in (int(frames * 0.24), int(frames * 0.56), int(frames * 0.80)):
                fl_data.energy = 85.0
                fl_data.keyframe_insert(data_path="energy", frame=dip - 2)
                fl_data.energy = 6.0
                fl_data.keyframe_insert(data_path="energy", frame=dip)
                fl_data.energy = 95.0
                fl_data.keyframe_insert(data_path="energy", frame=dip + 2)

    # Approaching dark raincoat figure walking straight down the corridor!
    walk_end = (0.0, 5.2, 0.0) if cfg.get("figure_animate", True) else None
    add_humanoid_figure(
        name="CorridorIntruder",
        pos=(0.0, 17.5, 0.0),
        coat_color=(0.12, 0.015, 0.018),
        walk_to=walk_end,
        frames=frames,
    )

    if cfg.get("glb_model"):
        import_glb(cfg["glb_model"], location=(0.8, 10.0, 0.0))

    # Fixed elevated CCTV corner camera angle
    set_camera_track(
        [
            (1, (0.85, 0.8, 2.65), (0.0, 12.0, 1.35)),
            (frames, (0.82, 0.8, 2.65), (0.0, 8.5, 1.25)),
        ],
        lens=24.0,
        shake=float(cfg.get("camera_shake", 0.12)) * 0.35,
    )


def build_bedroom_window(cfg):
    cfg_copy = dict(cfg)
    cfg_copy["curtain_open"] = True
    build_rainy_courtyard(cfg_copy)


def build_subway_platform(cfg):
    frames = max(1, int(round(cfg["duration_sec"] * cfg["fps"])))
    setup_scene(
        width=cfg["width"],
        height=cfg["height"],
        fps=cfg["fps"],
        frames=frames,
        samples=cfg["samples"],
        fog_density=max(0.016, cfg["fog_density"]),
        ambient_color=(0.008, 0.012, 0.018),
    )

    plat_mat = make_pbr_mat("PlatformConcrete", base_color=(0.15, 0.16, 0.17), roughness=0.38, bump_scale=9.0, bump_strength=0.12)
    yellow_mat = make_pbr_mat("SafetyYellow", base_color=(0.68, 0.52, 0.06), roughness=0.55)
    tile_mat = make_pbr_mat("SubwayTile", base_color=(0.18, 0.21, 0.20), roughness=0.30, bump_scale=14.0, bump_strength=0.08)
    rail_mat = make_pbr_mat("RailSteel", base_color=(0.28, 0.30, 0.32), roughness=0.25, metallic=0.9)

    # Platform slab + yellow safety strip + recessed dark track bed + steel rails
    add_box("Platform", (-2.2, 22.0, 0.0), (5.2, 48.0, 0.2), plat_mat)
    add_box("SafetyLine", (0.15, 22.0, 0.11), (0.28, 48.0, 0.02), yellow_mat)
    add_box("TrackBed", (2.8, 22.0, -1.1), (4.8, 48.0, 0.2), make_pbr_mat("TrackBed", (0.04, 0.04, 0.045), 0.9))
    add_box("Rail1", (1.8, 22.0, -0.92), (0.10, 48.0, 0.14), rail_mat)
    add_box("Rail2", (3.3, 22.0, -0.92), (0.10, 48.0, 0.14), rail_mat)
    add_box("BackWall", (-4.8, 22.0, 2.2), (0.2, 48.0, 4.6), tile_mat)
    add_box("TunnelWall", (5.2, 22.0, 2.2), (0.2, 48.0, 4.6), make_pbr_mat("TunnelWall", (0.05, 0.06, 0.06), 0.85))
    add_box("Ceiling", (0.2, 22.0, 4.4), (10.4, 48.0, 0.2), make_pbr_mat("SubCeil", (0.08, 0.09, 0.10), 0.8))

    # Row of concrete columns + overhead fluorescent bays
    tube_mat = make_emission_mat("SubwayLight", color=(0.74, 0.95, 0.88), strength=14.0)
    for yi in range(4, 42, 7):
        add_box(f"Col_{yi}", (-2.0, float(yi), 2.2), (0.65, 0.65, 4.4), tile_mat)
        add_box(f"Lamp_{yi}", (-0.5, float(yi), 4.25), (0.35, 2.4, 0.08), tube_mat)
        ld = bpy.data.lights.new(f"SubArea_{yi}", type="AREA")
        ld.energy = 120.0
        ld.size = 1.6
        ld.color = (0.72, 0.94, 0.88)
        lo = bpy.data.objects.new(f"SubArea_{yi}", ld)
        bpy.context.collection.objects.link(lo)
        lo.location = (-0.5, float(yi), 4.10)

    # Distant silhouette standing past the yellow line
    add_humanoid_figure(
        name="PlatformEntity",
        pos=(-0.2, 24.0, 0.1),
        coat_color=(0.06, 0.06, 0.07),
        walk_to=(-0.2, 16.0, 0.1) if cfg.get("figure_animate", True) else None,
        frames=frames,
    )

    set_camera_track(
        [
            (1, (-0.8, 1.5, 1.65), (0.0, 24.0, 1.35)),
            (frames, (-0.7, 4.2, 1.62), (-0.1, 22.0, 1.30)),
        ],
        lens=28.0,
        shake=float(cfg.get("camera_shake", 0.25)),
    )


# ---------------------------------------------------------------------------
# Entrypoint invoked by `vstruc-sandbox`
# ---------------------------------------------------------------------------

def run_job(cfg_path):
    with open(cfg_path, "r", encoding="utf-8") as fh:
        cfg = json.load(fh)

    clear_scene()
    custom_script = cfg.get("custom_script")
    if custom_script:
        # Execute validated sandboxed agent script exposing `build(v3d, cfg)` or top-level statements
        import types
        mod = types.ModuleType("vstruc_3d")
        for k, v in globals().items():
            setattr(mod, k, v)
        sys.modules["vstruc_3d"] = mod
        with open(custom_script, "r", encoding="utf-8") as sf:
            src = sf.read()
        ns = {"bpy": bpy, "math": math, "random": random, "Vector": Vector, "Euler": Euler, "vstruc_3d": mod, "v3d": mod, "cfg": cfg}
        exec(compile(src, custom_script, "exec"), ns)
        if "build" in ns and callable(ns["build"]):
            ns["build"](cfg)
    else:
        preset = cfg.get("preset", "rainy_courtyard")
        if preset == "dark_corridor":
            build_dark_corridor(cfg)
        elif preset == "bedroom_window":
            build_bedroom_window(cfg)
        elif preset == "subway_platform":
            build_subway_platform(cfg)
        else:
            build_rainy_courtyard(cfg)

    scene = bpy.context.scene
    out_path = cfg["output_path"]
    os.makedirs(os.path.dirname(os.path.abspath(out_path)), exist_ok=True)

    preview_frame = cfg.get("preview_frame")
    if preview_frame is not None:
        scene.frame_set(max(1, min(scene.frame_end, int(preview_frame))))
        scene.render.image_settings.file_format = "PNG"
        scene.render.filepath = out_path
        bpy.ops.render.render(write_still=True)
    else:
        # Render fast high-quality JPEG frame sequence (100% compatible across Blender 3.x / 4.x / 5.x+)
        frames_dir = cfg["frames_dir"]
        os.makedirs(frames_dir, exist_ok=True)
        scene.render.image_settings.file_format = "JPEG"
        scene.render.image_settings.quality = 92
        scene.render.filepath = os.path.join(frames_dir, "frame_")
        bpy.ops.render.render(animation=True)


if __name__ == "__main__":
    if "--" in sys.argv:
        args = sys.argv[sys.argv.index("--") + 1 :]
        if args:
            run_job(args[0])
