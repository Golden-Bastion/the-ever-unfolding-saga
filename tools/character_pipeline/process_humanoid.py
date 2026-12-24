#!/usr/bin/env python3
"""Prepare and template-rig a humanoid GLB with Blender's background Python.

This is a deterministic humanoid template, not a general AI anatomy detector.
It assumes an upright, approximately A/T-pose biped. Source/output GLB uses +Y up and +Z forward; Blender processing uses +Z up and -Y forward.
"""
from __future__ import annotations

import argparse
import json
import math
import struct
import sys
from pathlib import Path

import bpy
from mathutils import Vector


def arguments():
    argv = sys.argv
    argv = argv[argv.index("--") + 1:] if "--" in argv else []
    parser = argparse.ArgumentParser()
    parser.add_argument("--input", required=True)
    parser.add_argument("--output", required=True)
    parser.add_argument("--blend-output", required=True)
    parser.add_argument("--report-output", required=True)
    parser.add_argument("--target-triangles", type=int, default=40000)
    parser.add_argument("--target-height", type=float, default=1.9)
    return parser.parse_args(argv)


def require_source(path: Path) -> None:
    if path.suffix.lower() != ".glb" or not path.is_file():
        raise RuntimeError(f"Input must be an existing GLB file: {path}")
    if path.stat().st_size > 64 * 1024 * 1024:
        raise RuntimeError("Input GLB exceeds the 64 MiB project asset limit")
    with path.open("rb") as stream:
        header = stream.read(12)
    if len(header) != 12:
        raise RuntimeError("Input GLB header is truncated")
    magic, version, declared_size = struct.unpack("<4sII", header)
    if magic != b"glTF" or version != 2 or declared_size != path.stat().st_size:
        raise RuntimeError("Input is not a self-consistent binary glTF 2.0 file")


def import_mesh(path: Path):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.import_scene.gltf(filepath=str(path))
    meshes = [obj for obj in bpy.context.scene.objects if obj.type == "MESH"]
    if not meshes:
        raise RuntimeError("The imported GLB contains no mesh objects")

    bpy.ops.object.select_all(action="DESELECT")
    for obj in meshes:
        obj.select_set(True)
    bpy.context.view_layer.objects.active = meshes[0]
    if len(meshes) > 1:
        bpy.ops.object.join()
    mesh = bpy.context.view_layer.objects.active
    mesh.name = "TEUS_Player_Mesh"
    bpy.ops.object.transform_apply(location=True, rotation=True, scale=True)
    return mesh


