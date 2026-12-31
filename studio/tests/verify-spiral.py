"""Measure the spiral-fin STL using its two analytic circular flank profiles."""
from collections import defaultdict
from math import asin, atan2, cos, degrees, dist, hypot, radians, sin, sqrt
from pathlib import Path
import json
import struct
import subprocess
import sys

if not __debug__:
    raise RuntimeError("These checks require Python assertions")


def cross(a, b):
    x, y, z = a
    u, v, w = b
    return y*w-z*v, z*u-x*w, x*v-y*u


def ideal(z, k, twist, middle):
    d = 40/sqrt(2)
    u = min(z,96-z)/48
    end = 2 if z<=48 else 3
    r = end+(middle-end)*u*u*(3-2*u)
    center = 18-d+sqrt((40-r)**2-d*d)
    angle = asin(d/(40-r))
    def fraction(v):
        return (v-0.875)/64.25 if 0<v<66 else v/66
    j = int(k)
    phi = (2*((1-k+j)*fraction(j)+(k-j)*fraction(j+1))-1)*angle
    x,y = center+r*cos(phi), r*sin(phi)
    c,s = cos(radians(twist)*z/96),sin(radians(twist)*z/96)
    return c*x-s*y, s*x+c*y, z


def check(path, twist=65, middle=6):
    data = path.read_bytes()
    count, = struct.unpack_from("<I", data, 80)
    assert len(data) == 84+50*count
    edges, rings = {}, defaultdict(set)
    for tri in struct.iter_unpack("<12fH", data[84:]):
        a, b, c = tri[3:6], tri[6:9], tri[9:12]
        normal = cross([x-y for x,y in zip(b,a)], [x-y for x,y in zip(c,a)])
        assert hypot(*normal) > 0
        for u,v in ((a,b), (b,c), (c,a)):
            assert (u,v) not in edges
            edges[u,v] = normal
            rings[u[2]].add(u)

    assert sum(map(len,rings.values()))-len(edges)//2+count == 2
    assert min(rings) == 0 and max(rings) == 96
    assert all(3*i in rings for i in range(33))
    errors, contacts, sections, rails = [], [], [], []
    between = []
    index = {}
    d = 40/sqrt(2)
    for i,(z,pts) in enumerate(sorted(rings.items())):
        theta = radians(twist)*z/96
        c,s = cos(theta),sin(theta)
        # Undo the twist in the STL coordinate system. Find the ridge
        # and both contacts by adjacency in transverse height.
        local = [(c*x+s*y, c*y-s*x, (x,y,z)) for x,y,_ in pts]
        local.sort(key=lambda p:p[1])
        j = min((j for j,p in enumerate(local) if p[0]>10), key=lambda j:abs(local[j][1]))
        assert j>=33 and len(local)>j+33
        for k,(_,_,p) in enumerate(local[j-33:j+34]):
            errors.append(dist(p,ideal(z,k,twist,middle)))
            index[p] = i,k
        for sign in [-1,1]:
            # Two original outer vertices at every input section.
            if z % 3 == 0:
                far = radians(45)+0.28
                expected = 18-d+40*cos(far),sign*(40*sin(far)-d)
                rails.append(min(dist(p[:2],expected) for p in local))

    for (a,b),normal in edges.items():
        other = edges[b,a]
        if a>=b or a not in index or b not in index:
            continue
        i,j = index[a]
        k,l = index[b]
        jump = degrees(atan2(hypot(*cross(normal,other)),sum(x*y for x,y in zip(normal,other))))
        if i == k and i not in (0,len(rings)-1):
            sections.append(jump)
        elif i!=k and j==l and j in (0,66):
            assert abs(i-k)==1
            contacts.append(jump)
        elif i!=k and j!=l:
            assert abs(i-k)==abs(j-l)==1
            # A diagonal midpoint belongs to the actual faceted surface.
            mid = tuple((u+v)*0.5 for u,v in zip(a,b))
            between.append(dist(mid,ideal(mid[2],(j+l)*0.5,twist,middle)))

    print(path.name, count, "triangles",len(rings),"sections")
    for name,values in [("vertex mm",errors), ("retained rail mm",rails),
                        ("contact deg",contacts), ("across section deg",sections),
                        ("diagonal midpoint mm",between)]:
        print(name,len(values),"max",round(max(values),7),
              "rms",round(sqrt(sum(x*x for x in values)/len(values)),7))
    assert len(contacts)==2*(len(rings)-1) and len(sections)==66*(len(rings)-2)
    assert len(rails)==66 and max(rails)<0.000003
    assert len(between)==66*(len(rings)-1)
    assert max(errors)<0.0001 and max(between)<0.0016
    assert max(contacts)<0.65 and max(sections)<0.40


def loft(twist, shift):
    """Move transverse samples without changing the intended circular flanks."""
    step = radians(twist)/32
    def mm(values):
        return ",".join(f"{v:.8f}mm" for v in values)
    data = []
    for i in range(33):
        c, s = cos(step*i), sin(step*i)
        points = []
        for j in range(-14,15):
            q = j + shift*sin(radians(180*j/14))*sin(1.73*i)
            t = radians(45)+0.02*abs(q)
            x = 18+40*(cos(t)-sqrt(0.5))
            y = (1 if q>0 else -1)*40*(sin(t)-sqrt(0.5))
            points.append((x,y))
        data.append(3*i)
        for x,y in [(0,points[0][1]), *points, (0,points[-1][1])]:
            data.extend((x*c-y*s, x*s+y*c))
    seed = mm([18,0,0,18*cos(step),3,-18*sin(step)])
    return (f"blank = loft(31, {mm(data)})\n"
            f"part = blend_path(blank, 2mm, 6mm, 3mm, {seed})\n")


def sweep(engine, folder):
    folder.mkdir()
    for twist in (0,15,35,65):
        for shift in (2,4,6):
            source = folder/f"wave-{twist}-{shift}.ax"
            output = source.with_suffix(".stl")
            source.write_text(loft(twist, shift), encoding="ascii")
            run = subprocess.run([engine, "export", source, "--out", output, "--json"],
                                 capture_output=True, text=True)
            report = json.loads(run.stdout)
            if shift == 6:
                # This deliberately reverses the profile near the rim.
                assert run.returncode and not output.exists(), report
                assert "cross or touch" in report["diagnostic"]["message"], report
            else:
                assert run.returncode == 0 and report["status"]=="passed_screen", report
                assert output.stat().st_size == 84+50*report["triangles"]
                if shift == 4:
                    check(output, twist)
    print("8 accepted, 4 crossing profiles rejected with no output")


if __name__=="__main__":
    if len(sys.argv)==4 and sys.argv[1]=="--sweep":
        sweep(sys.argv[2], Path(sys.argv[3]))
    elif len(sys.argv)==2:
        check(Path(sys.argv[1]))
    else:
        raise SystemExit("verify-spiral.py FILE.stl | --sweep AXIOM FRESH_DIRECTORY")
