"""Measure the exported triangles independently in Blender, in STL millimetres."""
from pathlib import Path
import math
import sys

import bmesh
import bpy
from mathutils import Euler, Vector


directory = Path(sys.argv[sys.argv.index("--") + 1]).resolve(strict=True)
z = Vector((0, 0, 1))
probes = 0
errors = {"side": [], "upright": [], "ring": [], "between angles": []}


def read(name, genus, size):
    path = directory / (name + ".stl")
    bpy.ops.wm.read_factory_settings(use_empty=True)
    assert bpy.ops.wm.stl_import(filepath=str(path), global_scale=1,
                                 use_scene_unit=False, use_mesh_validate=False) == {"FINISHED"}
    part, = bpy.context.scene.objects
    if size:
        assert tuple(round(v, 3) for v in part.dimensions) == size
    mesh = bmesh.new()
    mesh.from_mesh(part.data)
    assert all(v.is_manifold for v in mesh.verts)
    assert all(e.is_manifold and e.is_contiguous for e in mesh.edges)
    assert len(mesh.verts) - len(mesh.edges) + len(mesh.faces) == 2 - 2 * genus
    assert len(mesh.faces) == int.from_bytes(path.read_bytes()[80:84], "little")
    volume = mesh.calc_volume(signed=True)
    assert volume > 0
    print(name, len(mesh.faces), "triangles", round(volume, 5), "mm^3")
    mesh.free()
    return part


def distance(p, direction, outside=12):
    global probes
    probes += 1
    ray = Vector(direction).normalized()
    hit, point, normal, _ = part.ray_cast(Vector(p) + ray * outside, -ray)
    if not hit:
        return None
    assert normal.dot(ray) > 0, (p, ray, normal)
    return (point - Vector(p)).dot(ray)


def probe(p, direction, target):
    d = distance(p, direction, 50)
    if target is None:
        assert d is None, (p, d)
    else:
        assert d is not None and abs(d - target) < .006, (p, target, d)


def radius(kind, a, b, start, end, axis, inside=False):
    # Along the 45-degree bisector the surface is R*(sqrt(2)-1) from
    # the old sharp edge. The signed displacement reverses at a reflex turn.
    for i in range(257):
        t = min(.99999, max(.00001, i / 256))
        target = a + (b - a)*t*t*(3 - 2*t)
        p = Vector(start).lerp(Vector(end), t)
        d = distance(p, axis)
        assert d is not None, (kind, i, p)
        actual = d / (math.sqrt(2) - 1) * (1 if inside else -1)
        err = abs(actual - target)
        assert err < .005, (kind, i, p, target, actual)
        errors[kind].append(err)


def holes(points):
    for x, y in points:
        probe((x, y, 0), z, None)
        probe((x + 4.46, y, 0), z, None)
        probe((x + 4.54, y, 0), z, 20)


part = read("branch", 2, (112, 58, 20))
holes([(-30, 0), (30, 0)])
radius("side", 2, 6, (-56, -29, 20), (46, -29, 20), (0, -1, 1))
radius("side", 6, 3, (56, -19, 20), (56, 29, 20), (1, 0, 1))
radius("upright", 4, 10, (56, -29, 0), (56, -29, 14), (1, -1, 0))
probe((-55, 28, 0), z, 20)

part = read("miter", 2, (112, 58, 20))
for theta in (15, 30, 45, 60, 75):
    d = 6*(1 - math.cos(math.radians(theta)))
    probe((56-d, -29+d, 0), z, 14 + 6*math.sin(math.radians(theta)))
probe((55.9, -28.9, 0), -z, 0)

part = read("reflex", 3, (110, 70, 20))
radius("side", 3, 6, (55, -5, 20), (12, -5, 20), (0, 1, 1))
radius("side", 6, 4, (5, 2, 20), (5, 35, 20), (1, 0, 1))
radius("upright", 3, 7, (5, -5, 0), (5, -5, 14), (1, 1, 0), True)
# Permanently filled at the foot, untouched just beyond the round.
probe((5.5, -4.5, 0), -z, 0)
probe((8, -2, 0), z, None)

part = read("elbow", 3, (110, 70, 20))
holes([(-39, -20), (39, -20), (-10, 20)])
# Follow meridians from the first tangent, through the middle of each
# junction and back to the next tangent, including the closed seam.
corners = [(-55, -35, 3), (55, -35, 4), (55, -5, 5),
           (5, -5, 6), (5, 35, 5), (-55, 35, 4)]
normals = [Vector(v) for v in [(0,-1,0), (1,0,0), (0,1,0), (1,0,0), (0,1,0), (-1,0,0)]]
for i, (x, y, r) in enumerate(corners):
    u, v = normals[i-1], normals[i]
    sign = -1 if i == 3 else 1
    center = Vector((x, y, 0)) - sign*10*(u + v)
    radius("upright", 4, 10, (x, y, 0), (x, y, 20-r), u+v, i == 3)
    for angle in (0, 15, 30, 45, 60, 75, 90):
        ray = math.cos(math.radians(angle))*u + math.sin(math.radians(angle))*v
        for section in (15, 30, 45, 60, 75):
            t = math.radians(section)
            p = center + (sign*10 - r*(1-math.cos(t)))*ray
            d = distance(p, z, 50)
            target = 20 - r + r*math.sin(t)
            assert d is not None and abs(d-target) < .006, (i, angle, section, d, target)
            errors["ring"].append(abs(d-target))

    # Two half-steps away from the grid lines, along the ideal surface
    # normal. A short ray avoids crossing the opposite wall in the notch.
    for j in range(0, 24, 2):
        angle = math.radians((j + .5)*3.75)
        radial = math.cos(angle)*u + math.sin(angle)*v
        for k in range(0, 24, 2):
            theta = math.radians((k + .5)*3.75)
            normal = math.cos(theta)*radial + math.sin(theta)*z
            point = center + (sign*10 - r)*radial + (20 - r)*z + r*normal
            d = distance(point, normal, 1)
            assert d is not None and abs(d) < .015, (i, j, k, d)
            errors["between angles"].append(abs(d))

part = read("tilted-branch", 0, None)
rot = Euler(tuple(map(math.radians, (19, 28, -13))), 'XYZ').to_matrix()
for axis, half in [((1, 0, 0), 35), ((0, 1, 0), 12), ((0, 0, 1), 23)]:
    v = rot @ Vector(axis)
    n = Vector((v.x, -v.z, v.y))
    for sign in (-1, 1):
        probe((0, 0, 0), sign*n, half)

for name, values in errors.items():
    print(name, len(values), "maximum absolute error", max(values), "mm")
print(probes, "ray checks passed")