def prepare_geometry(mesh, target_triangles: int, target_height: float):
    if target_triangles < 5000 or target_triangles > 200000:
        raise RuntimeError("Target triangles must be between 5,000 and 200,000")
    if target_height < 0.5 or target_height > 3.0:
        raise RuntimeError("Target height must be between 0.5 m and 3.0 m")

    original_triangles = sum(len(poly.vertices) - 2 for poly in mesh.data.polygons)
    if original_triangles == 0:
        raise RuntimeError("The imported mesh has no faces")

    # Rebase geometry so the model origin is horizontally centred at its feet.
    xs = [vertex.co.x for vertex in mesh.data.vertices]
    ys = [vertex.co.y for vertex in mesh.data.vertices]
    zs = [vertex.co.z for vertex in mesh.data.vertices]
    min_z, max_z = min(zs), max(zs)
    height = max_z - min_z
    if height <= 1e-5:
        raise RuntimeError("The model has no usable vertical extent")
    center_x = (min(xs) + max(xs)) * 0.5
    center_y = (min(ys) + max(ys)) * 0.5
    scale = target_height / height
    for vertex in mesh.data.vertices:
        vertex.co.x = (vertex.co.x - center_x) * scale
        vertex.co.y = (vertex.co.y - center_y) * scale
        vertex.co.z = (vertex.co.z - min_z) * scale
    mesh.data.update()

    # Collapse decimation is applied only to this derived copy, never the source.
    current_triangles = sum(len(poly.vertices) - 2 for poly in mesh.data.polygons)
    if current_triangles > target_triangles:
        modifier = mesh.modifiers.new("TEUS_Character_Decimation", "DECIMATE")
        modifier.decimate_type = "COLLAPSE"
        modifier.ratio = min(1.0, target_triangles / current_triangles)
        bpy.context.view_layer.objects.active = mesh
        bpy.ops.object.modifier_apply(modifier=modifier.name)

    bpy.ops.object.select_all(action="DESELECT")
    mesh.select_set(True)
    bpy.context.view_layer.objects.active = mesh
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.mesh.normals_make_consistent(inside=False)
    if not mesh.data.uv_layers:
        bpy.ops.uv.smart_project(angle_limit=math.radians(66), island_margin=0.02)
    bpy.ops.object.mode_set(mode="OBJECT")

    # Neutral PBR placeholder. Final authored materials can replace this.
    if not mesh.data.materials:
        material = bpy.data.materials.new("TEUS_Neutral_Material")
        material.diffuse_color = (0.34, 0.33, 0.31, 1.0)
        material.use_nodes = True
        shader = material.node_tree.nodes.get("Principled BSDF")
        if shader:
            shader.inputs["Base Color"].default_value = (0.34, 0.33, 0.31, 1.0)
            shader.inputs["Metallic"].default_value = 0.12
            shader.inputs["Roughness"].default_value = 0.82
        mesh.data.materials.append(material)

    bounds = [tuple(mesh.matrix_world @ Vector(corner)) for corner in mesh.bound_box]
    mins = [min(point[i] for point in bounds) for i in range(3)]
    maxs = [max(point[i] for point in bounds) for i in range(3)]
    final_triangles = sum(len(poly.vertices) - 2 for poly in mesh.data.polygons)
    return {
        "original_triangles": original_triangles,
        "final_triangles": final_triangles,
        "height_metres": maxs[2] - mins[2],
        "blender_bounds_min": mins,
        "blender_bounds_max": maxs,
    }


