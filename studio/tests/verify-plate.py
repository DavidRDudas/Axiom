"""Check the plate-sketch demo with Blender 4.5's native binary STL reader."""
import math
from pathlib import Path
import sys

import bmesh
import bpy

path = Path(sys.argv[sys.argv.index("--") + 1]).resolve(strict=True)
bpy.ops.wm.read_factory_settings(use_empty=True)
result = bpy.ops.wm.stl_import(
    filepath=str(path), global_scale=1.0, use_scene_unit=False, use_mesh_validate=False
)
assert result == {"FINISHED"}
part, = bpy.context.scene.objects
mesh = bmesh.new()
mesh.from_mesh(part.data)
assert all(e.is_manifold and e.is_contiguous for e in mesh.edges)
assert all(v.is_manifold for v in mesh.verts)
assert len(mesh.verts) - len(mesh.edges) + len(mesh.faces) == -2
assert len(mesh.faces) == int.from_bytes(path.read_bytes()[80:84], "little")
dimensions = tuple(part.dimensions)
assert all(abs(x - y) < 1e-4 for x, y in zip(dimensions, (100, 52, 8)))
area = 96 * 25 * math.sin(2 * math.pi / 96) / 2
expected = 100 * 52 * 8 - 2 * area * 8 - 38 * 24 * 3
volume = mesh.calc_volume(signed=True)
assert abs(volume - expected) < 0.01, (volume, expected)
for x, y, height in [(-40, 0, None), (40, 0, None), (1, 3, 5), (25, 10, 8)]:
    hit, point, normal, _ = part.ray_cast((x, y, 20), (0, 0, -1))
    if height is None:
        assert not hit, "through bore is blocked"
    else:
        assert hit and abs(point.z - height) < 1e-5 and normal.z > 0.999
print(f"Closed plate, {dimensions} mm, {len(mesh.faces)} facets, {volume:.5f} mm^3")
print("Both holes clear, 5 mm pocket floor, 8 mm top, consistent winding")
mesh.free()
