"""Audit the seven-feature mounting block using Blender's native STL reader."""
from pathlib import Path
import sys

import bmesh
import bpy

path = Path(sys.argv[sys.argv.index("--") + 1]).resolve(strict=True)
bpy.ops.wm.read_factory_settings(use_empty=True)
result = bpy.ops.wm.stl_import(filepath=str(path), global_scale=1.0, use_scene_unit=False,
                               use_mesh_validate=False)
assert result == {"FINISHED"}
part, = bpy.context.scene.objects
mesh = bmesh.new()
mesh.from_mesh(part.data)
assert all(e.is_manifold and e.is_contiguous for e in mesh.edges)
assert all(v.is_manifold for v in mesh.verts)
assert len(mesh.verts) - len(mesh.edges) + len(mesh.faces) == -2
assert len(mesh.faces) == int.from_bytes(path.read_bytes()[80:84], "little")
assert tuple(part.dimensions) == (100, 68, 39)
volume = mesh.calc_volume(signed=True)
assert volume > 0


def probe(origin, axis, depth, normal=None):
    direction = [0, 0, 0]
    direction[axis] = 1 if origin[axis] < 0 else -1
    hit, point, n, _ = part.ray_cast(origin, direction)
    if depth is None:
        assert not hit, (origin, point)
    else:
        assert hit and abs(point[axis] - depth) < 0.005, (origin, point, depth)
        if normal:
            assert sum(a * b for a, b in zip(n, normal)) > 0.995, (origin, n)


# Z-up millimetres. Probe the two bores and the blind port from three directions.
probe((-20, 0, 55), 2, None)
probe((24, -60, 12), 1, None)
probe((60, 0, 12), 0, 41, (1, 0, 0))
# The two top lands, the 45-degree bevel and a point on the 1 mm tangent arc.
probe((-14, 0, 55), 2, 39)
probe((-10, 0, 55), 2, 34)
probe((-7, 0, 55), 2, 33, (2 ** -0.5, 0, 2 ** -0.5))
probe((-11.4, 0, 55), 2, 38.8, (0.6, 0, 0.8))
# A 6 mm rounded stock corner, a chamfered front pad and the rounded slot.
probe((49.5, 29.5, 55), 2, None)
probe((46, 28, 55), 2, 24)
probe((11.5, -60, 5.5), 1, -30)
probe((13, -60, 6), 1, -38)
probe((30.7, -60, 14.7), 1, -38)
probe((30, -60, 14), 1, None)
print(f"Closed block, {tuple(part.dimensions)} mm, {len(mesh.faces)} facets, {volume:.5f} mm^3")
print("13 probes passed including the side slot, blind port, fillet and chamfer normals")
mesh.free()