def add_humanoid_armature(mesh):
    bounds = [tuple(mesh.matrix_world @ Vector(corner)) for corner in mesh.bound_box]
    mins = [min(point[i] for point in bounds) for i in range(3)]
    maxs = [max(point[i] for point in bounds) for i in range(3)]
    width = max(maxs[0] - mins[0], 0.2)
    depth = max(maxs[1] - mins[1], 0.1)
    height = max(maxs[2] - mins[2], 0.5)
    w, d, h = width, depth, height

    arm_data = bpy.data.armatures.new("TEUS_Humanoid_Armature")
    armature = bpy.data.objects.new("TEUS_Humanoid_Armature", arm_data)
    bpy.context.collection.objects.link(armature)
    bpy.context.view_layer.objects.active = armature
    armature.select_set(True)
    bpy.ops.object.mode_set(mode="EDIT")

    created = {}
    def bone(name, head, tail, parent=None, deform=True):
        item = arm_data.edit_bones.new(name)
        item.head = Vector(head)
        item.tail = Vector(tail)
        if (item.tail - item.head).length < 0.001:
            item.tail.z += 0.02 * h
        if parent:
            item.parent = created[parent]
        created[name] = item
        if not deform:
            item.use_deform = False

    bone("root", (0, 0, 0), (0, 0, 0.50*h), deform=False)
    bone("pelvis", (0, 0, 0.49*h), (0, 0, 0.59*h), "root")
    bone("spine_01", (0, 0, 0.59*h), (0, 0, 0.68*h), "pelvis")
    bone("spine_02", (0, 0, 0.68*h), (0, 0, 0.77*h), "spine_01")
    bone("neck", (0, 0, 0.77*h), (0, 0, 0.87*h), "spine_02")
    bone("head", (0, 0, 0.87*h), (0, 0, 0.98*h), "neck")

    for suffix, sign in (("L", -1.0), ("R", 1.0)):
        hip = (sign*0.105*w, 0, 0.50*h)
        knee = (sign*0.115*w, 0, 0.285*h)
        ankle = (sign*0.115*w, 0, 0.065*h)
        toe = (sign*0.115*w, -0.16*d, 0.025*h)
        bone(f"thigh.{suffix}", hip, knee, "pelvis")
        bone(f"shin.{suffix}", knee, ankle, f"thigh.{suffix}")
        bone(f"foot.{suffix}", ankle, toe, f"shin.{suffix}")

        shoulder = (sign*0.16*w, 0, 0.765*h)
        clavicle_end = (sign*0.285*w, 0, 0.745*h)
        elbow = (sign*0.405*w, 0, 0.655*h)
        wrist = (sign*0.485*w, 0, 0.565*h)
        hand = (sign*0.515*w, -0.015*d, 0.545*h)
        bone(f"clavicle.{suffix}", shoulder, clavicle_end, "spine_02")
        bone(f"upper_arm.{suffix}", clavicle_end, elbow, f"clavicle.{suffix}")
        bone(f"forearm.{suffix}", elbow, wrist, f"upper_arm.{suffix}")
        bone(f"hand.{suffix}", wrist, hand, f"forearm.{suffix}")

    bpy.ops.object.mode_set(mode="OBJECT")
    armature.show_in_front = True
    armature.data.display_type = "OCTAHEDRAL"

    # Prefer Blender's heat-based automatic weights. A bounded nearest-bone
    # fallback keeps the workflow usable for dense, closed AI-generated meshes.
    bpy.ops.object.select_all(action="DESELECT")
    mesh.select_set(True)
    armature.select_set(True)
    bpy.context.view_layer.objects.active = armature
    weight_method = "automatic"
    try:
        bpy.ops.object.parent_set(type="ARMATURE_AUTO")
        has_armature_modifier = any(
            modifier.type == "ARMATURE" and modifier.object == armature
            for modifier in mesh.modifiers
        )
        if (
            mesh.parent != armature
            or len(mesh.vertex_groups) == 0
            or not has_armature_modifier
        ):
            raise RuntimeError("Automatic armature weighting did not fully bind the mesh")
    except Exception as error:
        print(f"Automatic weights failed; using distance weights: {error}")
        mesh.parent = armature
        mesh.matrix_parent_inverse = armature.matrix_world.inverted()
        for modifier in list(mesh.modifiers):
            if modifier.type == "ARMATURE":
                mesh.modifiers.remove(modifier)
        armature_modifier = mesh.modifiers.new("TEUS_Armature_Deform", "ARMATURE")
        armature_modifier.object = armature
        for group in list(mesh.vertex_groups):
            mesh.vertex_groups.remove(group)
        weight_method = "distance-fallback"
        deform_bones = [b for b in arm_data.bones if b.use_deform]
        edit_bones = {b.name: b for b in arm_data.bones}
        groups = {b.name: mesh.vertex_groups.new(name=b.name) for b in deform_bones}
        sigma = max(0.08 * h, 0.025)
        for vertex in mesh.data.vertices:
            point = vertex.co
            influences = []
            for item in deform_bones:
                source = edit_bones[item.name]
                start = source.head_local
                end = source.tail_local
                axis = end - start
                length_sq = max(axis.length_squared, 1e-10)
                t = max(0.0, min(1.0, (point - start).dot(axis) / length_sq))
                nearest = start + t * axis
                distance_sq = (point - nearest).length_squared
                weight = math.exp(-distance_sq / (2.0 * sigma * sigma))
                influences.append((weight, item.name))
            influences.sort(reverse=True)
            selected = influences[:4]
            total = sum(weight for weight, _ in selected) or 1.0
            for weight, name in selected:
                if weight > 1e-8:
                    groups[name].add([vertex.index], weight / total, "REPLACE")

    return armature, weight_method


