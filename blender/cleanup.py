# SPDX-License-Identifier: GPL-2.0-or-later
"""Headless Blender cleanup for daimon-mesh.

Run: blender -b --factory-startup --python-exit-code 1 --python cleanup.py -- JOB.json

The job JSON is produced and validated by mesh-core (see crates/mesh-core).
Coordinates in the job use glTF axes (Y up); Blender works Z up internally.
Writes the output GLB and a JSON report next to the path given in the job.
"""
import json
import math
import sys
import time

import bmesh
import bpy
from mathutils import Vector
from mathutils.bvhtree import BVHTree


def gltf_to_blender(v):
    return Vector((v[0], -v[2], v[1]))


def blender_to_gltf(v):
    return [round(v[0], 6), round(v[2], 6), round(-v[1], 6)]


def tri_count(obj):
    return sum(len(p.vertices) - 2 for p in obj.data.polygons)


def select_only(obj):
    for other in bpy.context.view_layer.objects:
        other.select_set(False)
    obj.select_set(True)
    bpy.context.view_layer.objects.active = obj


def apply_modifier(obj, mod):
    """Apply; returns False (and drops the modifier) when Blender refused."""
    select_only(obj)
    name = mod.name
    try:
        bpy.ops.object.modifier_apply(modifier=name)
    except RuntimeError:
        pass
    leftover = obj.modifiers.get(name)
    if leftover is not None:
        obj.modifiers.remove(leftover)
        return False
    return True


def weld(obj):
    """Merge split vertices (flat-shaded/seamed exports) so decimation can collapse."""
    dims = [d for d in obj.dimensions if d > 0]
    dist = max(max(dims, default=1.0) * 1e-5, 1e-7)
    bm = bmesh.new()
    bm.from_mesh(obj.data)
    before = len(bm.verts)
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=dist)
    merged = before - len(bm.verts)
    bm.to_mesh(obj.data)
    bm.free()
    if hasattr(obj.data, "has_custom_normals") and obj.data.has_custom_normals:
        select_only(obj)
        bpy.ops.mesh.customdata_custom_splitnormals_clear()
    obj.data.update()
    return merged


def surface_area(obj):
    return sum(p.area for p in obj.data.polygons)


def auto_voxel(obj, target):
    """Voxel size giving roughly 4x the part budget, bounded for thin parts."""
    area = max(surface_area(obj), 1e-9)
    size = math.sqrt(2.0 * area / (4.0 * max(target, 1)))
    thinnest = min(d for d in obj.dimensions if d > 0) if any(obj.dimensions) else size
    size = min(size, thinnest / 3.0)
    floor = math.sqrt(2.0 * area / 400000.0)  # never more than ~400k remesh tris
    return max(size, floor, 1e-5)


def shape_kept(before_dims, obj, before_tris, target):
    """Reject a remesh that collapsed the part (open shells, too-thin walls)."""
    if tri_count(obj) < min(target * 0.5, before_tris * 0.5):
        return False
    for old, new in zip(before_dims, obj.dimensions):
        if old > 1e-6 and abs(new - old) / old > 0.3:
            return False
    return True


def remesh_guarded(obj, mode, voxel_size, target):
    """Remesh, but restore the original data when the result lost the shape."""
    backup = obj.data.copy()
    dims = obj.dimensions.copy()
    before = tri_count(obj)
    size = voxel_size or auto_voxel(obj, target)
    done = remesh(obj, mode, size, target)
    if shape_kept(dims, obj, before, target):
        bpy.data.meshes.remove(backup)
        return done, size
    rejected = obj.data
    obj.data = backup
    bpy.data.meshes.remove(rejected)
    return done + "-rejected(shape lost; decimate only)", size


