# Axiom Studio

Windows x64 · v0.3.0 · MIT

The MSI upgrades Axiom Studio v0.2.0 in place. Axiom Studio Preview installs separately. Close Studio before upgrading and keep a backup of your projects outside the installation folder. To [report a problem](https://github.com/DavidRDudas/Axiom/issues/new), include the version, the steps you took, the expected result and what happened. Share only project data you can make public.

Run the MSI to install **Axiom Studio** for your Windows account. Launch it from Start and remove it through Installed apps. Save projects outside the installation folder. For portable use, extract the entire ZIP and open **Axiom Studio.exe**. Keep the application, axiom.exe and Examples together. Both builds are unsigned and use .NET Framework 4.8.

## From sketch to STL

Choose **Example library → Mounting plate** to open the [finished example](../examples/plate-sketch.ax). To build it yourself, start with **New → Sketch**.

1. Select **Rectangle**. Drag opposite corners or use the fields to make an 86 × 52 mm plate at U = 0 and V = 0. Set **Height** to 8 and **Min. margin** to 5. Choose **Extrude**.
2. With **Faces** active, click the top surface. Choose **Sketch cut on face**, set **Center U** to −40, **Center V** to 0, **Diameter** to 10 and **Depth** to 0. The dashed outline shows the proposed 100 mm width. Choose **Apply repair**, then **Apply cut**. Undo reverses both changes together.
3. Choose **Add top cut** and repeat at U = 40, V = 0. Add a final rectangular cut at the origin with width 38, length 24 and depth 3. The pocket leaves a 5 mm floor.
4. Click **01 Extrude** in **Feature history** to change the height and rebuild all cuts. Select any cut to edit or remove it. **Save** preserves the ordered features in an editable `.ax` program. A hand-edited program that no longer matches the history opens as ordinary source.
5. Choose **Export → 3D print**. Set your slicer to millimetres and check the dimensions and orientation. Binary STL stores triangles with Z up. It carries no standard units, material or editable history. Preview the sliced layers before printing.

In the base sketch, U follows X and V follows −Z. The extrusion grows along Y. Scroll to zoom, use **Fit** to reframe and choose a grid step for snapping. For a circle, drag from center to rim. For a polygon, click corners in order and drag dots to adjust them. The last segment closes automatically. Use the corner list for precise coordinates.

## Side faces and stacked extrusions

Open **Example library → Mounting block**. The [seven-feature example](../examples/mounting-block.ax) includes a rounded base, stacked pads, a concentric bore, a front flange with a rounded slot, and a blind side port. Pick a numbered feature on the left to edit it. Increase **01 Extrude → Height** from 24 to 28 mm. The top reaches 43 mm and the centered front slot moves from 12 to 14 mm above the bottom. Undo restores the previous shape.

To add a feature yourself, start with **New → Sketch**, make a rectangle 96 × 56 mm and set **Height** to 24. Click **Extrude**.

1. Turn on **Faces** and select a flat side of the base. Choose **Extrude on face**. You can also choose a plane or an earlier pad from **Support** inside the dialog.
2. Choose **Rectangle**, set width to 24, length to 14 and height to 6 mm. Under **Constraints**, choose **Center both**. Open **Edges**, choose **Fillet** for **Corners** with a 3 mm radius and **Chamfer** for **Outer rim** with a 1 mm setback. Choose **Apply pad**.
3. Pick the new pad's flat end. Choose **Sketch cut on face**, select a circle of diameter 4 mm, center it on both axes and set depth to zero. The hole goes through the pad and the base. For a pocket enter a positive depth measured from the selected face. **Entry rim** expands the mouth of a cut. Check the proposed clearance and choose **Apply cut**.
4. Select the pad in the history to edit its height or finish. To remove it, remove or reattach any children first. A rejected rebuild leaves the last applied model intact.

The base and its underside use the same top-view coordinates. On front, back, right and left faces, U follows X, −X, −Z and Z respectively. Side V is the height above the bottom. The top-left label shows the active axes. **Support** changes the attachment and recenters the profile unless a polygon has fixed points. Center constraints track the midpoint of the support bounds, rounded to 0.001 mm. **Sides → Equal** makes rectangle length follow width.

For a polygon choose a point and set **Next edge** to **Horizontal** or **Vertical**. This also works on the closing segment. **Point → Fixed** pins the point. Moving another point updates all linked coordinates. Incompatible fixed points block the new relation. **Corners** can finish all corners or one numbered corner. The original dots remain visible for editing. Fillets use circular arcs with 12 segments per quarter turn. Chamfer size is measured along the adjacent edges.

A project supports one base, up to 32 more operations and up to 64 control points per polygon. Circles use 96 segments. The minimum margin checks footprints on shared supports and conservative bounds across the standard planes. Automatic resizing applies to plain rectangular and round stock. Check wall thickness, strength, tolerances, slicer settings and print supports separately.

## Angled faces and edge selection

Open **Example library → Angled bracket**. The [example](../examples/angled-bracket.ax) has a 70° side wall, a raised boss with an 11 mm blind bore and a 3 mm edge fillet.

1. Select **01 Extrude → Constraints**. Scroll to **Signed angle**, change 70 to 60, click **Set**, then **Extrude**. The pad and pocket turn with the wall. Try a base height of 26 mm. The pad center rises to 13 mm and the finished edge follows the top face. Undo to step back.
2. Enable **Faces** and click the flat wall near a boundary. The face turns orange. The cyan line shows the current edge. Pick another using **Edge** in Properties. A circular loop on a flat face has its own rim or root entry.
3. Choose **Fillet or chamfer edge**. Enter a radius for a fillet or a setback along both surfaces for a chamfer. **Apply finish** rebuilds the part. Choose its numbered history entry to adjust the size, switch treatment or remove it.
4. To draw on a face, click the desired starting point and choose **Extrude on face** or **Sketch cut on face**. A picked plane uses the center of its projected bounds as the origin. U is horizontal and V points up the plane. The display includes existing openings. Use positive cut depth for a pocket or zero for a through cut.

You can start from an ordinary Axiom program with one named closed solid. Keep the original source in the project. Undoing the first attachment or removing the last one restores it. Studio reserves the names beginning with `studioTool`, `studioStep` and `studioResult` in this workflow. Mechanical playback and multi-part scenes support inspection only.

## Geometric sketch relations

Draw a polygon and select a numbered point. Under **Constraints**, pick a relation and reference, then click **Add relation**. A line starts at the selected point. Its default end is the next point, including the closing edge. Use **First end** and **Other end** to specify diagonals. For a point relation you can also reference the origin.

- **Distance**, **U offset** and **V offset** act from the selected point to the reference. Position a point on the origin with **Coincident**. **Mirror about U axis** pairs points with equal U and opposite V.
- **Parallel**, **Perpendicular**, **Equal length** and **Signed angle** relate two lines. A positive angle turns counterclockwise from the first directed line to the second.
- **Point on line** and **Midpoint** place a point relative to a line. **Tangent to circle** treats the selected point as the center of a construction circle. Enter its radius and specify the tangent line. Construction geometry stays in the sketch.

Click **Set** beside a driving value to solve again. Use **×** to remove a relation. Remove the advanced relations before changing the point count. A closed profile still needs distinct corners and may not cross itself. The degrees of freedom estimate describes small motions near the current solution. A zero count can occur at a singular configuration. A failed numerical solve can mean conflicting inputs or poor starting geometry.

## Arcs and splines

Open **Example library → Flow plate**. In **02 Through → Fit profile**, select knot 1. Drag either square gold handle to reshape its cubic span. Pick knot 2 to change the right arc. Set **Arc rise** to −9 mm to extend its midpoint 2 mm to the right. Choose **Apply cut**. The [plate](../examples/flow-plate.ax) also has two chamfered holes and a connected outer fillet.

To draw a new contour choose **Sketch → Polygon** and click the knots in order. Select a knot and set **Segment** to **Line**, **Arc** or **Cubic spline**. The segment ends at the next knot, including the closing segment back to the first point. A two-knot contour can close with a curve.

- **Arc rise** is the signed distance from the chord midpoint to the arc midpoint. Positive values bend left when looking from the start to the end along the chord. A rise larger than half the chord draws a major arc.
- A cubic uses two handles. **Start ΔU** and **Start ΔV** are measured from the first knot. **End ΔU** and **End ΔV** are measured from the next. **Match previous tangent** reflects the preceding cubic handle across the shared knot. This is a one-time edit.
- Alignment, distance and angle rules act on the knots and their connecting chords. The handles stay editable separately. Use **Sharp** profile corners for mixed spans. You can finish the edges of the resulting solid.
- To insert another knot at the end, first make the closing segment a line. Removing a knot also removes the two spans meeting there. Use **Fit profile** to zoom to the contour or **Fit** to include the support.

## Connected and variable fillets

In **Flow plate**, select **05 Fillet × 4** to edit the 6 mm top radius and 11 mm upright radius. For a new part, try a rectangular extrusion 100 × 60 × 16 mm. Enable **Faces**, pick the top near the desired starting edge and click **Fillet or chamfer edge**.

1. Choose a run under **Apply to**. The count includes the starting edge. The cyan lines show the selected run. **Entire rim** closes the last junction too.
2. Set **Size** to 5 mm. A **Junction radius** of zero makes the two trimmed surfaces meet at a miter. Enter 9 mm to round the vertical corners on this part. At each outside turn use a junction radius at least 1% larger than the local edge radius. Connected chamfers use miters.
3. Choose **Apply finish**. The entire run becomes one history entry. A single undo restores every edge.

For changing radii, open **Example library → Variable fillet** and select **02 Variable fillet**. The [example](../examples/variable-fillet.ax) uses 2, 6 and 3 mm. On a new straight edge choose **Single edge → Fillet → Variable**. **Size** sets the start radius. Set **Midpoint radius** and **End radius** independently. The endpoint coordinates identify the direction. The radius eases between stations and stays positive.

## Branches and inside turns

Open **Example library → Elbow plate**. Select **05 Blend × 6**. Change **Foot radius** from 4 to 7 mm, then choose **Apply finish**. Orbit the plate to see how the six upright edges change while the 10 mm junctions stay put. One undo restores the previous feature. The [elbow](../examples/elbow-plate.ax) has three bores and one inside turn. Rounding the upright at that turn adds material in the notch.

For an open run, select **04 Blend × 2** in [Branch plate](../examples/branch-plate.ax). To build your own, start with a rectangular extrusion 112 × 58 × 20 mm. Enable **Faces**, pick the top near the first edge and open **Fillet or chamfer edge**.

1. Select **Fillet**, **Next 2 edges**, then **Variable**. Cyan marks the run. Set **Size** to 2, **Midpoint radius** to 6 and **End radius** to 3 mm. The shared corner gets the 6 mm radius.
2. Leave **Junction radius** at zero for a miter. For a three-way transition enter 10 mm. The gold dashed lines identify the uprights. Enter **Foot radius** of 4 mm to narrow the round toward the opposite cap. Leaving the field blank keeps each upright at the junction radius.
3. Choose **Apply finish**. To make a closed run instead, select **Entire rim**. Its end radius follows **Size** so the seam closes. Branch settings apply to every shared corner in the run.

The midpoint is halfway by **edge count**. For an odd count it sits halfway along the middle side. Vertex radii follow the two linear ramps between the three settings. Between consecutive stations the radius eases in and out, reaching zero slope at each junction. The upright changes from foot to junction below the rim. On outside turns its junction radius must exceed the local rim radius by at least 1%. Reduce the radii if the finish reaches another edge or an opening. A failed rebuild preserves the prior solid.

## Following a curve

Open **Example library → Swept rail**. Select **02 Curve fillet** in history. Change **Midpoint radius** from 7 to 4 mm and choose **Apply finish**. The [rail](../examples/swept-rail.ax) changes direction in all three dimensions. Its end radii stay at 2 and 3 mm. Undo restores the original middle section.

1. To start a new fillet, enable **Faces** and pick a facet next to the crease. Choose the boundary in **Edge** and open **Fillet or chamfer edge**.
2. Select **Fillet** and set **Apply to** to **Follow curve**. Check the cyan path and its labels. This choice appears when Studio can trace a continuous crease.
3. Choose **Variable** under **Radius**. **Size** controls Start, **Midpoint radius** applies halfway along the measured path and **End radius** controls the other end. The [curved flange](../examples/curved-flange.ax) closes into a loop. Its two ends share the radius at Seam.
4. Apply the finish and inspect both sides. If the surface would fold or the path forks, choose a smaller radius or a different crease. An inside root adds material.

## Fillets across curved supports

Open **Example library → Contour wheel → 02 Curve fillet**. The [wheel](../examples/contour-wheel.ax) has two curved sides meeting at a sharp rim. The radius grows from 2 mm at the seam to 6 mm halfway around, crossing several rows of the original mesh on each side.

Change **Midpoint radius** to 4 mm and choose **Apply finish**. Both contacts move toward the rim. Undo restores the original wheel. Try 10 mm to see the limit on this part. The contacts would run past the available supports, so Studio keeps the previous solid.

Use **Follow curve** as usual. When the first strip is too narrow, the engine looks for matching rows of triangles along the entire crease. It fits a circle against the two local profiles and reconnects the surface to the untouched mesh. A runout error identifies the section where the fit failed. Try a smaller radius or extend the support. Inspect the neighboring surfaces and the sliced layers.

## Spiral fin

Open **Example library → Spiral fin → 02 Curve fillet**. The [fin](../examples/spiral-fin.ax) twists 65° over 96 mm. The two curved sides have unevenly spaced triangles. Follow the highlighted edge from its 2 mm start through the 6 mm midpoint to its 3 mm end.

1. Change **Midpoint radius** to **4** and choose **Apply finish**. Orbit the part to see how the narrow crest changes while both end radii stay fixed.
2. Reopen the finish and try **10**. The fillet needs more room than the flanks provide. The 4 mm edit stays in place. Undo restores 6 mm and redo returns to 4 mm.
3. Save a copy of the project to keep the editable feature. Export **3D print** to inspect a millimetre STL in your slicer. PrusaSlicer flagged low bed adhesion for this fin in its upright orientation. Review placement and brim settings before printing.

For irregular triangle patterns, **Follow curve** traces sections through the faces on each side. Each section must reach a single outer boundary in order. The rebuilt flanks can move inside those boundaries. Inspect the whole edited region.

## Shelves and side openings

Open **Example library → Window housing → 02 Blend × 4**. Set **Foot radius** to 6 mm and apply. Look underneath the projecting corner. The short upright ends on the roof of the side opening, 9.5 mm below the top. The other three reach the shelf 21.5 mm below the top. The tunnel through the [housing](../examples/window-housing.ax) stays open. The sharp corner below the side opening is a separate edge.

For a new feature, pick the top face and choose a connected **Variable** fillet with a positive **Junction radius**. The dashed gold lines estimate the uprights during selection. Each branch tapers to its foot over the available height. Both walls need space for the foot on the same flat surface. If the foot would cross the next boundary, reduce it or move the opening.

## Diagnose a sketch

In **Flow plate → 02 Through**, select knot 1 and choose **Constraints**. Add a **Distance** to point 2 with target 41 mm. Studio identifies the conflicting 32 mm rule and preserves the applied sketch. To change an existing dimension, change its value beside its R number and choose **Set**.

A locally redundant rule adds no independent constraint at this solution. A partly redundant rule adds fewer independent equations than it supplies. Both may remain applied. Use **×** to remove a rule. For an unsuccessful numerical solve Studio retries the system with individual rules omitted. A suggested omission means the remaining equations solved from those starting points. Studio leaves the decision to remove a rule to you. An unresolved result can also mean poor starting geometry.

## Preview limits

Picked faces must be planar, with at most 4,096 boundary segments. A curved surface consists of individual facets. A single edge finish supports a straight boundary or a regular circular loop meeting a cylinder or cone. Connected runs use up to 32 sides on one outer cap. Connected rim fillets need perpendicular planar walls. Openings can interrupt a wall if the finish clears them. Each rounded upright must reach a flat face parallel to the cap. Affected planar patches each need one material. The older constant convex tool still uses its original cutting mask.

**Follow curve** needs a sharp crease with a single continuation and consistent inside or outside sense. Adjacent normals must differ by more than 25°, and turns along the path can be at most 38° per segment. Open ends require transverse planar faces. The engine allows 2,048 crease vertices and 4,096 section intervals. The single strip uses 24 chords per arc. Wider fillets use 66 chords with shorter steps near each contact and a limit of 250,000 new vertices. The engine can follow up to 32 aligned rows per side or trace sections through irregular triangles. Twisted sections need a consistent order, enough support for the radius and one material per flank. Holes in a rebuilt flank, forks on the crease and smooth surfaces without a crease remain unsupported. Adjacent triangles share positions, but their normals can differ.

The editor samples arcs and cubic spans into at most 512 contour points. Its 0.025 mm chord tolerance applies to individual sketch spans. A single variable fillet uses 17 to 257 loft sections. Connected blends use up to 128 intervals per radius span. Both bound interpolation of the radius function to 0.005 mm. Angular tessellation, Boolean operations and file conversion introduce additional error. These settings do not specify a manufacturing tolerance. Inspect internal obstructions, the ends of blends and the sliced part.

Stable polygon walls and pad ends can follow edits. Rebuilds can reject a changed attachment when its reference no longer matches. Keep a copy before rewriting generated source outside Studio.

## First project

Studio opens the [bearing mount](../examples/mount.ax) unless you open a file. Choose **First project** to restart, or **Exit guide** to keep editing the current part without instructions.

1. Click the **Bolt Spacing** dimension over the mount. Enter **80** and press Enter. Both holes move 4 mm outwards. **Set to 80 mm** makes the same edit.
2. Click **Cut bore**. One cylinder cuts through both the collar and the base. Try changing **Bore Radius** to **11** and undoing the edit.
3. Choose **Check model**. The base should have three holes and the bushing one. Both meshes should be closed and the bushing should touch the base. This checks geometry only.
4. Choose **Save project** for an editable .ax file. **Export** writes a GLB or OBJ for another tool.

If **Check dimensions** appears, choose **Edit dimensions**. Studio selects a field to repair. Try a 12 mm bore radius and 24 mm boss radius. Press Enter and repeat the contact check. **First project** always starts with the built-in template, even if you edited the copy in Examples.

Drag a parameter label horizontally or use ↑ and ↓ inside its field. Hold Shift for ten times the step or Ctrl for one tenth. After a short pause the engine rebuilds a temporary preview. **Enter** applies one undoable edit. **Esc** restores the previous geometry. Saving and exporting require applied changes. During playback, apply changes to rebuild the rest pose.

**New** starts a blank document. **Example library** includes the [carriage exercise](#try-the-original-simulation). **Engineering** contains the shaft, assembly, rotor and manufacturing tools. Press **F1** for controls.

The mechanical and manufacturing panels are experiments. Preserve your original source and independently verify any physical design. The [notices](../THIRD_PARTY.md) identify third-party material.

## Make a part

1. Click **New → Box**, then **Cylinder**. Select the cylinder. Set **X** to 0, **Radius** to 12 and **Height** to 90. Click **Apply changes**.
2. Click **Combine**. Choose **solid1** as the base, **Subtract**, then **solid2** as the tool. Apply the operation. Select the result to change the original dimensions. The source retains both input solids.
3. Choose **Inspect → Check contacts**. A through-hole in this box gives genus 1. Part measurements and contacts use the solved rest model. Overlaps count in summed volumes.
4. **Save** keeps an editable Axiom .ax program. **Export** writes a GLB or OBJ of the current pose. Choose fresh output names. Eye icons hide parts only in the working view.

Studio-generated parts have axis handles. Drag a letter to move a part and hold Shift to snap to 5 mm. Use Properties to set exact coordinates, rotations, sizes or material colors. Press Enter or Apply changes to rebuild. Rejected edits keep the previous geometry. Shared finishes update every part using that slot.

## Controls

| Action | Control |
| --- | --- |
| Orbit, pan, zoom | Drag, right drag, wheel |
| Light or dark viewport | Sun button |
| Duplicate or delete a selected Studio solid | Ctrl+D or Delete outside text fields |
| Step a property, apply, discard | ↑ or ↓, Enter, Esc |
| Reset camera, fit, toggle grid | R, F, G |
| Clear selection, cancel a drag | Esc |
| Undo or redo an applied edit | Ctrl+Z or Ctrl+Y |
| New, open, save, save as | Ctrl+N, Ctrl+O, Ctrl+S, Ctrl+Shift+S |
| Pause or resume playback | Space |
| Close playback and restore rest pose | Cube button next to the timeline |
| Show help | F1 |

## Try the original simulation

1. Open **Example library → Linear carriage**. Choose **Simulate → Run simulation**. The orange carriage slides along the rails and rebounds at the gold stop. The default run has five impacts including the two ends of travel. The first happens at about 0.295 seconds.
2. Press **Space** to pause. Drag the time slider. Choose **Render → Render image** to trace this pose, then **Save PNG** to keep it. Rendering uses the selected camera angles and fits the entire model independently of pan and zoom.
3. Return to **Model**, select **All parts**, set **Lift** to **95** mm and click **Apply changes**. Run the simulation again. The gold stop now clears the carriage. The joint limits still constrain travel.
4. Choose **Example library** at the lower left for a clock, two moving linkages, lamps, furniture and other starting models. For the rocker and press choose **Simulate → Play linkage in GPU viewer**.

## Scope

- Use **Source** for expressions, assemblies and programs with an explicit emit list. Native models are .ax files. GLB, OBJ and STL are export formats. Opening a model from the library creates an untitled copy. Opening an existing file and saving updates it. Use Save as to keep the original.
- The working view uses the evaluated triangle mesh, flat shading, the dominant material per part, selection tint and a visual ground cue. The separate GPU viewer provides additional modes. Final PNGs use Axiom's CPU renderer with the model's finishes. Save a rendered image before closing its preview.
- Simulation computes fixed-step world sliders and hinges. Sliders only test named obstacles and limits. A hinge uses the pivot part's bounds center. Velocities use m/s or degrees/s. Press Run after editing settings. The applied plan is saved in an Axiom comment. Re-run to regenerate playback after reopening. Use Motion options to load a JSON plan, play native clips or save the baked motion and report.
- Models are limited to 1 MiB, 350,000 viewport triangles and 1,500 parts. Diagnostics and contact checks are engineering aids. Verify fit, loads and safety independently before fabrication. This local Windows build is unsigned.

## Resonance interference

Open **Axiom Studio.exe → Rotor design → Bedding-in / Overhung disk → Inspect whirl modes → Run-up → Two disks → Measured trials → Bearing conditions → Across speeds**. Choose **TAMU / resonance interference**.

Enter the mass per end in grams. Try 0.032 for an interpolation and 0.040 for an extrapolation, then press **Predict**. The gold regions cover speeds within 1% of each predicted maximum. A wide region means several speeds give almost the same displacement. A clipped region or competing maxima leave the peak unresolved. The widths describe the fitted curve. They carry no statistical confidence level. The two modes combine as vectors. Absolute phase is unavailable for this published curve. Save the report for the signed interference term, the fitted modes and shift ranges relative to 0.030 g.

## Split resonances

In the same window, choose **TAMU / split resonances** to compare the earlier power-addition model.

Enter **0.032 g** on the first end. The other end follows at the opposing angle. Click **Predict** to see both peaks. Then try **0.040 g**. The orange markers show computed maxima. A label warns about extrapolation beyond the calibration range of 0.030–0.034 g per end. **Save report** includes the 401 predicted amplitudes and both calibration curves. The plot is the baseline-subtracted vertical response at the left bearing. It contains no measured phase.

The example uses digitized test markers from [Luis San Andrés and Keun Ryu, 2006, Figure 31](https://rotorlab.tamu.edu/TRIBGROUP/TRC%2002-12%20reports/2006%20Ryu-San%20Andres-Test%20Results%20for%20Load%20on%20Pad%20and%20Load%20Between%20Pad%20Hybrid%20Flexure%20Pivot%20Tilting%20Pad%20Gas%20Bearings.pdf#page=39). Broad peaks limit speed resolution. The second measured shift was substantially larger than predicted.

Choose **RK-4 / paired disk loads** to use the separate complex probe model. In this build it automatically tests a mass-dependent probe correction on isolated trials and shows the resulting mean vector error. The correction is an estimate. Plane 1 X still has sizable residual bias. Predictions do not establish operating limits.

## Paired disk loads

Open **Axiom Studio.exe → Rotor design → Bedding-in / Overhung disk → Inspect whirl modes → Run-up → Two disks → Measured trials → Bearing conditions → Across speeds**. The new build opens **RK-4 / paired disk loads** first. Other rigs remain in the selector.

1. Try the supplied masses of 1.2 g and 0.2 g at 157.5° and 67.5°. Both disks have a 30 mm mounting radius. Switch between X and Y at either plane to inspect the same calculation.
2. Set both masses to 0.8 g and both angles to 0°. Click **Predict**. Now set the second angle to 180° and repeat. The resultant drops from 48 g·mm to zero. The rotor background and asymmetric probe gains can still produce motion.
3. Add another speed, then click **Predict** and **Save report**. If several steady amplitudes are possible the engine refuses to pick one. A change clears the report until you recalculate.

The output is peak shaft motion at once per turn after subtracting the slow-roll vector. Positive phase leads a cosine tied to the falling pulse. Predictions reuse the same single-speed calibration throughout. The effective modal speed is a local estimate. The physical paired test covers only 1005 and 1206 rpm. Predictions near resonance and suggested weight changes have no operating approval.

The example contains transformed recordings from [Mourad Nouioua’s RK-4 campaign](https://doi.org/10.5281/zenodo.23187169), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Changes include angle resampling, complex harmonic extraction, slow-roll subtraction and averaging three recordings per setting.

## Shaft phase and resonance

Open **Axiom Studio.exe → Rotor design → Bedding-in / Overhung disk → Inspect whirl modes → Run-up → Two disks → Measured trials → Bearing conditions → Across speeds**.

1. Leave **TAMU / shaft phase and resonance** selected. Try the default 7.25 g on the drive disk, then move the same mass to the free disk by entering 0 and 7.25. Press **Predict**. Each value is in grams at a radius of 70 mm.
2. Switch between **CX** and **CY** at midspan. The table shows displacement changes relative to the balanced rotor and signed phase relative to the shaft mark. The software fits the calibration readings across speeds and displays the errors for the two phase conventions. The modal speeds and damping ratios are fitted values.
3. Try 3800 rpm for another prediction and save the report under a new name. This example accepts speeds halfway between the 200 rpm calibration points. A weight can lie on the original line at 0° or 180°. The published experiment supplies no second angle for distinguishing rotation directions.
4. Loading both disks is an experimental superposition. The physical comparisons tested each disk separately. See the same report for the simulated test with two active weights. Do not use this feature to select balance corrections or operating speeds.

## Independent responses

Open **Axiom Studio.exe → Rotor design → Bedding-in / Overhung disk → Inspect whirl modes → Run-up → Two disks → Measured trials → Bearing conditions → Across speeds**.

1. Select **GE / independent responses**. The preset predicts the response to combined weights at T1 and T3 on a flexible rotor. Each entry is in grams at its original mounting holes. Use degrees of lag from the same shaft mark for both angles.
2. The original forecasts are for 3000 and 3200 rpm. Optionally enter another speed such as 3100 rpm and press **Predict**. Only 2400 and 2800 rpm supplied the calibration readings. A speed above 2800 rpm requires extrapolation.
3. Switch between the five shaft and two bearing housing probes. Save the report to a fresh file to inspect the rotor, individual contributions and total for each probe. Edited inputs clear the previous result.

The example has large phase errors. See the measured comparison before interpreting the plots. The predictions are for research and cannot authorize a balance correction.

## Across speeds

Open **Axiom Studio.exe → Rotor design → Bedding-in / Overhung disk → Inspect whirl modes → Run-up → Two disks → Measured trials → Bearing conditions → Across speeds**.

* Select **Asymmetric rig / pair A** or **pair B** for the two published combinations on one rotor. The first disk is on the left and the second on the right. The same 900 rpm influence coefficients and fixed probe modes predict every row. The phase origin at 900 rpm is approximate. The seven displayed speeds include 1200 rpm, reported separately in the validation.
* Select **MTI / initial rotor** for a shaft calculation with vertical probes. The active planes are the center disk and drive-end disk. The additional light aluminum disk is passive. This mode reports peak-to-peak displacement and phase lead.
* Enter each mass in grams multiplied by its radius in mm, and its angular position in degrees. Press **Predict** after changes. Change probe to view a different channel of the same solution. A dash means no resolved phase. Save the report under a fresh filename to keep all inputs and outputs. Case IDs identify the starting preset when weights are edited.

The displayed bars are predictions. **The asymmetric model failed the comparison with measured corrections.** Use the examples for research only. Keep the original measurements and scores for comparison.

## Bearing conditions

Open **Rotor design → Bedding-in / Overhung disk → Inspect whirl modes → Run-up → Two disks → Measured trials → Bearing conditions**. Compare two nominal speed bands and two measured support states from UFRJ’s MAFAULDA rig.

1. Choose a bearing condition and speed to read the actual calibration speeds, baseline and 6 g and 35 g trial readings. Probe A is underhung and probe B is overhung. Both are radial acceleration channels in native recording units. Phase is relative to the tachometer fundamental.
2. Leave 20 g, 0° and zero placement error for the held-out comparison. The linear model starts with the model error fraction estimated from the first 16 paired tests. Change the law or load to clear it, or leave it empty to see only input errors. Switch between cubic and linear, then press **Predict**. The four predictions use independent calibrations. Changing the selector brings that row to the top on the next prediction.
3. Enter an absolute radius for possible error in the applied weight vector. For instance, 0.5 g allows any vector within that distance of the selected weight. The angle assumes both calibration weights share a common direction. The other angles are hypothetical.
4. **Save report** writes the settings, fitted responses, predictions and uncertainty estimates to a fresh JSON file. Each bracket gives an amplitude range. The phase half-width reaches 180° when the result is unresolved. The optional model error fraction adds an allowance relative to the largest calibration reading at each probe. It cannot guarantee coverage under installation changes, speed drift or unknown weight direction.

For custom speed bands, two-plane weights and multiple probes, see `examples/sweep.json` and `axiom spindle --sweep examples/sweep.json --json`. This is an experimental response model. Keep it separate from balance or speed approval.

## Measured trials

Open **Rotor design → Bedding-in / Overhung disk → Inspect whirl modes → Run-up → Two disks → Measured trials**. These examples use published sensor readings. Changing the example replaces the entries.

1. Select **Proving rotor**. The 1200 rpm example uses a separate 20 g trial at each plane, both at 85 mm. Its first forecast repeats the disk 1 trial. In **Compare a later run**, enter `1849.8,55,2707.7,7.4` for the corresponding second test. Absolute amplitude errors are 7.6 and 0.5 in reported voltage units. The phase errors are 0.2° and 0°.
2. Select **UiTM**. The forecast applies two split weights per disk. Compare against `6.13,320.52,1.172,63.23`. The computed residuals are much too small. This example illustrates the sensitivity of phase near cancellation.
3. For your measurements, keep speed, sensor order, channel units, shaft reference and operating conditions fixed. Use one baseline, a trial on disk 1 and a trial on disk 2. Record whether the first trial remained in place for the second. Use fixed radii per disk for gram inputs or convert each mass times its radius to g·mm. Choose opposite directions if advancing weight angle decreases measured phase.
4. Enter all weights present relative to the baseline in the two forecast boxes. Enter pairs of magnitude and angle in degrees. Leave a disk empty if unchanged. An optional limit on each complex reading gives a conditional error radius. It excludes weight, speed and model errors.
5. Press **Predict**. Save before entering the later readings for a separate record. The comparison stays local. **Save report** includes inputs, forecast and any completed comparison. A new prediction clears the comparison.

These are single-speed estimates. Keep the run-up simulation and physical approval decisions separate. For offline replay, run `axiom spindle --survey examples/survey.json --json` from the project root.

## Two coupled disks

Open **Rotor design → Bedding-in / Overhung disk → Inspect whirl modes → Run-up → Two disks**. This separate example uses a shared flexible shaft with two rotating disks and two moving supports. Edits stay in this window.

1. Start in **Known sources**. Set the mass, radius and angle of each trial weight. A zero mass turns that weight off. Change one angle, calculate and inspect the motion at both ends.
2. Select **Probe X**, the center of either disk or a bearing channel. The chart shows both stations as a function of turn. The cursor starts at the larger peak. Drag it to read time, speed, amplitude and phase together.
3. Switch to **Estimate from baseline readings** to try the synthetic example. For real inputs, replace the rows with paired X probe readings at the two disk stations, with the same shaft reference, before adding trial weights. Each comma-separated row contains rpm, disk 1 peak µm and phase °, then disk 2 peak µm and phase °. Supply 4–64 increasing steady speeds. Use a positive cosine phase and zero-to-peak amplitudes. Set the actual geometry and supports before interpreting the fit.
4. The fit disables the extra contact spring. It assumes linear bearings, known transfer behavior and constant residual imbalance, bow and probe error. Check sensitivity even when fit error is tiny. A changing phase origin or an incorrect mechanical model can invalidate the result.
5. **Save report** writes the complete calculation to a fresh JSON file. The CLI also accepts support tilt stiffness, radial disk loads, independent second harmonic errors and up to 32 weights per disk.

Try `axiom spindle --duplex examples/duplex.json --json` and `axiom spindle --duplex examples/duplex-fit.json --json`. See the physical comparisons and limits before interpreting a change in amplitude. The model is experimental.

## Rotor run-up and coast-down

Open **Rotor design → Bedding-in / Overhung disk → Inspect whirl modes → Run-up**. The window starts with an independent [one-disk example](../examples/runup.json). Its values stay separate from the selected design.

1. Click **Calculate**. The marker starts at the largest simulated disk 1× peak. Move the slider to compare shaft center and probe by turn. The orbit below always shows the peak disk turn. Amplitudes are zero to peak.
2. Set the 1× runout to zero. The probe changes while the disk trace stays fixed. Then change bow, weight or its angle to alter the forces. Phase uses a positive cosine angle from the X axis at the shaft reference.
3. Click **Swap speeds** to simulate a new coast-down from static equilibrium. Change ramp turns to vary acceleration. Equal speeds model a hold. Lead and hold turns are included in the peak search.
4. Set the extra contact coefficient on each support to zero to try a linear mount. Double steps per turn to check numerical sensitivity. The cap is 1,000 total turns and 512,000 steps.
5. **Save report** writes the inputs, per-turn readings, bearing accelerations, sampled contact changes and orbit to a fresh JSON file. The CLI accepts independent supports and up to 32 added weights via `axiom spindle --runup examples/runup.json --json`.

These are experimental estimates. The physical comparison covers steady readings with trial calibration. The transient contact model uses radial springs and damping. The finite oil-film window is a separate analysis. Do not select operating speeds or corrections from these results.

## Finite bearings and heat

Open **Rotor design → Bedding-in / Overhung disk → Inspect whirl modes → Oil film → Finite bearing**. This opens separate examples and leaves the design and prior short-bearing inspector alone. Switch between the sample rotor and a single loaded journal. The speed and applied load reset on a switch. Use **Calculate** after an edit. **Save report** keeps the request, pressure and energy diagnostics, matrices and all probe readings in JSON.

1. Try **Single journal** at 4,500 rpm and 200 N. The two-ended pressure model uses a radial clearance, an axial groove spanning the middle half of the length and an oil temperature shared across the film. With the example settings the bulk oil reaches about 49.8 °C. Compare 32 × 8 with 64 × 16 and 128 × 32.
2. Disable heating to hold the stated clearance and viscosity fixed. Disable the groove for an ungrooved bearing. A groove at zero gauge pressure still vents the bearing. Its angle starts on the load axis and follows shaft rotation.
3. In **Rotor sweep**, change cooling flow or supply pressure. The first acts on the heat balance, the second changes the pressure boundary. Enter viscosity in mPa·s **at the supplied temperature**, a positive exponential decay coefficient in 1/K, and the signed radial clearance change in µm/K. Flow is a measured or assumed cooling input. Use matching inputs if changing the oil or supply temperature.
4. Compare peak-to-peak radial disk vibration and phase at each speed. Phase is the argument of the synchronous complex displacement with time factor exp(iωt). The example imbalance is at 0°. Blank phase means unresolved motion. Sampling can miss peaks. The film and temperature columns describe the right bearing.

Length can be 5% to 250% of diameter. The rotor example uses two identical oil inputs. A shaft on other supports requires a different model. Each sample is a separate steady solution. There is no startup integration, oil-whirl stability test, contact calculation or temperature field. A warning appears if the motion leaves the linear model's range. Measured amplitude and phase errors were large even at some unflagged speeds. Do not use the estimates to set operating limits.

## Compare oil-film bearings

Open **Rotor design → Bedding-in / Overhung disk → Inspect whirl modes → Oil film**. The inspector starts with a separate example. It leaves your design unchanged. Switching examples restores their starting values. Type a decimal point for fractional inputs, then choose **Calculate**. An edit clears the prior estimate. **Save report** writes the complete request and every sample to a fresh JSON file.

* **Rotor sweep** uses a steel shaft on two short, flooded plain bearings. Each row sets the multiplier for the applied disk load, left radial clearance, left dynamic viscosity, right radial clearance and right dynamic viscosity. Gravity stays fixed. Try the four supplied rows to see the effect of doubling load, opening the right clearance or halving right oil viscosity. The plot shows minimum right film versus speed. The summary selects the largest sampled radial disk motion in each case and the transverse motion at that speed. The first case shows up to 16 rows. A peak can lie between speed samples.
* **Single journal** accepts rpm, load **per bearing** in N, radial clearance in µm and viscosity in mPa·s. Use half the diametral clearance. Enter values at operating temperature. For a symmetrically shared load, divide the total between the two journals. The report includes the centre offset components, predicted minimum film, attitude, stiffness and damping.

Keep length between 5% and 50% of diameter. Zero speed, unloaded bearings and unresolved near-contact states are rejected. The large-motion warning includes relative bearing motion above one tenth of minimum film. This linear model omits feed pressure, temperature prediction, oil starvation, contact, whirl stability and startup. On one published rig the model underestimated all ten loaded offsets. Physical vibration accuracy remains unverified. Never use these estimates as allowable operating limits.

## Estimate disk imbalance

Open **Rotor design → Bedding-in / Overhung disk → Inspect whirl modes → Forced response → Phase balance**. Use **Estimate** after an edit and **Save report** to keep the exact inputs and fitted vectors. The report leaves the rotor design unchanged. Switching measurement sets reloads the example and clears edits.

* **Compressor trials** starts with four probes from the [2016 Texas A&M field study](https://rotorlab.tamu.edu/me459/Rotor%20Balancing/2016%20TPS%20Tut%20ROTOR%20BALANCING%20Pavelek.pdf#page=15). Enter one reference line followed by one line for each trial at the same rpm. For each probe enter peak-to-peak µm, an @ sign and phase in degrees. Separate probes with commas. Keep their order and phase reference fixed. Each trial additions line gives the cumulative change in every plane relative to the reference, including retained weights. Use 0@0 for an unchanged plane. With grams alone, the radius for each plane must stay fixed. Use g·mm if radius varies. The example already includes the probe orientation offsets. P1 to P4 are OBX, OBY, IBX and IBY. Replace the example values before analyzing another machine.
* **Two-disk rotor** is a separate simulated shaft. The model uses one influence vector per disk. The first entry on each line is rpm followed by one amplitude@phase per probe. A dash skips a reading. Try estimating the right support as well as the disk vectors.
* **Current disk** uses the current shaft, motor and damping settings. Paste one line per speed, such as `6000, 12.4@-85`, for the radial disk probe. Use strictly increasing positive speeds and your own measured values. The nominal disk imbalance is ignored. The optional stiffness fit searches half to twice the starting rate for one support and requires more readings than planes. A weak separation or bound warning limits the interpretation of the estimates.

Leave **Known change** empty to inspect the fitted values. Enter one amount@angle per plane to predict a recorded change relative to the original baseline. The chart includes the portion of baseline vibration that the fitted planes could not explain. The model uses steady vibration and does not cover changing contact or machine state. Separation describes how different the plane responses are. It is not a probability. The vectors are equivalent imbalance estimates, not approved correction weights. Compare predictions against separate measurements. In the compressor example, residual amplitude error averaged about 2.6 µm and phase error about 49°.

## Check trial consistency

From **Phase balance**, open **Trial consistency**. Select a study, edit its readings, then choose **Analyze**. Switching studies reloads their example values. **Save report** stores the inputs, checks and optional comparison in a new JSON file. The design stays unchanged.

* **NASA · plane 3 conflict** loads [NASA CR-121107, Appendix C](https://ntrs.nasa.gov/api/citations/19730005750/downloads/19730005750.pdf#page=52). Keep each weight row aligned with the corresponding probe row. The first test checks whether the stated errors could explain the measurements. The next two allow arbitrary weights and then independent shaft offsets between runs. Inspect the suggested probe, which is still present in the original analysis. Increase the amplitude error from 0.5 to 1.136 mV to see how allowing the observed scatter from a different setting changes the result. Those are sensitivity assumptions, not calibrated instrument limits.
* **NASA · predict plane 4** uses eight settings to estimate a common baseline and one response per plane. The opposite setting is held out. The known weight is supplied by the user. Change **Later readings** and the comparison changes without altering the fit. The reported error is the length of the complex difference. Its limit includes reading and weight uncertainty and excludes model discrepancies.
* **Turbine · paired weights** uses [a separate field study](https://rotorlab.tamu.edu/me459/Rotor%20Balancing/2016%20TPS%20Tut%20ROTOR%20BALANCING%20Pavelek.pdf#page=19). The two ends receive the same weight and are represented by a single input. A test with independent ends needs additional settings.

Use one speed and one load state. Include every installed vector relative to a common reference, with 0@0 for an empty plane. Use g·mm, or grams if each plane has a fixed radius. Measurements are mV RMS or peak-to-peak µm. The two quantities stay separate. Use a decimal point and a comma between entries. Each comparison uses the same probe order. Leave both optional fields blank to check only the trial data.

A conflict means the chosen assumptions cannot explain the reported values within the entered limits. Inconclusive means the check cannot rule them out. Too few runs or probes can make a test uninformative. The check cannot identify a faulty sensor or authorize a machine change.

## Check measurement sensitivity

From **Phase balance**, open **Measurement checks**. This window has its own editable examples. Switching examples replaces its inputs. After an edit, choose **Analyze**. **Save report** writes a new JSON file with the request and the full estimate. All measurement checks leave the current rotor unchanged.

* **Repeated readings** starts with simulated data. Each row gives group number, measured shaft datum in degrees and one peak-to-peak µm@degrees pair per probe. Use group 0 for the reference and group 1 for the first trial weight row. Repeat a group number to add another synchronous record at the same setting and speed. Axiom subtracts the datum from each probe angle. Enter weights and the known change relative to the reference in the common shaft frame. The last four fields set absolute errors in displacement, corrected phase, net amount and net angle. The phase limit must include remaining timing error. The example intentionally leaves one phase unresolved. Try changing 9.85@180 to 5@180.
* **Single readings** loads the [compressor](https://rotorlab.tamu.edu/me459/Rotor%20Balancing/2016%20TPS%20Tut%20ROTOR%20BALANCING%20Pavelek.pdf#page=15). The source has one record per setting. The error assumptions are illustrative. In field replays the actual errors often exceeded the displayed ranges. A bounded phase describes only the input assumptions. Do not infer machine safety or balancing instructions.
* **Support stiffness** uses [Viitala and Viitala, 2020, Table 6](https://www.extrica.com/article/21107), adapted under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) by converting MN/m to N/mm and separating one setting for prediction. Enter three or more increasing stiffness standards and matching ordered mode frequencies in Hz for the same machine. Paste the unknown setting's frequencies and enter an absolute frequency error. The field example uses 0.005 Hz for display rounding. Compare the two ranges with the measured 10,360 N/mm. The wider one also accounts for misses when a standard is left out. Neither gives a probability of coverage.

### Predict a range from amplitudes alone

Choose **Amplitude only · Manchester rig**. Enter 2 to 16 rows with the full added weight and angle in one plane, followed by up to 8 synchronous amplitudes. Keep the same plane, radius, operating speed, angle convention and probe order. Each row needs one reading per probe. Enter a known target setting and an absolute reading error. The solver treats weights and angles as exact. With no phase readings the output may span a wide range. Any bounded angle is relative to the first response in the selected weight convention. Shaft phase remains unknown.

The [Manchester example](https://pure.manchester.ac.uk/ws/portalfiles/portal/184624956/FULL_TEXT.PDF#page=108) uses 3 g and 7 g at 60° on a 60 mm radius. The 5 g reading is reserved for comparison. Change **Later readings** to 2.1 and choose **Analyze**. The reported comparison changes and the prediction stays the same. The check allows the entered measurement error on both the trial inputs and the later reading. Delete the later reading to forecast without scoring. The example uses rounded plot readings and an assumed one-pixel error.

**Amplitude only · motor case** uses [Ali, Tables 1 and 2](https://iasj.rdd.edu.iq/journals/uploads/2024/12/26/d517bd41ebb0a97d8c935a53431d8e97.pdf#page=5). Try setting the error to zero to reveal a conflict. The later table switches quantity and units, so no comparison reading is included. The example weight is a published setting. These calculations do not choose a weight or authorize a machine change.

## Inspect forced response

Open **Rotor design → Bedding-in / Overhung disk → Inspect whirl modes → Forced response**. The window takes a snapshot of the shaft, disk and support setup. The starting imbalance comes from the design. The initial damping values are illustrative. The design search and the undamped modes stay unchanged.

1. Set end rpm and disk imbalance. Use **Run sweep**. Move the slider to read radial motion and phase. The chart uses a logarithmic vertical scale and omits zero amplitude. The lines join 201 speeds plus the refined peaks. Narrow peaks can be missed. A large-motion warning means the linear estimate may be unreliable.
2. Use measured seat damping in N·s/m and shaft stiffness-proportional loss in µs. A positive branch rate enables an additional relaxing support with the indicated time in ms. To try a motor on linear seats, enter **200** for the drive link, check **Include moving motor** and rerun. The motor adds a fourth probe. Contact models require a free drive end.
3. Scroll down and paste measured disk amplitudes. Each line takes speed in rpm, a comma and radial peak-to-peak travel in µm. Use positive readings in increasing speed order. Select what to estimate, then **Fit readings**. Use at least four readings for two variables. Start each adjustable input above zero. The fit uses 0.2–5 times each setting. The graph updates to the fitted values and the report includes the readings, fitted model and sweep. **Run sweep** returns to the original inputs. **Save report** requires a fresh filename.

Record separate readings to evaluate prediction error. A small fitting error does not establish the physical properties of the machine. The solver assumes steady speed and fixed contact tangents. The example is unsuitable for deciding safe speed or balance corrections. The packaged `response.json` and `identify.json` demonstrate the wider CLI format.

## Model an installed bearing

Open **Rotor design**, choose **Bedding-in / Overhung disk**, press **Inspect whirl modes** and select **Installed · flexible outer race**. Scroll the left panel for setup and the right panel for contact details. Press **Calculate** after edits.

* Start with the example rates, then change **Radial fit** from 3 to 12 µm and **Inner − outer** from 10 to 20 K. The working gap becomes negative. Check preload per ball, peak force, ring movement, static tangent rates and both critical speeds. A positive fit closes clearance. The radial gap is half the diametral clearance.
* Mass is per housing in kg. Zero omits housing inertia. Selecting the installed example starts both at 0.34 kg if both are zero. The masses persist if you switch contact types. A bare support frequency is its resonance without the shaft. Series poles are the housing frequencies with the shaft held fixed.
* Installation uses nine balls at half pitch, a compliant outer race and steel expansion. The backing rate resists local ring deformation. It is distinct from the pedestal rate. Film is the combined uncompressed thickness of the two contacts per ball at the condition being modeled. Zero selects dry contact. Area and bulk modulus set its resistance to compression.
* To run a radial load sweep without a shaft use `axiom spindle --bearing Examples/bearing-curve.json --json`. It can measure a ball on the load axis even if lateral stiffness is zero. The complete shaft calculation rejects this condition.

These example inputs are illustrative. The newer model still missed a measured second resonance by about 30% and a separate bearing's end-to-end stiffness by about 70%. Validate the machine before using its predictions. The settings leave the design search unchanged.

## Inspect whirl modes

Open **Rotor design**, choose **Bedding-in / Overhung disk** and press **Inspect whirl modes** under the selected assembly. This opens the nominal dimensions of the proposed rotor. Try halving the right pedestal rate and choose **Calculate**. The dashed line is the shaft speed. Each intersection is a possible synchronous resonance. The values above the chart come from a separate frequency search. The two solid lines show the first backward and forward modes or the two lowest coupled modes.

* Change **Spinning** to **Rotary inertia only** to remove gyroscopic splitting. **Translation only** removes the rotary inertia of both shaft and disk. The blue and green curves can coincide.
* Set left and right angular rates in N·m/rad or add a lateral drive spring in N/mm at the left end. The initial equal pedestal rates reproduce the original disk support compliance under its load. The shaft includes both 12 mm end allowances.
* Choose **Sleeve** or one of the two ball positions to add load-dependent contact. Tilt and drive restraints are disabled in these modes. The gap is radial. A single loaded ball can leave the shaft unrestrained transversely. The solver will decline that case. Changing contact resets the gap to the example value.
* **Save report** includes the inputs, inertia, deflections, load balance, bearing details and 21 chart samples. The search and its existing clearance bounds remain separate. Changing a field clears the old result.

These are experimental undamped estimates. Use measured support rates and validate the assembled machine. On one seven-ball test bearing the predicted radial stiffness averaged 103% above the measurements. Neither a crossing nor its absence establishes a safe operating speed.

## Include sleeve bedding-in

Open **Rotor design**. The default **Bedding-in / Both layouts** example assumes fresh sleeves whose initial wear rate is four times the steady rate K. The excess decays with cumulative sliding distance. After the entered decay distance, about 37% of that excess remains. These are example inputs. Measure the actual sliding pair and working conditions before using them.

1. Compare **Sleeve wear** with **Included bedding-in wear**. The first value is the total. The second shows how much of that total comes from early service. Check both sides on **Bedding-in / Overhung disk**, then press **+25% load**.
2. Enter **1** for the starting multiple and click **Redesign** to compare constant wear. Set the wear limit to **0.041** mm in the default two-layout example and compare starting multiples **1** and **4**. The choice changes from a 12 mm shaft with a 160 mm span to a 14 mm shaft with a 180 mm span. At **0.04** mm the latter wear model leaves no qualifying design. Restore the case to continue.
3. Save the report or open the editable stationary assembly. Recheck the service request after making geometry changes.

**Largest disk orbit** is motion at the disk. A displacement sensor elsewhere can read much less. The rig comparison uses the original experiment's probe location. It never scales down the disk clearance calculation. Other rigs had large critical speed and wear errors. Use the planner to compare options and test actual hardware.

## Check a rotor over its service life

Choose **Rotor design → Lifecycle / Both layouts** for the earlier constant-wear example. Its two load blocks run in the order shown. The final run-up is a separate unloaded check on a worn assembly.

1. Read the initial failure list and selected design. With the supplied inputs, a 12 mm shaft and 0.9 mm radial gap replace the 10 mm shaft and 0.7 mm gap. The larger of the two wear estimates is the more heavily loaded sleeve. Reversed order is shown for comparison. Change the two blocks to redesign for that order.
2. Try **Lifecycle / Overhung disk** and **+25% load**. This starts from the selected design and increases both radial loads. Review the run-up peak speed and time, then compare the remaining gap against the requested minimum.
3. Adjust the wear rate, its uncertainty, load spread, fatigue coefficient spread, damping spread or run-up time. **Redesign** reruns the search. Wear rates use millionths of a cubic millimetre per newton metre. Enter **0.3** for **0.0000003**. These are example assumptions. The separate run-up contributes no cycles to fatigue or wear.
4. **Save report** records both order estimates, the run-up producing the largest sampled radius, static geometry and failure reasons. **Open proposal** opens the nominal, stationary assembly. Recheck the full lifecycle request after editing dimensions. The editor can move parts to satisfy static clearances.

The ten run-ups sample uncertainty. They provide no continuous guarantee through resonance. The measurement replay found substantial absolute vibration, life and wear errors on other hardware. Guard contact, operational life and shaft strength require physical verification.

## Redesign a rotor

Open **Rotor design** in the lower left. The six parts are a bed, two plain bearing blocks, a shaft, a disk and a stationary guard. The disk sits between the bearings or beyond the right bearing. The free gap is radial. The editor shows stationary, nominal parts.

1. Start with **Compare both layouts**. The default catalog has 704 combinations. The planner screens 316 in and excludes another 32 that passed only at nominal dimensions. Review the initial failure list, proposed changes, calculated critical speed range and remaining gap. A star marks a rejected intermediate design.
2. Select **Between bearings** and press **+25% load**. The button starts from the proposal and increases both stationary radial loads. The original 10 mm shaft fails the fatigue and gap checks. Redesign chooses an 11 mm shaft. Select **Overhung disk** and repeat. This time the guard gap grows from 0.9 to 1.2 mm.
3. **Save report** preserves the request, nominal and worst-case calculations, alternatives, decision path, nominal part sizes and source. **Open proposal** loads the editable assembly. Save previous work if prompted. Rerun the search after edits.
4. For custom cases, enter two blocks of maximum rpm, radial force in N and whole cycles. Each block covers steady response from zero to that speed. The solver applies the block's conservative maximum to all its cycles. Set the manufacturing half-widths in mm or percent. Support stiffness is equivalent translation at the disk. Clear it and set its variation to zero for rigid supports. The shaft mass fraction feeds the reduced vibration model. Enter imbalance as mass times eccentricity in g·mm.
5. Enter increasing space-separated catalog values including the start. Use at most 4,096 combinations. The objective adds rotating mass to radial gap times the price in g/mm. Raise that price to favor compact guards. An incomplete search or an infeasible catalog cannot open a proposal.

The nominal inputs and damage limit are examples. The fatigue curve uses A37JC laboratory data and has large errors under variable loading. Two of 77 measured failures occurred before the calculated damage reached 0.5. The model omits transient run-up, bearing contact, sleeve wear, attachment failure, shaft bow and additional modes. Physical checks on the new assemblies are outstanding. Use the predictions for comparisons only.

The physical evidence shown in Studio is a fixed benchmark summary for the [rotor test](https://www.researchgate.net/publication/303968288_One_Shot_Method_for_Single_Plane_Balancing) and the [rotating-bending experiment](https://www.mdpi.com/2075-4701/13/3/621). It does not change with the design.

## Redesign a complete assembly

Choose **Assembly design** in the left panel. The tunable resonator uses a spring blade, pairs of round magnets, a lower travel stop, a clamping jaw, a spacer and two headed pins. All dimensions are in mm and the first bending frequency is in Hz.

1. Start with **Balanced / 55 Hz**. The starting assembly misses the frequency and two clearance limits. **Redesign** searches all 1,008 combinations and proposes eight parts. Read the starting failures and scroll through the alternatives and the sequence of changes. A star marks a failed intermediate trial.
2. Choose **Favor tuning accuracy** to compare a heavier candidate. The penalty is the number of grams you would trade for a 1 Hz reduction in tuning error. Set it to zero to minimize mass. The three alternatives for the default limits are the choices where improving either objective requires giving up something on the other.
3. Restore **Balanced / 55 Hz**. Choose **+20% load**. Studio starts with the proposed design, applies the heavier static load and searches again. The gap and clamp checks fail on the old design. Six choices remain. A second increase produces no proposal.
4. Choose **Save report** to preserve the inputs, decision path, alternatives, part dimensions and proposed source. Choose **Open proposal** to inspect, edit, render or export the unloaded parts. Save current work when prompted. Rerun the search after geometry changes. Source edits alone do not refresh predictions.
5. The four **Test rig** cases fix the free span and disk count to match a [published experiment, Table 1](https://zenodo.org/records/18504955/files/AAM_Cantilever_Frequency_NonUniform.pdf?download=1#page=7). The measured bare-blade frequency sets effective stiffness. The comparison uses loaded results only after the search. Editing or increasing load detaches the comparison. Restore the case to reattach it.

For your own design, enter the mass of just the reference free length, the thickness, width and individual disk properties. Clear **Bare Hz** to use the modulus alone. Measured bare frequency overrides the modulus. The free blade mass scales with length. Use ascending catalogs and include every initial dimension. Each axis can contain up to 128 values, with at most 2,048 combinations in total. Disks are placed in symmetric pairs. The reference clamp, mounting hardware, materials and support assumptions stay fixed.

These are engineering estimates for a small-deflection flexure. The stop gap is a static load calculation. Dynamic clearance, magnetic retention, preload, life and the strength of the actual fixture need independent checks. No production authorization is issued.

## Design a metal assembly

Choose **Metal design** in the left panel. Both tools work offline and can save a JSON report. Neither authorizes manufacture.

**Automatic press fit** searches a grid of engagement lengths and diametral interferences. The example is an opposite-end push on a solid shaft in a round, open hub. Enter elastic moduli and yield strengths in MPa. Total ± is the combined diametral half-width in µm. Seating is the range of interference lost to surface accommodation. The release bounds vary friction, seating and tolerance together. Other dimensions and material properties stay fixed.

1. Start with the 12–24 kN release window. Choose **Search designs**. The example gives 18 mm engagement and 25 µm interference. The stress checks are conservative elastic screens. A feasible candidate can still fail in service.
2. Set maximum rest pressure to 1 MPa to see a search with no solution. Choose **Restore case** to bring back the original limits.
3. Choose **Save report** for the calculations and **Open proposal** for a new editable model. Save current work when prompted. The hub and shaft have a 5 mm gap so you can inspect the unloaded geometry. In the editor 25 µm is 0.025 mm. A model edit does not update the search. Re-enter the changed data to recalculate.

**Bolt tension** is available in the same dropdown. Choose **A-2-2004 / Steel joint** to compare a later production lot against an earlier one. Read across each week to compare the fitted curve, a constant fresh estimate and the published mean in kN. The fresh estimate performed better here. Skidmore uses a different test fixture. B, C and D deliberately test a change of supplier and bolt length. The data come from the [Toronto twist-off bolt report, Tables 4.10–4.21](https://boltcouncil.org/files/FinalReportonTCBoltsPhase1.pdf#page=83).

To forecast your own group, choose the appropriate procedure, change the assembly and target ID, enter a common exposure schedule starting at zero and add one line per reference lot. Use a single word for each ID followed by its mean readings in kN. Enter planned outdoor exposure times before final installation inside the reference interval. Click **Forecast**. Editing detaches published outcomes. Restore the sample for the original comparison. Use the same assembly, finish and procedure for each lot. The tool cannot verify these conditions. Results describe averages and cannot establish individual bolt capacity.

## Estimate from a radial measurement

Open **Removal tests → Paired calibration**. This tool needs an actual radial reading for the target. It estimates the force needed to initiate axial motion under the conditions of the reference tests.

1. Start with **1A**. The estimated force is 132.5 N, compared with about 126.2 N in a published plunger test. The reference list excludes every type in the 90% cork formulation.
2. Choose **SC**. The estimate misses by about 45%. Check **Require the same construction** to see why a synthetic closure lacks suitable references. This filter applies only to the supplied study. Restore the original case after custom edits to enable it again.
3. For your own test, choose the measurement type. Changing sensors clears all force readings. Enter the target ID, its radial reading and the absolute errors for both instruments. Enter zero only if you want an exact-input calculation. Replace all reference rows. Each line is an ID, radial reading and axial force in N, separated by spaces, tabs or commas. Use a decimal point. Choose **Estimate** and **Save report**.
4. Use distinct IDs for the target and each reference. Supply 3 to 128 independent references with consistent materials, preparation, geometry, conditioning and fixtures. A split reaction is the force on one half of a cylindrical bore. Integrated normal load sums the magnitudes around the whole bore. Neither means insertion force. Pressure uses MPa. Outer hoop strain uses microstrain on a free-ended, elastic cylindrical sleeve under uniform pressure and negligible axial stress. Enter the same bore and engagement length for all pressure or strain readings.

The instrument range varies readings only. The reference range compares individual effective coefficients. Neither includes unknown model errors. The 22 examples use approximate group medians read from Figures 4 and 6 of [Sánchez-González and Pérez-Terrazas (2018)](https://doi.org/10.1016/j.dib.2018.11.051), adapted under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Force pairs match by type. Individual specimens are unpaired. The displacement test is a proxy for extraction. The separate `Examples/calibrate.json` is a synthetic arithmetic example.

## Compare removal forces

Open **Removal tests** on the left. The upper-right selector runs 32 offline cases. Use **Save report** to keep the input, predictions for all cycles, warnings and any matching published measurement. Editing any input removes the published comparison until you choose **Restore case**.

* Start with **Giunchi-2008 / A injected**. The estimate is 253 N versus a 245 N mean from 20 tests on commercial closures. Choose **F natural** to inspect the largest error, 323 N versus 196 N. B has no reported result. For G the table gives 347 N while the authors’ prose gives 329 N. The six reference pairs come from another research group’s 24-hour removal tests. The same assumed pressure curve is used for every material, including synthetic closures. This comparison does not establish a general material law.
* **C45-Ni / 6** shows 3,943 N on the first cycle versus 3,700 N measured. Set **Reference weight** to 0 and press **Predict** to recover the original 2,907 N. The pressure stays fixed. Weight 1 uses the median of all reference force ratios. The 0.5 example takes a geometric mean. Try **C45-bare / 1** to see why the reference surface matters. The supplied steel references use calculated normal loads. For a new process, replace them with paired measurements under comparable conditions or disable the adjustment.
* **industrial-closures / N-S-coated** compares a 311 N axial estimate with a 223 N measurement after 24 hours. The constant-friction baseline gives 623 N. Replace the illustrative pressure curve with your own at the desired dwell and temperature. Each row gives the fractional reduction in diameter and the corresponding pressure in MPa. Axiom refuses strains above the final row.
* **INIA-500 / bore-19** shows a different experiment. A split fixture measures radial force on half the bore. The model substantially overpredicts this batch. No radial mean was available for the 22 mm bore. No axial removal was measured in this study.

These are experimental estimates. The sensitivity range covers the supplied friction values at fixed pressure. It cannot bound errors in material selection or pressure. Use **Manufacturing** to investigate more detailed metal installation and aging histories. The engine also accepts `axiom removal Examples/removal.json --json` in this folder.

## Test permanent set and aging

Open **Manufacturing** and use the upper-right selector. The 32 examples run offline. The plated and bronze examples use a separate published experiment for each family. Their production lot identities are unknown.

1. Choose **C45-Ni / 6**. The new fixed seating allowance is 1.856 µm. The first measured loss was 3 µm. The right side compares this reading with the prediction. Both the force and the loss fields accept your own observations independently.
2. Under **Permanent set and recovery**, enter seating loss in µm only when the running roughness allowance is disabled. **Ovality fraction** specifies how much excess tight-side interference becomes permanent on first withdrawal. Use 0 to disable and 0.5 for the exploratory PA6 comparison. A positive **Recoverable fraction** directs part of the dwell deformation into delayed recovery. Enter the recovery time constant and unloaded rest in hours. The table gives the permanent change under **Set** and all deformation remaining after rest under **Left**.
3. Choose **S355 / 115 µm**. The aging estimate uses seven other joints with 18-year data. An orange message marks the extension past their overlap range. Change the dwell to 200000 hours and press **Predict**. The reference estimate disappears because no observations support that age. The raw model can still run.
4. Use **Optional aging measurements** to enter data from the same materials, dimensions, process and environment. Each line contains net seated diametral overlap in µm and aged force in N, separated by a space. Enter 3–128 ascending overlaps at one common reference age. Exclude the test part. A blank age disables the comparison. Intermediate ages assume logarithmic interpolation. The measured curve does not change the mechanical history.

[Nguyen and Lam, Table 2](https://doi.org/10.3390/met13020247) and [Li et al., Table 6](https://doi.org/10.3390/app16041843) supply the added measurements under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). We paired cycles, expressed forces in N and calculated changes from the reported interferences. The first paper's force header conflicts with its plot. The numerical entries are interpreted as N. These are controlled comparisons. A production batch and long-term measurements from a separate lot are still needed.

## Predict a press fit

Choose **Manufacturing** below **Axial tests**. This worksheet runs offline and leaves your open model unchanged. The default example is PA6 housing 104. Compare the raw peak, the fitted peak and the measured peak. The graph follows the raw model. In the upper right, switch among twelve bearing housings, eight steel fits, ten steel–brass joints and two bronze bushings. **Restore example** returns to 104.

* For a new part enter the shaft diameter, shaft inside diameter (zero for solid), hub outside diameter, engaged length and the small and large bore diameters measured at mid-length. Specify end-to-end diametral taper in micrometres. A positive value widens the far end.
* Select **Press in** or **Thermal shrink fit**. Set dwell hours and the number of identical cycles. Each cycle ends with sliding withdrawal. For a press fit, an optional measured first peak in N produces a separate scaled estimate. Thermal insertion has no press peak.
* Review **all** surface, friction, aging and material inputs. Editing an example detaches its comparison, measured peak and reference pairs, except for a field you are editing. The coefficients remain editable starting values. Zero aging rates turn off the dwell effect. A blank pressure cap disables permanent indentation. The yield stress only enables a warning.
* If available, supply independent reference insertions from the same setup at the bottom left. Each line holds an earlier raw predicted peak followed by its measured peak in N, separated by a space. Use at least three pairs and exclude your target. A fitted peak outside the training range is flagged.
* Choose **Predict**, then enter your measured first removal in N and **Compare**. Scroll down to inspect the cycle history and pressure around the bore. **Save report** writes a new JSON file containing the request, prediction, warnings and any comparison. The removal result never enters the solver.

PA6 presets use [Tasić et al., Tables 2–4](https://doi.org/10.3390/polym17222971), adapted under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). The peak fit and median removal ratio use the other three tolerance classes. Steel examples use [Močilnik et al., Table 1](https://doi.org/10.31803/tg-20250115224222) and fit the other seven specimens. On these eight aged observations the simple median was more accurate than the aging law. Intermediate ages, friction histories and permanent deformation remain uncertain. Use for experiments only. No design approval, service-life guarantee or machine setting is supplied.

Double-click **Axiom Studio.exe** on Windows x64. If you have the ZIP, extract the entire folder first. Keep **axiom.exe** and **Examples** beside the app. Studio works offline, uses the installed .NET Framework 4.8 runtime, and needs no terminal, account or installer.

## Compare axial tests

Choose **Axial tests** below **Shaft loads**. This worksheet estimates the force at which sliding would extend over an entire shaft and hub contact. It never edits the current model or approves an attachment.

1. **Five shrink fits** loads five physical results from [Paiardini, Table 11](https://amsdottorato.unibo.it/id/eprint/10129/1/Luca_Paiardini_Tesi_Dottorato.pdf#page=67). At the same 30 µm overlap, these joints released between 22 and 43.93 kN. The 24.95 kN prediction and 19.85–30.12 kN band use assumed friction of 0.25 and a range of 0.20–0.30. Only one force falls within that range.
2. Choose **Push shaft** or **Pull shaft**. Set the hub support relative to the end of the shaft where the load is applied. Enter diameters and the actual contact length, excluding chamfers. The solid shaft and hub can have different elastic properties.
3. Enter **net diametral overlap** after any smoothing allowance. Set friction and overlap limits to include your nominal values. Unknown yield strengths can stay blank. Choose **Predict**. Hover over the pressure bars for positions from the free end. The chart and stress estimates use nominal inputs. Only predicted force has a range.
4. For your own tests, enter positive measured forces in newtons separated by spaces, without thousands separators. Choose **Compare**, then **Save report** to a fresh file. Changing a model input clears the old observations. The force readings do not influence the prediction.

The 39-specimen comparison missed the 5% target. Keep experimental results, nominal estimates and load limits separate. For combined torque and axial demands use **Shaft loads**.

## Check shaft loads

Open **Shaft loads** below **Example library**. This is an independent press-fit worksheet for a solid round shaft and a thick hub of one material. The open model is left intact. Pilot Drive uses clearance fits and separate retention.

1. **Design example** starts with a 30 mm shaft and 12 mm engagement. A 4,000 N axial load and 110 N·m torque at a load factor of 1.5 give a combined slip risk. Choose **Use 18.3 mm in worksheet** to recheck the first 0.1 mm grid length meeting the static limits. This is a small calculated reserve. Check space, stresses and physical retention before relying on it.
2. Change an input and choose **Calculate**. Enter positive shaft diameter minus bore diameter in µm for **Ø overlap** and the sum of the two diameter half-tolerances for **Total ±**. Use Rz heights, never Ra. Setting the heights to zero skips smoothing. Friction inputs are assumed bounds for the intended surfaces. **Save report** creates a new JSON file.
3. Choose **S355 experiment** for the two-reference axial model. It starts at 45 µm, where the prediction is 180.31 kN and the published fresh test was 167.8 kN. Change just **Ø overlap** to 60, 75, 85, 100 or 115 µm and calculate to compare another specimen. Other input edits leave the study comparison. Geometry, material or finish changes clear the calibration.
4. For your own axial comparison, use two increasing pairs of diametral interference and breakaway force from matching fresh specimens. Match geometry, test method, preparation and material. Two points cannot establish reliability. This estimate has no effect on the load or length checks.

Measured errors and age sensitivity · Physics and limitations

## Check backlash and shaft fit

1. Open **Example library → Pilot drive · backlash & fit** and choose **Redesign**. Leave **120 mm** as the travel goal. Turn on **Manufacturing tolerances** and **Scale bed width including holes**. Keep the shaft offset at zero for this trial.
2. Choose **Find redesign**. The arms clear on the way out. On return the West arm takes longer to pick up motion. The ring marks a collision at 30.025 mm of carriage travel.
3. Turn on **Allow phase change (°)**, leave its cap at **90**, and choose **Find redesign** again. Studio proposes another 15° on the East arm, bringing its angle on the hub from 75° to 90°. Toggle **Return stroke** to compare directions at the same carriage position. Switch **Original** and **Proposed** to inspect the change.
4. Scroll down for the radial gaps. The model uses 2.4 mm pilots and 2.5 mm bores with ±0.01 mm on each diameter. **Save report** includes both fit specifications, measured mesh envelopes, engagement, shoulder land and swept clearance results. **Apply and play** installs the model and motion. **Ctrl+Z** undoes the edit.
5. To see a fit failure, change `boreRadius` in a copy of the source from **1.25 mm** to **1.22 mm** and run the review. The lower gap misses the 0.02 mm requirement. A value of **1.29 mm** violates the upper gap requirement.

This example deliberately exaggerates play to make the effect visible. The total backlash is 12° West and 0.5° East. The model represents one-way kinematic followers. Its positive clearance check covers geometric assembly of the pilot and bore. It assumes separate retention and does not establish friction, torque capacity or safe working loads. The example has no fabricated test counterpart.

## Compare two rotating arms

1. Open **Example library → Twin indexers · phase**. Choose **Redesign → Find redesign**. At 60 mm of travel the two arms cross. The ring marks an edge passing through a face. Neither arm contains a corner of the other.
2. Turn on **Allow phase change (°)**. Leave the limit at **90**. Choose **Find redesign** again. Studio turns the East arm by **75°** on its hub. Switch between **Original** and **Proposed** to compare the arms at the same carriage position. Drag the slider to inspect the rest of the stroke. **Show assembly** restores the whole machine.
3. Enable **Manufacturing tolerances** and **Scale bed width including holes**. Set **Each shaft offset (±°)** to **6**. Click **Find redesign**. The 75° arrangement can collide when the shafts start slightly out of alignment. Studio selects **90°**. The result describes one failing combination. **Save report** records the search and the full range checks.
4. Choose **Apply and play** to install the edited model and play the nominal motion. **Ctrl+Z** restores the starting model and plan. The report contains the reviewed tolerances. Re-enter them for another review.

The shaft setting varies the starting angle of every rack-driven shaft independently. Each hub and its attachments turn together. The phase change adjusts the attachments on the later of the two conflicting shafts in plan order, leaving both hubs and ratios fixed. Studio tries positive and negative 15° steps within the chosen limit. It also sets the carriage stop for your travel request. Inspect keys, physical mounts and loads separately.

## Find a hinge collision and repair it

1. In **Example library**, open **Free indexer · collision**. Choose **Redesign → Find redesign**. Studio shows only the two conflicting parts. The ring marks a corner of the red bar inside the gold saddle. Click **Original** to inspect the complete starting assembly and **Collision pose** to return.
2. Check **Allow hinge shift (mm)** and leave its maximum at **1**. For the full manufacturing review also turn on **Manufacturing tolerances** and **Scale bed width including holes**. Choose **Find redesign** again.
3. Studio proposes moving the indexer and its bar together by **0.38 mm along −Z** and moving the stop to set the requested travel. Inspect the proposal and use **Save report** for the initial collision, attempted shifts and new verification. A maximum shift of **0.2 mm** leaves this collision unresolved by redesign.
4. **Apply and play** installs the geometry and playback together. **Ctrl+Z** restores the original. The relocation option covers a free vertical-axis hinge. Verify the axle mounting, fasteners and manufacturing constraints separately.

## Try the linked drive

Open **Rack drive · linked** and choose **Redesign**. Enable **Manufacturing tolerances** and **Scale bed width including holes**, then choose **Find redesign**. Drag the travel slider. The carriage turns the indexer by 2° per mm, including on the return stroke. Choose **Apply and play** to run all three joints. The original indexer location works with this ratio.

This example uses an ideal transmission. It includes rotor inertia in the slider load. It does not model gear teeth, backlash, shaft flex or friction. The rack-driven hinge stays in place during automatic repair. With a copied project, changing the hinge's `rack_deg_per_mm` in the physics plan from 2 to 5 produces a conflict near 75°.

## Check manufacturing limits

1. Open **Linear carriage** and choose **Redesign**. Leave **Allow support to widen** checked and turn on **Manufacturing tolerances**.
2. Try **120 mm** minimum travel, **6 mm** edge margin and **10 cm³** extra volume. The example allows the stop and bed to shift independently by **±0.05 mm** along each of X and Z. Total bed width varies by **±0.10 mm**. Replace these values with your drawing limits. Zero fixes an input. All zeros select the nominal review.
3. Choose **Find redesign**. Studio moves the stop 24.55 mm and widens the bed from 124 to 129.3 mm in the proposal. After simulating the drawing and 32 combinations of limits, Studio checks the whole range between them.
4. **Full range verified** means the geometry checks cover every combination of those five inputs through first contact. For this example the travel range is 120.00–120.10 mm. The minimum stop margin is 6 mm and the minimum base margin is 6.95 mm. Added volume reaches 9.8064 cm³. A **9.7 cm³** budget declines this design even though the nominal increase of 9.6248 cm³ fits.
5. **Min. margin** shows an endpoint that attains the 6 mm margin. **Proposed** returns to the drawing with its 6.15 mm margin. **Save report** records the inputs, endpoint simulations, continuous bounds and any failure in JSON.
6. **Apply and play** uses the proposed drawing and nominal simulated motion. **Ctrl+Z** reverses the entire edit. **Save as** keeps an editable model. Re-enter limits for a new review. Volume changes are relative to the model at the start of each edit.

### Try a failure between samples

Open **Hidden pin · tolerance test** in the example library. Choose **Redesign**, enable **Manufacturing tolerances**, change **Stop ± mm** to **2** and choose **Find redesign**. Leave the other defaults in place.

The drawing and all 32 endpoint cases pass. The offset map shows a red region where the tab intersects the pin. The dot marks a confirmed failure around +0.625 mm on both axes. Move the pointer over the map to read the offsets. **Original** shows the unchanged assembly. **Offset map** returns to the plot. The map describes this pair only.

### Check a three-joint assembly

1. Choose **Example library → Crossfeed · three joints → Redesign**.
2. Enable **Manufacturing tolerances** and **Scale bed width including holes**. Leave the five dimensional tolerances, 120 mm minimum travel, 6 mm margin and 10 cm³ budget at their defaults. Choose **Find redesign**.
3. **Base fit** shows the foundation window beneath the notch in the bed. **Min. margin** shows the tested placement closest to the bed opening. The left panel shows continuous lower bounds. The picture measures a specific assembly, so its value can be larger.
4. Drag in the 3D review to inspect the main slider. **Apply and play** runs the carriage, feed and rotary indexer together. **Ctrl+Z** restores the original project.

The profile option scales the entire bed across its width about the center of its bounds. Cutouts and their positions change with the width. Use it only when that matches the intended manufacturing variation. With both widening and this option enabled, the drawing edit can also scale the cutouts. Set **Width ± mm** to zero and turn off widening to check a rigid bed with placement errors alone.

### See a hole between sampled positions

Open **Hidden bore · edge test**. In **Redesign**, turn on both **Manufacturing tolerances** and **Scale bed width including holes**. Change **Stop ± mm** to **2** and **Edge margin** to **0.1**. Choose **Find redesign**. The red region is the unsupported part of the tab at one failing placement. **Original** returns to the unchanged assembly.

### What the result covers

The check uses horizontal bearing faces from the evaluated triangles. Outer edges, notches, separate patches and internal openings all count. Heights and the base stay fixed. The drive is fixed and reach uses the numerical motion up to the first stop contact.

The first body in the simulation plan is the horizontal slider that drives the redesign. Up to seven additional world sliders or hinges can move. Each needs its own members, a cardinal axis, zero starting coordinate and no named obstacle. Extra sliders require finite travel limits containing zero. Each hinge pivot must be in its own group. Studio checks the permitted arc of each hinge and a full revolution for unrestricted rotation. Independent joints are checked at every combination of positions regardless of playback timing. A rack-driven hinge follows the first slider throughout the check. Joint checks also run with zero placement errors on multi-joint assemblies.

**Failure inside range** identifies a failed placement that Studio rebuilt and checked. **Joint ranges conflict** identifies overlapping solids at allowed joint positions. **Range unresolved** means the available bounds or work budget could not establish clearance. Each result blocks Apply. These checks exclude contact forces, fastening, wear, elastic deformation, general linkage closure and post-impact dynamics.

## Redesign two parts together

1. Start from **Linear carriage**. Choose **Redesign** on the toolbar. Keep the example goals of **120 mm** travel, **6 mm** edge margin and **10 cm³** extra volume. Leave **Allow support to widen** checked.
2. Choose **Find redesign**. Studio shifts the gold stop by 24.5 mm and widens the rail bed by 5 mm. The extra material occupies 9.08 cm³. The other 25 parts and the applied physics stay fixed.
3. Toggle **Original** and **Proposed** and drag the slider to inspect the same fraction of each stroke. Choose **Mount detail** to see the gold footprint on the blue support. The measured distance to the nearest edge increases from 3.5 to 6 mm. Choose **3D assembly** to return.
4. **Save report** writes the measurements and checks to a new JSON file. **Apply and play** installs both changes together and plays the simulated impact at about 0.376 s. Press **Space** to pause. **Ctrl+Z** undoes both edits. **Save as** keeps an editable copy, with new dimensions under **Model → All parts**.

On the original carriage, try an extra volume limit of **9 cm³**. Studio declines the change and explains the shortfall. To move only the stop, uncheck **Allow support to widen** and set **Edge margin** to **3 mm**. Changing a goal clears the proposal. Closing the review leaves the source unchanged.

### What Studio checks

Travel runs from the zero lower limit to first stop contact. Run changes in Simulate before opening Redesign. The applied plan must start with a world slider along X or Z in either direction, one named physical stop on a fixed support and 2 to 32 fixed parts including the stop. Use a standalone single-line stop binding.

The entire horizontal bottom face must contact the support. Edge margin is the shortest distance to the boundary of its flat top, including cutouts. The default widening method works on a centered, axis-aligned box or beveled box on one base, with a literal transverse width in mm or the parameter created by Studio. The same margin must also hold between the widened support and its base. The volume limit applies to material added in this edit. It is a volume measurement, independent of material density.

The engine checks rebuilt geometry, fixed contacts involving the edited parts, motion against fixed parts and the actual impact in the simulation. The close-up shows the selected footprint. Verify production assumptions and physical performance separately.