def add_basic_animations(armature):
    armature.animation_data_create()
    scene = bpy.context.scene

    def create_action(name, keys):
        action = bpy.data.actions.new(name)
        armature.animation_data.action = action
        for frame, pose in keys:
            scene.frame_set(frame)
            for bone_name, rotation in pose.items():
                pose_bone = armature.pose.bones.get(bone_name)
                if pose_bone is None:
                    continue
                pose_bone.rotation_mode = "XYZ"
                pose_bone.rotation_euler = rotation
                pose_bone.keyframe_insert(
                    data_path="rotation_euler",
                    frame=frame,
                    group=bone_name,
                )
        for curve in action.fcurves:
            for keyframe in curve.keyframe_points:
                keyframe.interpolation = "LINEAR"
        track = armature.animation_data.nla_tracks.new()
        track.name = name
        strip = track.strips.new(name, int(action.frame_range[0]), action)
        strip.name = name
        strip.blend_type = "REPLACE"
        strip.repeat = 1.0
        return action

    create_action("Idle", [
        (1, {"spine_02": (0.015, 0.0, 0.0), "neck": (-0.008, 0.0, 0.0)}),
        (30, {"spine_02": (-0.015, 0.0, 0.0), "neck": (0.008, 0.0, 0.0)}),
        (60, {"spine_02": (0.015, 0.0, 0.0), "neck": (-0.008, 0.0, 0.0)}),
    ])
    walk_keys = []
    for frame, phase in ((1, 1.0), (9, 0.0), (17, -1.0), (25, 0.0), (33, 1.0)):
        pose = {
            "thigh.L": (0.32*phase, 0.0, 0.0),
            "thigh.R": (-0.32*phase, 0.0, 0.0),
            "upper_arm.L": (-0.24*phase, 0.0, 0.0),
            "upper_arm.R": (0.24*phase, 0.0, 0.0),
            "forearm.L": (0.10, 0.0, 0.0),
            "forearm.R": (0.10, 0.0, 0.0),
            "shin.L": (0.12 if phase > 0 else 0.0, 0.0, 0.0),
            "shin.R": (0.12 if phase < 0 else 0.0, 0.0, 0.0),
        }
        walk_keys.append((frame, pose))
    create_action("Walk", walk_keys)
    armature.animation_data.action = None
    scene.frame_start = 1
    scene.frame_end = 60
    scene.frame_set(1)


def validate_export(path: Path, target_height: float):
    with path.open("rb") as stream:
        header = stream.read(12)
        magic, version, total = struct.unpack("<4sII", header)
        if magic != b"glTF" or version != 2 or total != path.stat().st_size:
            raise RuntimeError("Exported file is not a valid binary glTF 2.0")
        chunk_length, chunk_type = struct.unpack("<II", stream.read(8))
        if chunk_type != 0x4E4F534A:
            raise RuntimeError("Exported GLB does not begin with a JSON chunk")
        document = json.loads(stream.read(chunk_length).decode("utf-8").rstrip(" \t\r\n\0"))
    if not document.get("skins"):
        raise RuntimeError("Exported GLB contains no skin/armature")
    names = {item.get("name") for item in document.get("animations", [])}
    missing = {"Idle", "Walk"} - names
    if missing:
        raise RuntimeError(f"Exported GLB is missing named clips: {sorted(missing)}")

    bounds = []
    for mesh in document.get("meshes", []):
        for primitive in mesh.get("primitives", []):
            index = primitive.get("attributes", {}).get("POSITION")
            if index is None:
                continue
            accessor = document["accessors"][index]
            if "min" not in accessor or "max" not in accessor:
                raise RuntimeError("Exported GLB position accessor has no bounds")
            bounds.append((accessor["min"], accessor["max"]))
    if not bounds:
        raise RuntimeError("Exported GLB contains no bounded mesh positions")
    mins = [min(item[0][axis] for item in bounds) for axis in range(3)]
    maxs = [max(item[1][axis] for item in bounds) for axis in range(3)]
    height = maxs[1] - mins[1]  # glTF is Y-up; validate exported coordinates.
    if abs(height - target_height) > max(0.05, target_height * 0.03):
        raise RuntimeError(f"Exported GLB height is {height:.3f} m on glTF +Y; expected {target_height:.3f} m")
    if abs(mins[1]) > 0.05:
        raise RuntimeError(f"Exported GLB ground pivot is {mins[1]:.3f} m on glTF +Y; expected approximately zero")
    return document, {
        "output_height_metres": height,
        "output_bounds_min": mins,
        "output_bounds_max": maxs,
    }



