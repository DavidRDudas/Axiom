# Axiom syntax, version 1

```
program   = statement (newline statement)* [newline]
statement = ["param"] name "=" expr | "emit" "(" name ("," name)* ")" | directive | assembly | placement
assembly  = "assembly" "(" name ("," name)* ")" newline statements "end" "(" ")"
placement = "place" "(" name "," name "," name "," expr "," expr "," expr ("," expr)* ")"
directive = ["soft" "(" expr ")"] call
expr      = sum ("|" call)*
sum       = product (("+" | "-") product)*
product   = unary (("*" | "/") unary)*
unary     = "-" unary | number [unit] | name | call | "(" expr ")"
call      = name "(" [expr ("," expr)*] ")"
```

A binding is immutable. Only earlier names are visible. One statement per line, with continuation inside parentheses or before a pipe. A hash starts a line comment. Explicit emit selects output parts, otherwise unconsumed meshes are shown in declaration order. Parameters are numeric. A pipe inserts its left side as the first argument. Lengths use m, cm or mm and angles use deg or rad. Unadorned numbers in length or rotation slots mean metres or degrees. Arithmetic retains dimensions. No file access, host evaluation, loops or recursive template expansion. Use `axiom spec` for the operation list.

## Variable blends along curves

`blend_path(mesh, start, mid, end, ax, ay, az, bx, by, bz)` selects the directed mesh edge A → B. Supply adjacent vertex positions in model coordinates. The operation follows the same sharp crease in both directions. The order of A and B determines which end gets the start radius. On a closed path A is the seam and the first and last radii must match.

```text
stock = cylinder(30mm,36mm,64)
part = blend_path(stock, 2mm,5mm,2mm, 30mm,18mm,0mm, 29.8555418mm,18mm,-2.94051421mm)
```