def remesh(obj, mode, voxel_size, target):
    if mode == "voxel":
        mod = obj.modifiers.new("dm_remesh", "REMESH")
        mod.mode = "VOXEL"
        mod.voxel_size = voxel_size
        mod.use_smooth_shade = True
        return "voxel" if apply_modifier(obj, mod) else "voxel-failed(decimate only)"
    if mode == "quadriflow":
        select_only(obj)
        before = len(obj.data.polygons)
        try:
            result = bpy.ops.object.quadriflow_remesh(
                target_faces=max(8, target // 2), use_mesh_symmetry=False
            )
        except RuntimeError:
            result = {"CANCELLED"}
        if "FINISHED" in result and len(obj.data.polygons) != before:
            return "quadriflow"
        # Quadriflow needs a manifold input; fall back to voxel remesh.
        return remesh(obj, "voxel", voxel_size, target) + "(quadriflow-fallback)"
    return "none"


def decimate(obj, target):
    passes = 0
    while tri_count(obj) > target * 1.05 and passes < 4:
        ratio = max(0.0005, min(1.0, target / float(tri_count(obj))))
        mod = obj.modifiers.new("dm_decimate", "DECIMATE")
        mod.decimate_type = "COLLAPSE"
        mod.ratio = ratio
        mod.use_collapse_triangulate = True
        if not apply_modifier(obj, mod):
            break
        passes += 1
    return passes


def smooth_normals(obj, angle_deg):
    select_only(obj)
    angle = math.radians(angle_deg)
    if hasattr(bpy.ops.object, "shade_smooth_by_angle"):
        bpy.ops.object.shade_smooth_by_angle(angle=angle)
    else:  # Blender < 4.1
        bpy.ops.object.shade_smooth()
        if hasattr(obj.data, "use_auto_smooth"):
            obj.data.use_auto_smooth = True
            obj.data.auto_smooth_angle = angle


def smart_uv(obj):
    select_only(obj)
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.uv.smart_project(angle_limit=math.radians(66.0), island_margin=0.02)
    bpy.ops.object.mode_set(mode="OBJECT")


def scene_bounds(meshes):
    lo = Vector((math.inf,) * 3)
    hi = Vector((-math.inf,) * 3)
    for obj in meshes:
        for corner in obj.bound_box:
            world = obj.matrix_world @ Vector(corner)
            lo = Vector(map(min, lo, world))
            hi = Vector(map(max, hi, world))
    return lo, hi


def build_bvh(meshes):
    depsgraph = bpy.context.evaluated_depsgraph_get()
    bm = bmesh.new()
    for obj in meshes:
        tmp = bmesh.new()
        tmp.from_object(obj, depsgraph)
        tmp.transform(obj.matrix_world)
        data = bpy.data.meshes.new("dm_tmp")
        tmp.to_mesh(data)
        tmp.free()
        bm.from_mesh(data)
        bpy.data.meshes.remove(data)
    tree = BVHTree.FromBMesh(bm)
    bm.free()
    return tree


def place_anchor(spec, lo, hi, tree):
    if "position" in spec:
        point = gltf_to_blender(spec["position"])
    else:
        u, v, w = spec["bbox"]  # normalized glTF axes: x, y(up), z
        glo = blender_to_gltf(lo)
        ghi = blender_to_gltf(hi)
        gmin = [min(glo[i], ghi[i]) for i in range(3)]
        gmax = [max(glo[i], ghi[i]) for i in range(3)]
        point = gltf_to_blender([gmin[i] + (gmax[i] - gmin[i]) * t for i, t in enumerate((u, v, w))])
    normal = None
    if spec.get("snap", "none") == "surface" and tree is not None:
        hit, hit_normal, _index, _dist = tree.find_nearest(point)
        if hit is not None:
            point, normal = hit, hit_normal
    empty = bpy.data.objects.new(spec["name"], None)
    empty.empty_display_type = "ARROWS"
    empty.empty_display_size = spec.get("size", 0.05)
    empty.location = point
    if normal is not None and spec.get("align", "none") == "normal":
        # Point the empty's +Z (glTF +Y) along the surface normal.
        empty.rotation_mode = "QUATERNION"
        empty.rotation_quaternion = normal.to_track_quat("Z", "Y")
    for key, value in (spec.get("extras") or {}).items():
        empty[key] = value
    empty["dm_anchor"] = True
    bpy.context.scene.collection.objects.link(empty)
    return {
        "name": spec["name"],
        "position": blender_to_gltf(point),
        "snapped": normal is not None,
    }


def main():
    started = time.time()
    job_path = sys.argv[sys.argv.index("--") + 1]
    with open(job_path, encoding="utf-8") as handle:
        job = json.load(handle)

    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.import_scene.gltf(filepath=job["input"])

    meshes = [o for o in bpy.context.scene.objects if o.type == "MESH"]
    if not meshes:
        raise SystemExit("input has no mesh objects")
    empties = [o for o in bpy.context.scene.objects if o.type == "EMPTY"]
    if not job.get("keep_existing_anchors", True):
        for obj in empties:
            bpy.data.objects.remove(obj, do_unlink=True)
        empties = []
    kept = [o.name for o in empties]

    # Bake transforms so remesh/decimate work in world scale.
    for obj in meshes:
        select_only(obj)
        bpy.ops.object.transform_apply(location=False, rotation=True, scale=True)

    if job.get("merge", "per_object") == "join" and len(meshes) > 1:
        for other in bpy.context.view_layer.objects:
            other.select_set(other in meshes)
        bpy.context.view_layer.objects.active = meshes[0]
        bpy.ops.object.join()
        meshes = [meshes[0]]
        meshes[0].name = job.get("joined_name", "mesh")

    tris_before = sum(tri_count(o) for o in meshes)
    target_total = int(job["target_tris"])
    min_part = int(job.get("min_part_tris", 12))

    parts = []
    for obj in meshes:
        share = tri_count(obj) / float(max(tris_before, 1))
        target = max(min_part, int(round(target_total * share)))
        before = tri_count(obj)
        welded = weld(obj) if job.get("weld", True) else 0
        mode = "none"
        voxel_used = None
        if job.get("remesh", "none") != "none" and before > target:
            mode, voxel_used = remesh_guarded(obj, job["remesh"], job.get("voxel_size"), target)
        passes = decimate(obj, target) if tri_count(obj) > target else 0
        smooth_normals(obj, float(job.get("smooth_angle_deg", 35.0)))
        uv = job.get("uv", "auto")
        lost_uv = len(obj.data.uv_layers) == 0
        remeshed = mode != "none" and "rejected" not in mode
        if uv == "smart" or (uv == "auto" and (lost_uv or remeshed)):
            smart_uv(obj)
            uv_done = "smart"
        else:
            uv_done = "kept" if not lost_uv else "none"
        parts.append({
            "name": obj.name, "tris_before": before, "tris_after": tri_count(obj),
            "welded_vertices": welded, "remesh": mode, "voxel_size": voxel_used, "decimate_passes": passes, "uv": uv_done,
            "materials": [m.name for m in obj.data.materials if m],
        })

    lo, hi = scene_bounds(meshes)
    tree = build_bvh(meshes) if job.get("anchors") else None
    anchors = [place_anchor(spec, lo, hi, tree) for spec in job.get("anchors", [])]

    export = dict(filepath=job["output"], export_format="GLB", export_extras=True,
                  export_yup=True, export_apply=True)
    bpy.ops.export_scene.gltf(**export)

    blo, bhi = blender_to_gltf(lo), blender_to_gltf(hi)
    report = {
        "input": job["input"], "output": job["output"],
        "blender": bpy.app.version_string,
        "target_tris": target_total,
        "tris_before": tris_before,
        "tris_after": sum(p["tris_after"] for p in parts),
        "parts": parts,
        "anchors_kept": kept,
        "anchors_added": anchors,
        "bounds_gltf": {"min": [min(a, b) for a, b in zip(blo, bhi)],
                        "max": [max(a, b) for a, b in zip(blo, bhi)]},
        "seconds": round(time.time() - started, 3),
    }
    with open(job["report"], "w", encoding="utf-8") as handle:
        json.dump(report, handle, indent=2)


main()