def render_previews(mesh, armature, output_dir: Path):
    """Render a material-lit still and a short Walk clip for phone-friendly review."""
    scene = bpy.context.scene
    output_dir.mkdir(parents=True, exist_ok=True)
    still_path = output_dir / "player-preview.jpg"
    video_path = output_dir / "player-walk.mp4"

    # A temporary presentation stage is included in the editable .blend, but
    # excluded from the exported GLB by the exporter's selected-object filter.
    bpy.ops.mesh.primitive_plane_add(size=200, location=(0, 0, -0.012))
    floor = bpy.context.object
    floor.name = "Preview_Ground"
    floor_mat = bpy.data.materials.new("Preview_Ground_Material")
    floor_mat.diffuse_color = (0.035, 0.04, 0.05, 1.0)
    floor_mat.use_nodes = True
    floor_shader = floor_mat.node_tree.nodes.get("Principled BSDF")
    if floor_shader:
        floor_shader.inputs["Base Color"].default_value = (0.035, 0.04, 0.05, 1.0)
        floor_shader.inputs["Roughness"].default_value = 0.9
    floor.data.materials.append(floor_mat)

    camera_data = bpy.data.cameras.new("Preview_Camera")
    camera = bpy.data.objects.new("Preview_Camera", camera_data)
    bpy.context.collection.objects.link(camera)
    camera.location = (3.2, -6.5, 2.45)
    target = Vector((0.0, 0.0, 0.95))
    camera.rotation_euler = (target - camera.location).to_track_quat("-Z", "Y").to_euler()
    camera_data.type = "ORTHO"
    camera_data.ortho_scale = 2.65
    scene.camera = camera

    def area_light(name, location, energy, size, color):
        data = bpy.data.lights.new(name, "AREA")
        data.energy = energy
        data.shape = "DISK"
        data.size = size
        data.color = color
        obj = bpy.data.objects.new(name, data)
        bpy.context.collection.objects.link(obj)
        obj.location = location
        obj.rotation_euler = (target - obj.location).to_track_quat("-Z", "Y").to_euler()
        return obj

    area_light("Preview_Key", (4.0, -4.5, 5.0), 650, 4.0, (1.0, 0.86, 0.72))
    area_light("Preview_Fill", (-4.0, -2.0, 2.8), 380, 3.5, (0.62, 0.72, 1.0))
    area_light("Preview_Rim", (0.0, 3.5, 4.0), 800, 3.0, (0.78, 0.84, 1.0))

    if scene.world is None:
        scene.world = bpy.data.worlds.new("Preview_World")
    scene.world.use_nodes = True
    background = scene.world.node_tree.nodes.get("Background")
    if background:
        background.inputs["Color"].default_value = (0.018, 0.022, 0.03, 1.0)
        background.inputs["Strength"].default_value = 0.35

    engine_items = bpy.types.RenderSettings.bl_rna.properties["engine"].enum_items
    available_engines = {item.identifier for item in engine_items}
    scene.render.engine = (
        "BLENDER_EEVEE_NEXT"
        if "BLENDER_EEVEE_NEXT" in available_engines
        else "BLENDER_EEVEE"
    )
    if hasattr(scene, "eevee"):
        scene.eevee.taa_render_samples = 16
    scene.render.resolution_x = 640
    scene.render.resolution_y = 640
    scene.render.resolution_percentage = 100
    scene.render.image_settings.file_format = "JPEG"
    scene.render.image_settings.quality = 90
    scene.render.film_transparent = False
    scene.render.filepath = str(still_path)

    tracks = {track.name: track for track in armature.animation_data.nla_tracks}
    idle_track = tracks.get("Idle")
    walk_track = tracks.get("Walk")
    if idle_track:
        idle_track.mute = False
    if walk_track:
        walk_track.mute = True
    scene.frame_set(30)
    bpy.ops.render.render(write_still=True)

    video_created = False
    ffmpeg_available = bool(getattr(getattr(bpy.app, "build_options", None), "ffmpeg", False))
    if ffmpeg_available and walk_track:
        if idle_track:
            idle_track.mute = True
        walk_track.mute = False
        scene.frame_start = 1
        scene.frame_end = 33
        scene.render.image_settings.file_format = "FFMPEG"
        scene.render.ffmpeg.format = "MPEG4"
        scene.render.ffmpeg.codec = "H264"
        scene.render.ffmpeg.constant_rate_factor = "MEDIUM"
        scene.render.ffmpeg.ffmpeg_preset = "GOOD"
        scene.render.fps = 24
        scene.render.filepath = str(video_path)
        try:
            bpy.ops.render.render(animation=True)
            video_created = video_path.is_file() and video_path.stat().st_size > 0
        except Exception as error:
            # Keep the guaranteed still preview even if this Blender build
            # cannot initialize its bundled FFmpeg encoder or H.264 codec.
            print(f"Walk MP4 rendering unavailable; keeping JPEG preview: {error}")
            if video_path.exists():
                video_path.unlink()

    # Leave the editable project in a clean idle-preview state.
    if idle_track:
        idle_track.mute = False
    if walk_track:
        walk_track.mute = True
    scene.frame_set(30)
    scene.render.image_settings.file_format = "JPEG"
    scene.render.filepath = str(still_path)
    scene.frame_start = 1
    scene.frame_end = 60

    return {
        "still_preview": still_path.name,
        "still_preview_bytes": still_path.stat().st_size if still_path.is_file() else 0,
        "walk_preview": video_path.name if video_created else None,
        "walk_preview_bytes": video_path.stat().st_size if video_created else 0,
        "video_encoding": "H.264 / MP4" if video_created else None,
        "ffmpeg_available": ffmpeg_available,
        "preview_resolution": "640x640",
        "preview_fps": 24,
        "preview_note": "Rendered review aids; not game-ready cinematics or animation approval.",
    }