The middle station is at half the sum of the segment lengths. Radius varies by cubic smoothstep on each half. Each radius must lie between 0.01 and 10,000 mm. On the [swept rail](../examples/swept-rail.ax) the crease bends out of plane. See [the selection limits](../studio/README.md#preview-limits). A missing segment, ambiguous continuation, folding strip or incompatible seam returns an `OPERATION` diagnostic.

The [Contour wheel](../examples/contour-wheel.ax) uses the same operation to cross several curved strips. If the original trim would fold a strip, the kernel looks for compatible rows on both sides and fits a circle to each pair of section profiles. A plane may replace one curved side. The circle needs room on both profiles at every station. On the wheel a 6 mm middle radius fits and 10 mm runs past the support. Reduce the radius or widen the support if the diagnostic reports a failing section. [Measured continuity](../BENCHMARKS.md#contour-wheel) depends on tessellation.

The [Spiral fin](../examples/spiral-fin.ax) uses the same call on a 65° twisted loft. If the curved rows cannot be followed, the kernel can recover a series of transverse profiles directly from the triangles. Each profile must reach the outside boundary of its flank in order. The fit preserves the boundary and can move the intervening surface. Holes, multiple materials within a flank and ambiguous or reversing cuts can prevent recovery. See [the sampled errors](../BENCHMARKS.md#spiral-fin).

## Variable rim blends

`blend_rim(mesh, count, start, mid, end, junction, foot, x0, y0, z0, ...)` rounds an outer cap and its perpendicular walls. Supply the complete outer cap as 3 to 32 XYZ points, counterclockwise as seen from outside. Omit the repeated closing point. The first `count` consecutive edges are active, starting at the first point. Choose at least two. Lengths share the coordinates of the input mesh. The operation derives the cap normal and follows each shared upright to the first break in the wall pair. A rounded foot needs a common planar support parallel to the cap. See [the shelf and side opening example](../examples/window-housing.ax).

```text
stock = extrude(20mm, -56mm,-29mm, 56mm,-29mm, 56mm,29mm, -56mm,29mm)
part = blend_rim(stock, 2, 2mm,6mm,3mm, 10mm,4mm,
    -56mm,20mm,29mm, 56mm,20mm,29mm, 56mm,20mm,-29mm, -56mm,20mm,-29mm)
```

The first two fillets share a 6 mm radius. The upright between them changes from 10 mm at the junction to 4 mm at the foot. For miters, set both upright radii to zero. A full loop needs matching start and end radii. See [the Studio guide](../studio/README.md#branches-and-inside-turns) for spacing, stock and branch restrictions. Input and output geometry are tessellated.

## Fields and parametric solids

```text
param tol = 1mm
ring = sdf_torus(40mm,12mm)
block = sdf_rounded_box(50mm,18mm,30mm,6mm) | translate(30mm,0,0)
body = smooth_union(ring,block,6mm)
part = to_mesh(body,tol)
emit(part)
```

Use `axiom spec` for [signatures](../crates/axiom-language/spec.txt). A field is an intermediate value. Only a mesh can be emitted, attached, rendered or exported. Fields accept XYZ rotation, translation and positive uniform scale. All box dimensions are outer lengths. Y is the cylinder, cone and torus axis. The plane evaluates dot(unit normal, point) minus offset. `field_value` returns a length at a point. Only the `signed_distance` metric gives Euclidean distance. Zero blend width selects a sharp field operation. The mesh boolean functions always expect meshes.

`to_field` indexes a closed, screened mesh. `to_mesh` creates a fresh mesh, so assign its material after conversion. Each tolerance is a positive length in the current coordinates. CLI JSON and MCP scene summaries list conversions by binding in evaluation order within each binding. Check `bound_scope` and `bound_m` for each operation. For instance, scaling the output by two also doubles a local positional error. A graph can contain up to 64 conversions. The algorithm notes explain sampling limits.

For revolutions, give a counterclockwise (radius,Y) path. The closing line joins the endpoints. Only paired start and end poles can have zero radius. `bezier_lathe` takes 3n+1 controls. `catmull_lathe` interpolates the listed points and may overshoot. `bspline_lathe` uses open uniform knots. `nurbs_lathe` takes a degree, a count n, n triples of radius, height and unitless positive weight, then n+degree+1 nondecreasing knots with degree+1 copies at each end. Interior knot multiplicity is at most the degree. For a bicubic panel, provide four rows of four positive control heights. X increases within rows, Z decreases between rows, and the bottom lies at Y=0.

See [Halo](../examples/halo.ax) for a twisted blend and Bézier lathes, [Rill](../examples/rill.ax) for a panel converted to a field and back and [Kiln](../examples/kiln.ax) for all three spline forms.

## Assemblies

```
param height = 700mm
top = beveled_box(1.4m,45mm,800mm,8mm) | material(1)
post = cylinder(42mm,height,32)
leg = instance(post) | material(2)
group(desk,root,0,0,0)
part(top,tabletop,desk)
part(leg,support,desk)
tag(leg,front)
anchor(top,corner,-605mm,-22.5mm,305mm)
pin(top,0,height+22.5mm,0)
mate(leg,top,top,corner)
ground(leg)
```

The sample focuses on a single connection. The [complete table](../examples/table.ax) has four legs. Use `axiom spec constraints` for [directive signatures](../crates/axiom-language/constraints.txt). Arguments in name positions are identifiers. Length, offset and weight slots accept numeric expressions using earlier bindings. Declare a group before tagging it. The name `root` is reserved for the implicit world. Parts in directives must be outputs. The binding name identifies the entity across edits.

Bounds are axis-aligned after the geometry operations in the binding. The center and six face-center anchors use those bounds. A point on a bounding box can lie off the mesh. A custom anchor is local to the evaluated mesh, and origin is (0,0,0). Group positions and orientations compose up the tree. Pin specifies local translation from the parent. Ground, mates, alignment, distances, midpoint and ordered gaps use world coordinates. For a mate with offset, the first point equals the second point plus that offset rotated by the second frame. A positive X gap requires the second part to sit to the right of the first.

Rules are hard by default. `soft(3) pin(top,0,720mm,0)` requests a weighted target. Only affine equalities can be soft. The solver checks hard residuals in metres. Zero free coordinates means the local hard equalities specify all translations. Bounds, collision reports and soft preferences are excluded from this count. See the solver contract.

## Editing

`--set width=2m` replaces a parameter for one invocation. Repeat the flag for a batch. Supply literal values of the declared dimension and use each name once. Overrides can target derived parameters. An active override masks the result of that parameter's expression. The expression is still evaluated for type checking.

```rust
let mut session = axiom_language::Session::new(source)?;
let edit = session.edit(&[("width", "2m"), ("depth", "900mm")])?;
assert_eq!(edit.scene.select("leg", Some("front")).count(), 2);
assert!(session.edit(&[("width", "200mm")]).is_err());
assert_eq!(session.revision(), 1);
assert!(session.undo());
assert!(session.redo());
```

Use the table program for this example. A rejected batch leaves the overrides, validation cache, solved coordinates and history intact. CLI invocations always start from the file. Session history is in memory. The [integration tests](../crates/axiom-language/tests/semantic.rs) exercise both paths.

## Reusable assemblies

```
param reach = 240mm
assembly(link,span,bend)
base = box(40mm)
arm = beveled_box(18mm,span,14mm,2mm)
part(arm,lever,root)
orient(base,0,0,0)
pin(base,0,0,0)
hinge(arm,bottom,base,top,z,bend)
end()
place(link,left,root,-200mm,0,0,reach,30deg)
place(link,right,root,200mm,0,0,reach,-45deg)
clearance(left__arm,right__arm,10mm)
```

Declare a template before using it. Each placement takes its template, instance name, parent, local translation and all numeric arguments in order. Inside the body `root` refers to the instance group. Each local binding and subgroup becomes `instance__name`. For example, `--set reach=260mm` updates both links and `--set right__span=220mm` overrides just one. Nested placements use the same convention at each level. A body can refer to earlier outer bindings. Defining templates inside templates and recursive expansion are rejected. Select explicit outputs at program scope. Use unique IDs across expanded names. The expanded instruction limit is 65,536. A qualified name can use at most 256 bytes.

`orient` locks a frame in its parent. `hinge` sets a relative rotation around the second frame's chosen axis and coincides the two anchor points. Axis constraints include `parallel`, `perpendicular`, `angle` and `concentric`. Angles accept deg, rad and bare degrees. An unpinned pair can share a rotation. Lock the base when a joint should move only one side. A free axial spin can be physically meaningful. The numeric report separates `rotation` in radians and `solver` in metres.

`clearance(a,b,length)` requires separated solids and actual nearest-surface checks, including after a GLB export conversion. It can move available coordinates or reject a conflicting batch. An ordinary contact report only measures parts. See [rule signatures](../crates/axiom-language/constraints.txt) and the [lamp pair](../examples/atelier.ax).

## Finishes and images

Declare `finish(3,0.018,0.172,0.177,0.27,0.24)` once at program scope and use `material(3)` in a pipe. The arguments are a slot, linear RGB channels, roughness, metallic fraction and optional emission multiplier. RGB, roughness and metallic are in [0,1]. Emission is in [0,10000]. The palette is shared across the program. Changing a finish updates the palette independently of mesh generation.

Use `glass(1,1.51,0.17,0.79,0.83,14mm)` for a separate smooth dielectric slot. The three linear channels give transmittance after 14 mm of travel. Omitting all four optional arguments gives colorless glass. Refractive index must be 1 to 4 and each channel must lie in (0,1].

For a pattern, first declare an opaque, nonemissive finish. Add one of `wood`, `marble`, `stone` or `checker` with a shared slot, positive scale and second linear color. For example, `wood(3,12mm,0.37,0.136,0.042)`. The scale and glass distance range from 1e−8 to 1e8 metres. Patterns use world coordinates. Moving a part changes where it samples the field. See [Tide](../examples/tide.ax).

Use `axiom spec render` for the camera, sampling, view, filtering and pass options. See the rendering contract for output encodings.

## World grids and animation

`height_grid(nx,nz,pitch,wallSlot,heights...,topSlots...)` spans X and Z from zero in increasing order. Supply (nx + 1)(nz + 1) positive vertex heights then nx × nz integer top material IDs. X varies first in each row. Both triangles share a material and split on the minimum-to-maximum diagonal. Walls and the base at Y = 0 use wallSlot. The kernel accepts 1–480 cells on either axis. Source token, byte and geometry budgets still apply.

The world compiler writes plain .ax programs. Motion tracks live in a separate JSON file and bind to solved names during game export.

## Offset slider expressions

```text
param drive = 115deg
armAngle = fourbar_rocker(160mm,42mm,144mm,90mm,drive,1)
reachAngle = slider_rod(90mm,158mm,55mm,armAngle,1)
slide = slider_position(90mm,158mm,55mm,armAngle,1)
```

The first two arguments are positive lengths measured between joint centres. With the crank pivot at the origin, the third argument gives the signed Y coordinate of the horizontal guide. The fourth is the absolute crank angle. The last selects the pin to the right (+1) or left (−1) of the crank tip. The results are the absolute rod angle and pin X coordinate. A tangency, unreachable pose, invalid unit or ambiguous branch fails evaluation. [Press](../examples/press.ax) uses the rocker angle as its second drive. Its [motion file](../examples/press.json) infers the branch from rest and reports travel relative to rest.

## Planar four-bar expressions

```text
param drive = 115deg
param branch = 1
barAngle = fourbar_coupler(160mm,42mm,144mm,90mm,drive,branch)
armAngle = fourbar_rocker(160mm,42mm,144mm,90mm,drive,branch)
```

Arguments are the ground, crank, connecting rod and output arm pivot distances, the drive angle and a scalar branch. Both results are angles measured from the ground direction. Positive rotation is counterclockwise in the XY plane. Branch 1 puts the moving output joint to the left of the directed line from crank tip to output base. Branch −1 puts it to the right. To drive a hinge relative to the crank, use `barAngle-drive`. For the other connection use `barAngle-armAngle`. See [Rocker](../examples/rocker.ax).

The branch cannot change implicitly. A failed batch leaves the preceding solution intact. Codes include `LINKAGE_BRANCH` for an invalid selector, `LINKAGE_INVALID` for invalid lengths, `LINKAGE_UNREACHABLE` for an impossible pose, `LINKAGE_SINGULAR` for an indistinguishable branch, and `LINKAGE_PRECISION` when closure cannot be established at the working precision. Incompatible units and arity return `TYPE`. A later solid-clearance failure can still produce `CONFLICT`.
