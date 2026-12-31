"""Measure the Contour wheel STL against an independent circular construction.

Run using Python 3.9+ with --stl FILE for edge checks only.
Run in Blender with -- FOLDER, or -- FOLDER CLI FRESH_OUTPUT for refinement.
All distances below are millimetres. Require an unmodified example wheel.
"""
from pathlib import Path
from collections import defaultdict
from math import asin, atan2, cos, degrees, hypot, pi, sin, sqrt, tau
import subprocess
import sys

if not __debug__:
    raise RuntimeError("These checks require Python assertions")


def model(n):
    """Same transverse profile at a different angular density."""
    points = []
    for j in range(-14, 15):
        t = pi/4 + abs(j)*0.02
        points.extend([38 + 40*(cos(t)-cos(pi/4)),
                       18 + (1 if j >= 0 else -1)*40*(sin(t)-sin(pi/4))])
    profile = [0, points[1], *points, 0, points[-1]]
    seed = [38, 18, 0, 38*cos(tau/n), 18, -38*sin(tau/n)]
    def lengths(values):
        return ", ".join(f"{v:.9f}mm" for v in values)
    return (f"blank = revolve({n}, {lengths(profile)})\n"
            f"part = blend_path(blank,2mm,6mm,2mm,{lengths(seed)})\n")


def target(angle):
    # For internal tangency, each flank center is 40-r from the
    # fillet center. Use the exact circles, independent of the mesh.
    t = min(angle, tau-angle)/pi
    r = 2 + 4*t*t*(3-2*t)
    d = 40/sqrt(2)
    return 38-d+sqrt((40-r)**2-d*d), r, asin(d/(40-r))


def chord(j):
    # Two short end chords and 64 interior chords.
    if j == 0 or j == 66:
        return j/66
    return (j-0.875)/64.25


def check_edges(vertices, edges, count):
    """Classify shared edges by polar station and height, independent of STL order."""
    rows = defaultdict(list)
    for p in vertices:
        x, y, z = p
        if hypot(x, y) < 25:
            continue
        angle = atan2(y, x) % tau
        i = round(angle*count/tau) % count
        _, r, limit = target(tau*i/count)
        if abs(z-18) <= r*sin(limit)+0.001:
            rows[i].append(p)
    assert len(rows) == count and all(len(row) == 67 for row in rows.values())
    row_index = {}
    sections, contacts, diagonal, supports, arc_edges = [], [], [], [], []
    sample, spatial = [], []
    for i, points in rows.items():
        theta = tau*i/count
        c, r, limit = target(theta)
        for j, p in enumerate(sorted(points, key=lambda w: w[2])):
            row_index[p] = (i, j)
            x, y, z = p
            a = limit*(2*chord(j)-1)
            rho = c+r*cos(a)
            # Keep transverse errors separate from angular station drift.
            sample.append(hypot(hypot(x,y)-rho, z-18-r*sin(a)))
            spatial.append(hypot(x-rho*cos(theta), y-rho*sin(theta), z-18-r*sin(a)))
    for a, b, change in edges:
        if a not in row_index or b not in row_index:
            if max(abs(v[2]-18) for v in (a,b)) < 6.7:
                supports.append(change)
            continue
        i, j = row_index[a]
        k, l = row_index[b]
        if i == k:
            assert abs(j-l) == 1
            sections.append(change)
        else:
            # Include the closing seam. No edge may skip a section or arc chord.
            assert (i-k) % count in (1, count-1) and abs(j-l) <= 1
            if j != l:
                diagonal.append(change)
            elif j in (0, 66):
                contacts.append(change)
            else:
                arc_edges.append(change)
    assert len(sections) == len(diagonal) == 66*count
    assert len(contacts) == 2*count and len(arc_edges) == 65*count
    return {"section vertex mm": sample, "3D vertex mm": spatial,
            "across section deg": sections,
            "at contact deg": contacts, "diagonal deg": diagonal,
            "along arc deg": arc_edges, "flank deg": supports}


def report(metrics):
    for name, values in metrics.items():
        print(name, len(values), "max", round(max(values), 7),
              "rms", round(sqrt(sum(x*x for x in values)/len(values)), 7))
    peak = {name: max(values) for name, values in metrics.items()}
    assert peak["section vertex mm"] < 0.0003
    assert peak["across section deg"] < 0.80 and peak["at contact deg"] < 0.20
    assert peak["diagonal deg"] < 0.08 and peak["along arc deg"] < 2
    return peak