def main():
    args = arguments()
    source = Path(args.input).resolve()
    output = Path(args.output).resolve()
    blend_output = Path(args.blend_output).resolve()
    report_output = Path(args.report_output).resolve()
    require_source(source)
    for target in (output, blend_output, report_output):
        target.parent.mkdir(parents=True, exist_ok=True)

    mesh = import_mesh(source)
    report = prepare_geometry(mesh, args.target_triangles, args.target_height)
    armature, weight_method = add_humanoid_armature(mesh)
    add_basic_animations(armature)

    # Export and validate the game asset before adding any temporary preview stage.
    bpy.ops.object.select_all(action="DESELECT")
    mesh.select_set(True)
    armature.select_set(True)
    bpy.context.view_layer.objects.active = armature
    bpy.ops.export_scene.gltf(
        filepath=str(output),
        export_format="GLB",
        use_selection=True,
        export_animations=True,
        export_nla_strips=True,
        export_force_sampling=True,
        export_animation_mode="NLA_TRACKS",
        export_skins=True,
        export_apply=True,
    )
    gltf, output_bounds = validate_export(output, args.target_height)

    preview_report = {
        "still_preview": None,
        "still_preview_bytes": 0,
        "walk_preview": None,
        "walk_preview_bytes": 0,
        "video_encoding": None,
        "ffmpeg_available": bool(
            getattr(getattr(bpy.app, "build_options", None), "ffmpeg", False)
        ),
        "preview_resolution": "640x640",
        "preview_fps": 24,
        "preview_note": "Rendered review aids; not game-ready cinematics or animation approval.",
        "preview_error": None,
    }
    try:
        preview_report.update(render_previews(mesh, armature, output.parent))
    except Exception as error:
        # Previews are optional review aids. Preserve the already-exported GLB and
        # continue producing the editable project and machine-readable report.
        preview_path = output.parent / "player-preview.jpg"
        preview_report["still_preview"] = (
            preview_path.name if preview_path.is_file() else None
        )
        preview_report["still_preview_bytes"] = (
            preview_path.stat().st_size if preview_path.is_file() else 0
        )
        preview_report["preview_error"] = str(error)
        print(f"Character preview generation failed; keeping validated GLB: {error}")

    # Save after preview setup so the editable .blend retains the review stage.
    bpy.ops.wm.save_as_mainfile(filepath=str(blend_output))
    report.update({
        "source": str(source),
        "output": str(output),
        "blend_project": str(blend_output),
        "weight_method": weight_method,
        "bone_count": len(armature.data.bones),
        "animation_names": [item.get("name") for item in gltf.get("animations", [])],
        "coordinate_contract": "glTF +Y up / +Z forward; Blender processing +Z up / -Y forward",
        **output_bounds,
        "output_bytes": output.stat().st_size,
        **preview_report,
        "license": "CC BY 4.0; Model created with Meshy – CC BY 4.0 License",
        "limitations": [
            "Humanoid template placement assumes an upright A/T-pose biped.",
            "The generated Idle/Walk clips are blockout locomotion, not final animation.",
            "Inspect skin deformation before using this model in a release.",
        ],
    })
    report_output.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(report, indent=2))

if __name__ == "__main__":
    main()
