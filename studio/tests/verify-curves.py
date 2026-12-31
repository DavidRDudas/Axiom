"""Independent checks on the Studio --curves exports, in STL millimetres."""
import math
from pathlib import Path
import sys

import bmesh
import bpy
from mathutils import Vector

directory = Path(sys.argv[sys.argv.index("--") + 1]).resolve(strict=True)
checks = 0


def read(name, genus):
    path = directory / (name + ".stl")
    bpy.ops.wm.read_factory_settings(use_empty=True)
    result = bpy.ops.wm.stl_import(filepath=str(path), global_scale=1, use_scene_unit=False,
                                   use_mesh_validate=False)
    assert result == {"FINISHED"}
    part, = bpy.context.scene.objects
    mesh = bmesh.new()
    mesh.from_mesh(part.data)
    assert all(v.is_manifold for v in mesh.verts)
    assert all(e.is_manifold and e.is_contiguous for e in mesh.edges)
    assert len(mesh.verts) - len(mesh.edges) + len(mesh.faces) == 2 - 2 * genus
    assert mesh.calc_volume(signed=True) > 0
    assert len(mesh.faces) == int.from_bytes(path.read_bytes()[80:84], "little")
    print(name, len(mesh.faces), "triangles", round(mesh.calc_volume(signed=True), 5), "mm^3")
    mesh.free()
    return part


def probe(part, origin, outward, expected, tolerance=.006):
    global checks
    p = Vector(origin)
    axis = Vector(outward).normalized()
    hit, point, _, _ = part.ray_cast(p + 100 * axis, -axis)
    if expected is None:
        assert not hit, (part.name, p, point)
    else:
        actual = (point - p).dot(axis)
        assert hit and abs(actual - expected) < tolerance, (part.name, p, actual, expected)
    checks += 1



z = Vector((0, 0, 1))
part = read("flow", 3)
assert tuple(round(v, 3) for v in part.dimensions) == (112, 58, 14)
for x in (-39, 39):
    probe(part, (x, 0, 0), z, None)
    probe(part, (x, 5, 0), z, 13.2)
    probe(part, (x, 6, 0), z, 14)

# Bracket both sides of the independently evaluated cubic and arc boundaries.
for i in range(1, 12):
    t = i / 12
    u = 1 - t
    x = -16 * u**3 - 21 * u**2*t + 21 * u*t**2 + 16 * t**3
    y = 7 + 21*t*u
    for sign in (-1, 1):
        probe(part, (x, sign*(y - .035), 0), z, None)
        probe(part, (x, sign*(y + .035), 0), z, 14)
        angle = math.pi*(t - .5)
        for r, height in [(6.965, None), (7.035, 14)]:
            probe(part, (sign*(16 + r*math.cos(angle)), r*math.sin(angle), 0), z, height)

# Each upright is R11. Follow the R6 meridian around its complete quarter turn.
for sx in (-1, 1):
    for sy in (-1, 1):
        for degrees in (0, 15, 45, 75, 90):
            a = math.radians(degrees)
            for section in (15, 45, 75):
                b = math.radians(section)
                radius = 5 + 6*math.cos(b)
                point = (sx*(45 + radius*math.cos(a)), sy*(18 + radius*math.sin(a)), 0)
                probe(part, point, z, 8 + 6*math.sin(b))
        probe(part, (55*sx, 28*sy, 0), z, None)

part = read("paired", 0)
for a, b in [(30, 60), (45, 75), (45, 45), (75, 45), (60, 60)]:
    x = 51 + 5*math.cos(math.radians(a))
    y = -24 - 5*math.cos(math.radians(b))
    depth = max(x - 51, -24 - y)
    probe(part, (x, y, 0), z, 9 + math.sqrt(25 - depth**2))
probe(part, (-55, 28, 0), z, 14)

part = read("varying", 0)
errors = []
direction = Vector((0, -1, 1)).normalized()
for i in range(257):
    t = min(.99999, max(.00001, i / 256))
    u = 2*t if t < .5 else 2*t - 1
    radius = 2 + 4*u*u*(3-2*u) if t < .5 else 6 - 3*u*u*(3-2*u)
    corner = Vector((-56 + 112*t, -29, 14))
    hit, point, _, _ = part.ray_cast(corner + direction*40, -direction)
    assert hit
    measured = (corner - point).dot(direction) / (math.sqrt(2)-1)
    error = abs(measured-radius)
    assert error < (.001 if i % 4 == 0 else .005), (i, radius, measured)
    errors.append(error)
print(checks, "surface probes passed")
print("Radius error at 65 loft sections", max(errors[::4]), "mm")
print("Radius error across all 257 sampled positions", max(errors), "mm")