def binary_check(path):
    """Headless CI mode. Pair actual float32 positions without welding or repair."""
    import struct

    def cross(a, b):
        x, y, z = a
        u, v, w = b
        return (y*w-z*v, z*u-x*w, x*v-y*u)

    data = path.read_bytes()
    triangles, = struct.unpack_from("<I", data, 80)
    assert len(data) == 84+50*triangles
    vertices, directed = set(), {}
    for i in range(triangles):
        a, b, c = [struct.unpack_from("<3f", data, 96+50*i+12*j) for j in range(3)]
        n = cross(tuple(x-y for x,y in zip(b,a)), tuple(x-y for x,y in zip(c,a)))
        assert hypot(*n) > 0
        for p, q in ((a,b), (b,c), (c,a)):
            vertices.add(p)
            assert (p,q) not in directed
            directed[p,q] = n
    assert len(vertices)-len(directed)//2+triangles == 2

    def edges():
        for (p,q), u in directed.items():
            assert (q,p) in directed, "open edge"
            if p < q:
                v = directed[q,p]
                yield p, q, degrees(atan2(hypot(*cross(u,v)), sum(x*y for x,y in zip(u,v))))

    peak = report(check_edges(vertices, edges(), 480))
    assert peak["flank deg"] < 2 and peak["section vertex mm"] < 0.00005
    assert peak["3D vertex mm"] < 0.0002


def measure(path, count):
    import bmesh
    import bpy
    from mathutils import Vector
    bpy.ops.wm.read_factory_settings(use_empty=True)
    assert bpy.ops.wm.stl_import(filepath=str(path), use_scene_unit=False,
                                 use_mesh_validate=False) == {"FINISHED"}
    obj, = bpy.context.scene.objects
    mesh = bmesh.new()
    mesh.from_mesh(obj.data)
    mesh.normal_update()
    assert len(mesh.faces) == int.from_bytes(path.read_bytes()[80:84], "little")
    assert len(mesh.verts)-len(mesh.edges)+len(mesh.faces) == 2
    assert mesh.calc_volume(signed=True) > 0
    assert all(v.is_manifold for v in mesh.verts)
    assert all(e.is_manifold and e.is_contiguous for e in mesh.edges)

    def edges():
        for e in mesh.edges:
            a, b = e.verts
            u, v = [face.normal for face in e.link_faces]
            yield tuple(a.co), tuple(b.co), degrees(atan2(u.cross(v).length, u.dot(v)))

    metrics = check_edges((tuple(v.co) for v in mesh.verts), edges(), count)
    between, flank = [], []

    def probe(rho, height, angle):
        normal = Vector((cos(theta)*cos(angle), sin(theta)*cos(angle), sin(angle)))
        ref = Vector((rho*cos(theta), rho*sin(theta), 18+height))
        hit, pos, n, _ = obj.ray_cast(ref+2*normal, -normal)
        assert hit and n.dot(normal)>0.95
        return abs((pos-ref).dot(normal))

    for i in range(count):
        theta = tau*(i+0.5)/count
        c, r, limit = target(theta)
        for j in range(66):
            a = limit*(chord(j)+chord(j+1)-1)
            between.append(probe(c+r*cos(a), r*sin(a), a))
        # Halfway from the ideal contact to the uncut outside ring on
        # either support. These rays also exercise the reconstructed flanks.
        a = (limit+pi/4+0.28)/2
        for direction in (-1, 1):
            flank.append(probe(38+40*(cos(a)-cos(pi/4)),
                               direction*40*(sin(a)-sin(pi/4)), direction*a))
    print(path.name, len(mesh.faces), "triangles", count, "sections")
    mesh.free()
    metrics.update({"between mm": between, "flank mm": flank})
    peak = report(metrics)
    assert peak["between mm"] < 0.0017 and peak["flank mm"] < 0.0011
    return peak


if "--stl" in sys.argv:
    binary_check(Path(sys.argv[sys.argv.index("--stl")+1]))
    sys.exit(0)


args = sys.argv[sys.argv.index("--")+1:]
original = measure(Path(args[0]).resolve(strict=True)/"wheel.stl", 480)
assert original["flank deg"] < 1.8 and original["flank mm"] < 0.0009
if len(args) > 1:
    _, engine, folder = args
    folder = Path(folder).resolve()
    folder.mkdir()
    cli = Path(engine).resolve(strict=True)
    for n in (48, 192, 384):
        src = folder / f"wheel-{n}.ax"
        output = src.with_suffix(".stl")
        src.write_text(model(n), encoding="ascii")
        subprocess.run([cli, "export", src, "--out", output, "--json"],
                       capture_output=True, check=True, timeout=60)
        refined = measure(output, {48: 480, 192: 576, 384: 768}[n])
        assert refined["flank deg"] < 4
    assert refined["flank mm"] < original["flank mm"]
