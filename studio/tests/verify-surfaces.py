"""Independent measurements on Studio's binary STL files with Blender, in mm."""
from itertools import combinations
from pathlib import Path
import math
import sys

import bmesh
import bpy
from mathutils import Vector

root = Path(sys.argv[sys.argv.index("--") + 1]).resolve(strict=True)
errors = {"rail radius": [], "rail circle": [], "rail corner": [],
          "rail plane": [], "flange radius": [],
          "flange between stations": [], "upright radius": [], "stock": []}


def read(name, genus, directory=root):
    path = directory / (name + ".stl")
    bpy.ops.wm.read_factory_settings(use_empty=True)
    assert bpy.ops.wm.stl_import(filepath=str(path), global_scale=1, use_scene_unit=False,
                                 use_mesh_validate=False) == {"FINISHED"}
    obj, = bpy.context.scene.objects
    mesh = bmesh.new()
    mesh.from_mesh(obj.data)
    assert all(v.is_manifold for v in mesh.verts)
    assert all(e.is_manifold and e.is_contiguous for e in mesh.edges)
    assert len(mesh.verts) - len(mesh.edges) + len(mesh.faces) == 2 - 2 * genus
    assert len(mesh.faces) == int.from_bytes(path.read_bytes()[80:84], "little")
    volume = mesh.calc_volume(signed=True)
    assert volume > 0
    print(name, len(mesh.faces), "triangles", round(volume, 5), "mm^3")
    mesh.free()
    return obj


def check(key, delta, limit=0.001):
    assert abs(delta) < limit, (key, delta, limit)
    errors[key].append(abs(delta))


def smooth(a, b, t):
    return a + (b - a) * t * t * (3 - 2*t)


def circle(a, b, c):
    x = (b-a).normalized()
    y = ((c-a) - x*(c-a).dot(x)).normalized()
    mid = (a+b)*0.5
    center = mid + y * (((c-mid).length_squared - (a-mid).length_squared) / (2*y.dot(c-mid)))
    radius = (a-center).length
    return center, radius, x, y


def printer(v):
    return Vector((v.x, -v.z, v.y))


def directions(nodes):
    return [(b - a).normalized() for a, b in zip(nodes, nodes[1:])]


# Independently transport the sharp corner of the original rectangle along
# the sweep. This defines the target path and its length.
rail = read("rail", 0)
centers = list(map(Vector, [
    (-80, 20, 0), (-66, 20, 0), (-52, 20, 0), (-38, 22, -1), (-24, 26, -4),
    (-10, 31, -8), (4, 35, -11), (18, 37, -12), (32, 37, -10), (46, 35, -6),
    (60, 33, 0), (74, 33, 6), (88, 34, 11)]))
segments = directions(centers)
prev, up = segments[0], Vector((0, 1, 0))
nodes = []
for i, center in enumerate(centers):
    tangent = (segments[max(i-1, 0)] + segments[min(i, len(segments)-1)]).normalized()
    up = prev.rotation_difference(tangent) @ up
    side = tangent.cross(up).normalized()
    up = side.cross(tangent).normalized()
    nodes.append(printer(center + up*13 + side*16))
    prev = tangent
lengths = [0]
for a, b in zip(nodes, nodes[1:]):
    lengths.append(lengths[-1] + (b-a).length)
edges = directions(nodes)
# On each arc the two consecutive chords meeting at an interior
# vertex are equal and nearly collinear. Use the shortest such pair to
# skip end-cap diagonals and ignore links between close sections.
short = {}
pos = [v.co.copy() for v in rail.data.vertices]
for e in rail.data.edges:
    a, b = e.vertices
    if (pos[a]-pos[b]).length < 0.6:
        short.setdefault(a, []).append(b)
        short.setdefault(b, []).append(a)
adjacency = {}
for at, candidates in short.items():
    pairs = []
    for a, b in combinations(candidates, 2):
        x, y = pos[a]-pos[at], pos[b]-pos[at]
        if abs(x.length-y.length) < 0.00002 and x.normalized().dot(y.normalized()) < -0.99:
            pairs.append((x.length, a, b))
    if pairs:
        _, a, b = min(pairs)
        for j in (a, b):
            adjacency.setdefault(at, set()).add(j)
            adjacency.setdefault(j, set()).add(at)
stations = []
while adjacency:
    at = next(i for i, neighbors in adjacency.items() if len(neighbors) == 1)
    row = []
    while True:
        row.append(pos[at])
        remaining = [i for i in adjacency.pop(at) if i in adjacency]
        if not remaining:
            break
        at, = remaining
    assert len(row) == 25, len(row)
    a, c, b = row[0], row[12], row[-1]
    center, radius, x, y = circle(a, b, c)
    corner = center + (a+b-2*center) / (1+(a-center).normalized().dot((b-center).normalized()))
    closest = []
    for i, direction in enumerate(edges):
        s = min(lengths[i+1]-lengths[i], max(0, direction.dot(corner-nodes[i])))
        closest.append(((corner - (nodes[i]+s*direction)).length, lengths[i]+s))
    error, length = min(closest)
    check("rail corner", error)
    stations.append(length)
    f = 2*length/lengths[-1]
    r = smooth(2, 7, f) if f <= 1 else smooth(7, 3, f-1)
    check("rail radius", radius-r)
    for v in row:
        check("rail circle", (v-center).length - radius)
        check("rail plane", x.cross(y).dot(v-center))
assert len(stations) == 72 and len(set(stations)) == 72
for target in lengths + [lengths[-1]/2]:
    assert min(abs(t-target) for t in stations) < 0.001


