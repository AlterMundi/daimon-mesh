# SPDX-License-Identifier: GPL-2.0-or-later
"""Headless preview render for daimon-mesh.

Run: blender -b --factory-startup --python-exit-code 1 --python preview.py -- JOB.json
Job: {"input": GLB, "output": PNG, "size": [w, h], "wireframe": bool,
      "anchors": bool, "engine": "auto"|"workbench"|"cycles", "samples": int}
Renders a three-quarter view with optional wireframe overlay and anchor markers.
"""
import json
import math
import sys
import time

import bpy
from mathutils import Vector


def material(name, rgba, emission=0.0):
    mat = bpy.data.materials.new(name)
    mat.diffuse_color = rgba
    mat.use_nodes = True
    bsdf = mat.node_tree.nodes.get("Principled BSDF")
    if bsdf is not None:
        bsdf.inputs["Base Color"].default_value = rgba
        if emission > 0 and "Emission Color" in bsdf.inputs:
            bsdf.inputs["Emission Color"].default_value = rgba
            bsdf.inputs["Emission Strength"].default_value = emission
    return mat


def bounds(meshes):
    lo = Vector((math.inf,) * 3)
    hi = Vector((-math.inf,) * 3)
    for obj in meshes:
        for corner in obj.bound_box:
            world = obj.matrix_world @ Vector(corner)
            lo = Vector(map(min, lo, world))
            hi = Vector(map(max, hi, world))
    return lo, hi


def main():
    started = time.time()
    job = json.load(open(sys.argv[sys.argv.index("--") + 1], encoding="utf-8"))
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.import_scene.gltf(filepath=job["input"])
    scene = bpy.context.scene
    meshes = [o for o in scene.objects if o.type == "MESH"]
    anchors = [o for o in scene.objects if o.type == "EMPTY"]
    tris = sum(len(p.vertices) - 2 for o in meshes for p in o.data.polygons)
    anchor_positions = []
    for empty in anchors:
        w = empty.matrix_world.translation
        anchor_positions.append({"name": empty.name,
                                 "position": [round(w.x, 6), round(w.z, 6), round(-w.y, 6)]})
    lo, hi = bounds(meshes)
    center = (lo + hi) / 2
    diag = max((hi - lo).length, 1e-3)

    if job.get("wireframe", True):
        wire_mat = material("dm_wire", (0.05, 0.05, 0.06, 1.0))
        for obj in meshes:
            dup = obj.copy()
            dup.data = obj.data.copy()
            scene.collection.objects.link(dup)
            dup.data.materials.clear()
            dup.data.materials.append(wire_mat)
            mod = dup.modifiers.new("wire", "WIREFRAME")
            mod.thickness = diag * 0.0018
            mod.use_replace = True

    if job.get("anchors", True) and anchors:
        mark = material("dm_anchor", (0.1, 0.85, 1.0, 1.0), emission=2.0)
        for empty in anchors:
            bpy.ops.mesh.primitive_uv_sphere_add(radius=diag * 0.012,
                                                 location=empty.matrix_world.translation)
            bpy.context.active_object.data.materials.append(mark)

    cam_data = bpy.data.cameras.new("dm_cam")
    cam_data.lens = 50
    cam = bpy.data.objects.new("dm_cam", cam_data)
    scene.collection.objects.link(cam)
    direction = Vector((1.0, -1.25, 0.8)).normalized()
    cam.location = center + direction * diag * 1.55
    cam.rotation_euler = (center - cam.location).to_track_quat("-Z", "Y").to_euler()
    scene.camera = cam
    cam_data.clip_end = diag * 20

    sun = bpy.data.objects.new("dm_sun", bpy.data.lights.new("dm_sun", "SUN"))
    sun.data.energy = 3.0
    sun.rotation_euler = (math.radians(50), math.radians(10), math.radians(35))
    scene.collection.objects.link(sun)
    world = bpy.data.worlds.new("dm_world")
    world.use_nodes = True
    bg = world.node_tree.nodes.get("Background")
    if bg is not None:
        bg.inputs[0].default_value = (0.82, 0.83, 0.86, 1.0)
        bg.inputs[1].default_value = 0.9
    world.color = (0.82, 0.83, 0.86)
    scene.world = world

    width, height = job.get("size", [800, 600])
    scene.render.resolution_x = width
    scene.render.resolution_y = height
    scene.render.resolution_percentage = 100
    scene.render.image_settings.file_format = "PNG"
    scene.render.image_settings.color_mode = "RGB"
    scene.render.image_settings.compression = 100
    scene.render.filepath = job["output"]

    engine = job.get("engine", "auto")
    used = None
    order = ["workbench", "cycles"] if engine == "auto" else [engine]
    for candidate in order:
        try:
            if candidate == "workbench":
                scene.render.engine = "BLENDER_WORKBENCH"
                shading = scene.display.shading
                shading.light = "STUDIO"
                shading.color_type = "MATERIAL"
                shading.show_cavity = True
                shading.background_type = "WORLD"
            else:
                scene.render.engine = "CYCLES"
                scene.cycles.device = "CPU"
                scene.cycles.samples = int(job.get("samples", 24))
                scene.cycles.use_denoising = False
            bpy.ops.render.render(write_still=True)
            used = candidate
            break
        except RuntimeError as err:
            print("daimon-mesh: render engine", candidate, "failed:", err)
    if used is None:
        raise SystemExit("no render engine succeeded")
    report = {"output": job["output"], "engine": used, "size": [width, height],
              "anchors": len(anchors), "tris": tris,
              "anchor_positions": anchor_positions, "seconds": round(time.time() - started, 3)}
    if job.get("report"):
        json.dump(report, open(job["report"], "w", encoding="utf-8"), indent=2)
    print("daimon-mesh-preview", json.dumps(report))


main()
