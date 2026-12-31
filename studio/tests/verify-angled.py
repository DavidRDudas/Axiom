"""Independent checks on the Studio --advanced exports, in STL millimetres."""
import math
from pathlib import Path
import sys

import bmesh
import bpy
from mathutils import Euler, Vector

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
part = read("angled", 0)
theta = math.radians(70)
tangent = Vector((math.cos(theta), math.sin(theta), 0))
normal = Vector((tangent.y, -tangent.x, 0))
center = Vector((40, -20, 10)) + tangent * 20
for station, expected in [(0, -4), (2.45, -4), (2.55, 7), (5.96, 7), (6.05, 0)]:
    probe(part, center + station * z, normal, expected)
probe(part, (0, 0, 0), z, 20)
for x in (0, 40.2):
    # Second ray falls beyond the original edge end on the leaning wall.
    probe(part, (x, -19, 0), z, 17 + math.sqrt(5), .009)

# Derive the bore direction from the independent stock rotation. The printer
# coordinate change maps engine (x, y, z) to (x, -z, y).
rotation = Euler(tuple(map(math.radians, (19, 28, -13))), 'XYZ')
v = rotation.to_matrix() @ Vector((0, 0, -1))
normal = Vector((v.x, -v.z, v.y))
center = Vector((9, -3, 7)) + normal * 24
radial = z.cross(normal).normalized()
for name in ("tilt", "ring"):
    part = read(name, 1)
    probe(part, center, normal, None)
    probe(part, center + radial * 3.45, normal, None)
    probe(part, center + radial * 4.6, normal, 0)
    if name == "tilt":
        probe(part, center + radial * 4, normal, -.5)
    else:
        probe(part, center + radial * 3.7, normal, -.7 + math.sqrt(.24), .008)

part = read("boss", 0)
for x, h in [(14, 20), (16, 10 - math.sqrt(3)), (18, 8)]:
    probe(part, (x, 0, 0), z, h)
part = read("taper", 0)
for x, h in [(12, 25), (14, 25 - 25 / (math.hypot(25, 10) + 10)), (16, 22.5)]:
    probe(part, (x, 0, 0), z, h)
print(checks, "directional probes passed")