def depth(obj, corner, out):
    ray = Vector(out).normalized()
    hit, point, normal, _ = obj.ray_cast(Vector(corner) + ray*12, -ray)
    assert hit and normal.dot(ray) > 0, (corner, out)
    return (Vector(corner) - point).dot(ray)


# Bisectors of right-angled corners. Measure between angular samples
# separately because the stock itself is a 64-sided cylinder.
scale = math.sqrt(2) - 1
flange = read("flange", 0)
for i in range(128):
    theta = i*math.tau/128
    x, y = math.cos(theta), math.sin(theta)
    r = smooth(2, 5, min(i, 128-i)/64)
    d = depth(flange, (30*x, 30*y, 18), (x, y, 1))
    if i % 2:
        check("flange between stations", d-r*scale, 0.06)
    else:
        check("flange radius", d/scale-r)

housing = read("housing", 1)
for sx, sy, top, bottom in [(-1, -1, 3, 8.5), (1, -1, 4.5, 20.5),
                            (1, 1, 6, 8.5), (-1, 1, 4.5, 8.5)]:
    for i in range(257):
        t = min(0.9999, max(0.0001, i/256))
        z = bottom + (30-top-bottom)*t
        d = depth(housing, (sx*47, sy*32, z), (sx, sy, 0))
        check("upright radius", d/scale - smooth(4, 10, t), 0.005)


def stock(origin, direction, target):
    axis = Vector(direction)
    hit, p, normal, _ = housing.ray_cast(Vector(origin), axis)
    if target is None:
        assert not hit, (origin, p)
    else:
        assert hit and normal.dot(axis) < 0
        check("stock", (p-Vector(target)).length)


for x in [-9.99, 0, 9.99]:
    stock((x, -100, 16), (0, 1, 0), None)
for x, z in [(-10.01, 16), (10.01, 16), (0, 12.99), (0, 19.01)]:
    stock((x, -100, z), (0, 1, 0), (x, -32, z))
stock((100, -22, 16), (-1, 0, 0), (30, -22, 16))
stock((38, -100, 16), (0, 1, 0), (38, -15.5, 16))
stock((38, -22, 16), (0, 0, 1), (38, -22, 20.5))
stock((38, -22, 16), (0, 0, -1), (38, -22, 11.5))
stock((52, 0, 45), (0, 0, -1), (52, 0, 8.5))
check("stock", depth(housing, (47, -32, 10), (1, -1, 0)))


# Optional repeatable family of irregular creases between two curved faces.
# Arguments after the Studio checks directory are a CLI and a fresh folder.
def lofts(cli, destination):
    from itertools import product
    import json
    import subprocess

    destination.mkdir()
    errors["loft radius"] = []
    errors["loft circle"] = []

    def mm(v):
        return "%.9fmm" % v

    for n, k, peak in product((48, 72, 96), (2, 3, 4), (3, 6)):
        points = []
        for i in range(n):
            t = math.tau*i/n
            q = 1 + 0.06*math.cos(k*t+0.3) + 0.02*math.sin(2*t)
            points.append((42*q*math.cos(t), 31*q*math.sin(t)))
        layers = []
        for height, scale_factor in [(0, 0.69), (20, 1), (40, 0.74)]:
            layers.append(mm(height))
            layers.extend(mm(d*scale_factor) for xy in points for d in xy)
        seed = [mm(d) for x, y in points[:2] for d in (x, 20, -y)]
        name = "n%dk%dm%d" % (n, k, peak)
        source = destination / (name + ".ax")
        stl = destination / (name + ".stl")
        source.write_text(f"blank = loft({n}," + ",".join(layers) + ")\n"
                          f"part = blend_path(blank,2mm,{peak}mm,2mm," + ",".join(seed) + ")\n",
                          encoding="ascii")
        result = subprocess.run([cli, "export", source, "--out", stl, "--json"],
                                check=True, capture_output=True, text=True, timeout=30)
        screen = json.loads(result.stdout)["parts"][0]["intersection_screen"]
        assert screen["complete"] and not screen["suspect_pairs"]
        obj = read(name, 0, destination)
        vertices = [v.co.copy() for v in obj.data.vertices]
        path = [Vector((x, y, 20)) for x, y in points]
        tangent = directions(path + path[:1])
        distance = [0]
        for i, a in enumerate(path):
            distance.append(distance[-1] + (a-path[(i+1) % n]).length)
        for i, p in enumerate(path):
            t = 2*distance[i]/distance[-1]
            radius = smooth(2, peak, min(t, 2-t))
            normal = (tangent[i-1]+tangent[i]).normalized()
            row = [v-p for v in vertices if abs((v-p).dot(normal)) < 0.0001 and (v-p).length < 1.1*radius]
            assert len(row) == 25, (name, i, len(row))
            a, b = max(combinations(row, 2), key=lambda pair: (pair[1]-pair[0]).length)
            c = max(row, key=lambda v: (b-a).cross(v-a).length)
            center, fitted, _, _ = circle(a, b, c)
            check("loft radius", fitted-radius)
            for v in row:
                check("loft circle", (v-center).length-fitted)


args = sys.argv[sys.argv.index("--")+1:]
if len(args) > 1:
    _, exe, folder = args
    lofts(Path(exe).resolve(strict=True), Path(folder).resolve())
for name, values in errors.items():
    print(name, len(values), "max abs error (mm)", max(values))
print("PASS", sum(map(len, errors.values())), "measurements and 3 clear tunnel rays")
