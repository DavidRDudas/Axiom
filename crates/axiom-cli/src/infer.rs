use super::*;
mod coverage;
mod nearest;
use axiom_inverse::{Cloud, Scan};

enum Observations {
    Points(Cloud),
    Views(Scan),
}
pub(super) const SPEC: &str =
    "Experimental: axiom infer CLOUD.json --out MODEL.ax [--max-gap-mm N] [--json]
CLOUD contains link_m, tolerance_m, penalty_m2 and either points [[x,y,z],...] or views.
Each view has width, height, fx, fy, cx, cy, origin_m, right, down, forward, depth_mm.
Use registered right-handed pinhole frames. Pixel centres are integer coordinates.
Row-major axial depth in mm, zero for unknown. Up to 32 views and 131072 pixels.
Views use --max-gap-mm by default with link_m converted to mm.
8..4096 unordered samples, up to 64 connected components.
Fits boxes, spheres, cylinders, tilted frames, stepped unions, through bores and flat-bottomed circular pockets.
Through bores need two observed rims. Pockets need an opening, wall and floor.
Concentric counterbores also require the shoulder, narrower wall and exit rim.
Checks reverse surface coverage and compares repeated linear arrays.
tolerance_m limits analytic surface residuals. The report also measures sampled mesh errors.
--max-gap-mm additionally checks every generated triangle against its component's samples.
The optional check fails closed on a gap or unresolved coverage (32M point tests, depth 28).
Features without observations may be missed. No guarantee of uniqueness or exact recovery.

Experimental: axiom infer-recess VIEWS.json --out TOOL.ax [--multiple [--expect-count N]] [--min-confidence Q] [--json]
Use --multiple for 2..12 disjoint steps in one registered scan (up to 65536 returns).
Some regions may be declined. --expect-count N requires exactly N supported tools.
Q in [0,1] gates the lowest evidence score. This is not a probability or a registration check.
Single mode fits a centred deep step. Both modes produce local removal volumes.
Use balanced near-normal crops from at least four distinct cameras.
Assumes the mean viewing direction gives the bore axis. The wall profile is unverified.
tolerance_m is the robust residual scale, link_m bounds lateral transition spacing.
No surrounding stock, through-hole inference or full mesh coverage in this mode.

Experimental: axiom infer-plate VIEWS.json --out MODEL.ax [--expect-count N] [--json]
Observe six plate faces with near-normal cameras aimed inside the stock. Up to 65536 returns.
1..12 separate cylindrical openings on broad faces. Require visible walls, floors for
blind cuts and measured background rays in both directions through matched through rims.
Checks sight lines, mesh distances, closed topology and reverse coverage at link_m.

Experimental: axiom segment VIEWS.json --json
Experimental: axiom infer-housing VIEWS.json --out MODEL.ax [--side-views SIDES.json [--details] [--oblique-views ANGLES.json] [--expect-side-count N]] [--check-views EXTRA.json] --json
--oblique-views enables details and refines walls from separate angled cameras.
Use two or more oblique eyes per face at 10 to 40 degrees from its normal.
--details additionally fits side contours, rounded corners, inner steps and floor fillets.
Side views fit 1..12 approximate blind lateral openings on principal faces.
Use at least two near-normal cameras per face. Partial results are possible.
Supply separate fitting and checking cameras in the same world frame.
Use registered, opposing orbits of a stationary foreground with visible background.
Up to 65536 returns. Segmentation returns row-major labels for each view.
Housing fits a smoothed star-shaped loft with one circular raised rim and blind step.
Approximate fit requires p95 <= 2.5 tolerance, p99 <= 4 tolerance and gaps <= link_m.
Optional separate views in the same frame test the finished model for excess material.
Reject any 3x3 group of model hits over five tolerances in front of measured returns.
Require at least two new eyes with 24 complete overlapping windows each.

Optional for all view inputs: registration with max_error_m and 5..24 independent
survey pairs {scan_m:[x,y,z],world_m:[x,y,z]} in pairs, or two unordered lists scan_m and
world_m with 5..12 points each for automatic matching. Corrects uniform scale and pose.
link_m and tolerance_m remain in world units. Use independent targets outside the part.";

pub(super) fn segment(args: &[String]) -> Result<(Value, String, bool), Value> {
    let [input] = args else {
        return Err(error("USAGE", SPEC));
    };
    let scan =
        Scan::parse_recesses(&read_limited(input, MAX_BYTES)?).map_err(|s| error("INVERSE", s))?;
    let start = std::time::Instant::now();
    let seg = scan.segment().map_err(|s| error("INVERSE_SEGMENT", s))?;
    let seconds = start.elapsed().as_secs_f64();
    Ok((
        json!({"experimental":true,"command":"segment","status":"segmented","scan":scan.report(),"seconds":seconds,
        "legend":{"-":"background","?":"unresolved",".":"unknown","E":"edge","P":"positive_cap","N":"negative_cap","S":"side","A":"sloped"},
        "segmentation":seg}),
        format!(
            "{} foreground, {} background, {} unresolved. Use --json for surface labels.",
            seg.foreground, seg.background, seg.unresolved
        ),
        true,
    ))
}
pub(super) fn housing(args: &[String]) -> Result<(Value, String, bool), Value> {
    let usage = || error("USAGE", SPEC);
    let [input, opts @ ..] = args else {
        return Err(usage());
    };
    let (mut out, mut check, mut side, mut count) = (None, None, None, None);
    let mut oblique = None;
    let mut details = false;
    let mut remaining = opts;
    while !remaining.is_empty() {
        if remaining[0] == "--details" && !details {
            details = true;
            remaining = &remaining[1..];
            continue;
        }
        let (pair, rest) = remaining.split_at_checked(2).ok_or_else(usage)?;
        remaining = rest;
        let [flag, key] = pair else {
            return Err(usage());
        };
        match flag.as_str() {
            "--out" if out.is_none() => out = Some(key),
            "--check-views" if check.is_none() => check = Some(key),
            "--oblique-views" if oblique.is_none() => oblique = Some(key),
            "--side-views" if side.is_none() => side = Some(key),
            "--expect-side-count" if count.is_none() => {
                count = Some(
                    key.parse::<usize>()
                        .ok()
                        .filter(|n| (1..=12).contains(n))
                        .ok_or_else(usage)?,
                )
            }
            _ => return Err(usage()),
        }
    }
    if (details || count.is_some() || oblique.is_some()) && side.is_none() {
        return Err(usage());
    }
    let path = out.ok_or_else(usage)?;
    let dest = Path::new(path);
    if dest.extension().and_then(|s| s.to_str()) != Some("ax") {
        return Err(error("USAGE", SPEC));
    }
    let scan =
        Scan::parse_recesses(&read_limited(input, MAX_BYTES)?).map_err(|s| error("INVERSE", s))?;
    let lateral = side
        .map(|key| {
            Scan::parse_recesses(&read_limited(key, MAX_BYTES)?).map_err(|e| error("INVERSE", &e))
        })
        .transpose()?;
    let start = std::time::Instant::now();
    let angles = oblique
        .map(|key| {
            Scan::parse_recesses(&read_limited(key, MAX_BYTES)?).map_err(|s| error("INVERSE", s))
        })
        .transpose()?;
    let mut fit = scan
        .infer_housing()
        .map_err(|s| error("INVERSE_HOUSING", s))?;
    if let Some(views) = &lateral {
        if scan.shares_camera(views) {
            return Err(error(
                "INVERSE_SIDE",
                "side views must be separate from body views",
            ));
        }
        fit = if let Some(a) = &angles {
            if scan.shares_camera(a) {
                return Err(error("INVERSE_SIDE", "body and oblique cameras overlap"));
            }
            fit.with_oblique_views(views, a)
        } else if details {
            fit.with_detailed_side_views(views)
        } else {
            fit.with_side_views(views)
        }
        .map_err(|s| error("INVERSE_SIDE", s))?;
        let found = fit.sides.as_ref().unwrap().cuts.len();
        if count.is_some_and(|n| n != found) {
            return Err(
                json!({"code":"INVERSE_COUNT","message":"supported side count differs from request","found":found,"expected":count}),
            );
        }
    }
    let fit_seconds = start.elapsed().as_secs_f64();
    let session = axiom_language::Session::new(&fit.source).map_err(|e| json!(e))?;
    let [part] = session.current().parts.as_slice() else {
        return Err(error("INVERSE_HOUSING", "expected one housing"));
    };
    let mesh = &part.mesh;
    let r = mesh.inspect();
    let bvh = axiom_geometry::Bvh::new(mesh);
    let budget = axiom_geometry::DEFAULT_SCAN_BUDGET;
    let screen = bvh.scan_all(budget);
    if !r.passes_basic_checks
        || !r.watertight
        || r.genus != Some(0)
        || !screen.complete
        || screen.suspect_pairs != 0
        || !mesh
            .shell_report(budget)
            .is_ok_and(|s| s.len() == 1 && s[0].orientation_ok)
    {
        return Err(error(
            "INVERSE_HOUSING",
            "reconstruction failed topology or intersection checks",
        ));
    }
    if let Some(sides) = &fit.sides {
        // Require that every cut penetrates the evaluated loft and leaves a
        // floor. Offset the ray slightly to avoid a shared face diagonal.
        let mut remaining = budget;
        for (i, c) in sides.cuts.iter().enumerate() {
            let mut floor = |offset, depth: f64, feature: &str| {
                let start = c.entry_m + 2. * fit.link_m * c.outward + offset;
                let expected = 2. * fit.link_m + depth;
                let hit = bvh
                    .first_ray_hit(start, -c.outward, &mut remaining)
                    .map_err(|e| error("INVERSE_SIDE", e))?;
                if !hit.is_some_and(|h| (h - expected).abs() <= 1e-7 * expected.max(1.)) {
                    return Err(
                        json!({"code":"INVERSE_SIDE","message":"side opening lacks the predicted mesh floor","cut":i,"feature":feature,"expected_m":expected,"hit_m":hit}),
                    );
                }
                Ok(())
            };
            let up = fit.recess.outward;
            let tangent = c.outward.cross(up);
            let wall = c.oblique.as_ref().and_then(|o| o.wall.as_ref());
            let offset = wall.map_or(0.03 * c.span_m * up, |w| {
                w.offset_m * tangent + w.shift_m * up
            });
            floor(offset, c.depth_m, "floor")?;
            if let Some(step) = c.profile.as_ref().and_then(|p| p.step.as_ref()) {
                let probe =
                    wall.map_or(0.25 * (c.width_m + step.inner_width_m), |w| w.ledge_probe_m);
                floor(probe * tangent, step.depth_m, "ledge")?;
            }
        }
    }
    let mut support = coverage::Support::default();
    support.check("housing", mesh, &fit.samples, fit.link_m)?;
    let mut errors = Vec::new();
    for &p in &fit.samples {
        let (q, _) = bvh
            .nearest_surface(p)
            .ok_or_else(|| error("INVERSE_HOUSING", "empty surface"))?;
        errors.push(p.distance(q));
    }
    errors.sort_by(f64::total_cmp);
    let n = errors.len();
    let p95 = errors[(95 * n).div_ceil(100) - 1];
    let p99 = errors[(99 * n).div_ceil(100) - 1];
    let audit = if let Some(sides) = &fit.sides {
        let mut all = errors.clone();
        for &p in &sides.disputed {
            let (q, _) = bvh
                .nearest_surface(p)
                .ok_or_else(|| error("INVERSE_HOUSING", "empty surface"))?;
            all.push(p.distance(q));
        }
        all.sort_by(f64::total_cmp);
        Some(json!({"disputed":sides.disputed.len(),"samples":all.len(),
        "max_m":all.last(),"p95_m":all[(95*all.len()).div_ceil(100)-1],"p99_m":all[(99*all.len()).div_ceil(100)-1],
        "over_tolerance":all.iter().filter(|d|**d>fit.tolerance_m).count()}))
    } else {
        None
    };
    let measurements = json!({"samples":n,"median_m":errors[n/2],"p95_m":p95,"p99_m":p99,"max_m":errors[n-1],
        "over_tolerance":errors.iter().filter(|d|**d>fit.tolerance_m).count(),"triangles":r.triangles,"volume_m3":r.signed_volume});
    if p95 > 2.5 * fit.tolerance_m || p99 > 4. * fit.tolerance_m || errors[n - 1] > fit.link_m {
        return Err(
            json!({"code":"INVERSE_HOUSING","message":"housing residual limits exceeded","mesh":measurements,"sides":fit.sides,"including_disputed":audit}),
        );
    }
    let depth_check = if let Some(key) = check {
        let extra = Scan::parse_recesses(&read_limited(key, MAX_BYTES)?)
            .map_err(|e| error("INVERSE", &e))?;
        if angles.as_ref().is_some_and(|a| a.shares_camera(&extra)) {
            return Err(error(
                "INVERSE_CHECK",
                "checking cameras overlap oblique fitting views",
            ));
        }
        if lateral.as_ref().is_some_and(|s| s.shares_camera(&extra)) {
            return Err(error(
                "INVERSE_CHECK",
                "checking cameras overlap side fitting views",
            ));
        }
        let mut remaining = budget;
        let result = scan
            .check_views(&extra, |o, d| bvh.first_ray_hit(o, d, &mut remaining))
            .map_err(|e| error("INVERSE_CHECK", &e))?;
        let detail = json!({"scan":extra.report(),"evidence":result,"work":budget-remaining,"budget":budget});
        if result.conflicts > 0 || result.tested_views < 2 {
            let message = if result.conflicts > 0 {
                "model blocks measured sight lines"
            } else {
                "insufficient overlapping depth evidence"
            };
            return Err(json!({"code":"INVERSE_CHECK","message":message,"depth_check":detail}));
        }
        Some(detail)
    } else {
        None
    };
    let elapsed = start.elapsed().as_secs_f64();
    write_new(dest, fit.source.as_bytes())?;
    Ok((
        json!({"experimental":true,"approximate":true,"command":"infer-housing","status":"generated","depth_check":depth_check,
        "scan":scan.report(),"oblique_scan":angles.as_ref().map(Scan::report),"side_scan":lateral.as_ref().map(Scan::report),"fit":fit,"fit_seconds":fit_seconds,"fit_and_validation_seconds":elapsed,
        "mesh":measurements,"including_disputed":audit,"surface_support":support.report(fit.link_m),
        "legend":{"-":"background","?":"unresolved",".":"unknown","B":"base","D":"deck","L":"raised_lip","S":"side","T":"shoulder","W":"pocket_wall","F":"floor"},
        "output":{"path":dest,"bytes":fit.source.len()}}),
        format!(
            "Approximate lofted housing, {} sections, p95 sample error {:.3} mm. Wrote {}",
            fit.sections.len(),
            p95 * 1000.,
            dest.display()
        ),
        true,
    ))
}

pub(super) fn plate(args: &[String]) -> Result<(Value, String, bool), Value> {
    let [input, opts @ ..] = args else {
        return Err(error("USAGE", SPEC));
    };
    let (mut out, mut expected) = (None, None);
    let mut options = opts.iter();
    let usage = || error("USAGE", SPEC);
    while let Some(flag) = options.next() {
        match flag.as_str() {
            "--out" if out.is_none() => out = Some(options.next().ok_or_else(usage)?),
            "--expect-count" if expected.is_none() => {
                expected = Some(
                    options
                        .next()
                        .and_then(|s| s.parse::<usize>().ok())
                        .filter(|v| (1..=12).contains(v))
                        .ok_or_else(usage)?,
                )
            }
            _ => return Err(usage()),
        }
    }
    let dest = Path::new(out.ok_or_else(usage)?);
    if dest.extension().and_then(|s| s.to_str()) != Some("ax") {
        return Err(usage());
    }
    let scan =
        Scan::parse_recesses(&read_limited(input, MAX_BYTES)?).map_err(|s| error("INVERSE", s))?;
    let start = std::time::Instant::now();
    let plate = scan.infer_plate().map_err(|s| error("INVERSE_PLATE", s))?;
    let fit_seconds = start.elapsed().as_secs_f64();
    let count = plate.openings.len();
    if expected.is_some_and(|n| n != count) {
        return Err(
            json!({"code":"INVERSE_COUNT","message":"supported opening count differs from request","expected":expected,"found":count}),
        );
    }
    let through = plate
        .openings
        .iter()
        .filter(|c| c.kind == axiom_inverse::Bore::Through)
        .count();
    let session = axiom_language::Session::new(&plate.source).map_err(|e| json!(e))?;
    let [part] = session.current().parts.as_slice() else {
        return Err(error("INVERSE_PLATE", "expected one solid"));
    };
    let mesh = &part.mesh;
    let r = mesh.inspect();
    let bvh = axiom_geometry::Bvh::new(mesh);
    let budget = axiom_geometry::DEFAULT_SCAN_BUDGET;
    let screen = bvh.scan_all(budget);
    if !r.passes_basic_checks
        || !r.watertight
        || r.genus != Some(through as i64)
        || !screen.complete
        || screen.suspect_pairs != 0
        || !mesh
            .shell_report(budget)
            .is_ok_and(|s| s.len() == 1 && s[0].orientation_ok)
    {
        return Err(error(
            "INVERSE_PLATE",
            "reconstructed solid failed topology or intersection checks",
        ));
    }
    let mut support = coverage::Support::default();
    support.check("plate", mesh, &plate.samples, plate.link_m)?;
    let mut max = 0f64;
    let mut sum = 0.;
    for &p in &plate.samples {
        let (q, _) = bvh
            .nearest_surface(p)
            .ok_or_else(|| error("INVERSE_PLATE", "empty surface"))?;
        let gap = p.distance(q);
        max = max.max(gap);
        sum += gap * gap;
    }
    if max > plate.tolerance_m {
        return Err(
            json!({"code":"INVERSE_PLATE","message":"object observations outside mesh tolerance","max_error_m":max,"tolerance_m":plate.tolerance_m}),
        );
    }
    let elapsed = start.elapsed().as_secs_f64();
    write_new(dest, plate.source.as_bytes())?;
    Ok((
        json!({"status":"generated","command":"infer-plate","experimental":true,"fit":plate,"scan":scan.report(),
        "feature_count":count,"through_count":through,"surface_support":support.report(plate.link_m),
        "mesh":{"genus":through,"triangles":r.triangles,"points_to_triangles_max_m":max,"points_to_triangles_rms_m":(sum/plate.object_points as f64).sqrt()},
        "fit_seconds":fit_seconds,"fit_and_validation_seconds":elapsed,"output":{"path":dest,"bytes":plate.source.len()}}),
        format!(
            "Reconstructed one plate with {count} openings, {through} through. Wrote {}",
            dest.display()
        ),
        true,
    ))
}

pub(super) fn recess(args: &[String]) -> Result<(Value, String, bool), Value> {
    let [input, options @ ..] = args else {
        return Err(error("USAGE", SPEC));
    };
    let (mut output, mut multiple, mut expected, mut minimum) = (None, false, None, None);
    let mut options = options.iter();
    let usage = || error("USAGE", SPEC);
    while let Some(flag) = options.next() {
        match flag.as_str() {
            "--out" if output.is_none() => output = Some(options.next().ok_or_else(usage)?),
            "--multiple" if !multiple => multiple = true,
            "--expect-count" if expected.is_none() => {
                expected = Some(
                    options
                        .next()
                        .and_then(|s| s.parse::<usize>().ok())
                        .filter(|v| (2..=12).contains(v))
                        .ok_or_else(usage)?,
                )
            }
            "--min-confidence" if minimum.is_none() => {
                minimum = Some(
                    options
                        .next()
                        .and_then(|s| s.parse::<f64>().ok())
                        .filter(|v| (0.0..=1.).contains(v))
                        .ok_or_else(usage)?,
                )
            }
            _ => return Err(usage()),
        }
    }
    let path = output.ok_or_else(usage)?;
    let dest = Path::new(path);
    if dest.extension().and_then(|s| s.to_str()) != Some("ax") || (!multiple && expected.is_some())
    {
        return Err(usage());
    }
    let raw = read_limited(input, MAX_BYTES)?;
    let scan = if multiple {
        Scan::parse_recesses(&raw)
    } else {
        Scan::parse(&raw)
    }
    .map_err(|e| error("INVERSE", &e))?;
    let start = std::time::Instant::now();
    let rejected = |e: String| error("INVERSE_RECESS", &e);
    let (fit, source, score, count, scope, summary) = if multiple {
        let set = scan.infer_recesses().map_err(rejected)?;
        let n = set.features.len();
        (
            json!(set),
            set.source,
            set.score,
            n,
            "local_cylindrical_removal_volumes",
            format!(
                "{n} local removal volumes, {} candidate regions declined",
                set.rejected_regions.len()
            ),
        )
    } else {
        let tool = scan.infer_recess().map_err(rejected)?;
        (
            json!(tool),
            tool.source,
            tool.confidence.score,
            1,
            "local_cylindrical_removal_volume",
            format!(
                "Local removal volume only. Radius {:.3} mm, depth {:.3} mm",
                tool.radius_m * 1000.,
                tool.depth_m * 1000.
            ),
        )
    };
    if expected.is_some_and(|n| n != count) {
        return Err(
            json!({"code":"INVERSE_COUNT","expected":expected,"found":count,
            "message":"supported feature count differs from request"}),
        );
    }
    if minimum.is_some_and(|q| score < q) {
        return Err(
            json!({"code":"INVERSE_CONFIDENCE","minimum":minimum,"score":score,"found":count,
            "message":"evidence score below threshold"}),
        );
    }
    let fit_s = start.elapsed().as_secs_f64();
    let session = axiom_language::Session::new(&source).map_err(|e| json!(e))?;
    let parts = &session.current().parts;
    if parts.len() != count {
        return Err(error("INVERSE_RECESS", "generated tool count mismatch"));
    }
    let triangles: usize = parts.iter().map(|p| p.mesh.triangles().len()).sum();
    let elapsed = start.elapsed().as_secs_f64();
    write_new(dest, source.as_bytes())?;
    Ok((
        json!({"status":"generated","experimental":true,"command":"infer-recess",
        "scope":scope,"wall_profile_verified":false,"complete_object":false,"feature_count":count,
        "score":score,"score_kind":"evidence_quality","fit":fit,"scan":scan.report(),"triangles":triangles,
        "fit_seconds":fit_s,"fit_and_validation_seconds":elapsed,"output":{"path":path,"bytes":source.len()}}),
        format!("{summary}. Evidence score {score:.3}. Wall profile unverified. Wrote {path}"),
        true,
    ))
}

pub(super) fn run(args: &[String]) -> Result<(Value, String, bool), Value> {
    let (input, path, requested) = match args {
        [input, flag, path] if flag == "--out" => (input, path, None),
        [input, flag, path, gap, n] | [input, gap, n, flag, path]
            if flag == "--out" && gap == "--max-gap-mm" =>
        {
            let mm = n
                .parse::<f64>()
                .ok()
                .filter(|v| (1e-6..=1e7).contains(v))
                .ok_or_else(|| error("USAGE", "expected --max-gap-mm in [0.000001,10000000]"))?;
            (input, path, Some(mm / 1000.))
        }
        _ => return Err(error("USAGE", SPEC)),
    };
    let dest = Path::new(path);
    if dest.extension().and_then(|s| s.to_str()) != Some("ax") {
        return Err(error("USAGE", SPEC));
    }
    let data = read_limited(input, MAX_BYTES)?;
    let input = match Cloud::parse(&data) {
        Ok(c) => Observations::Points(c),
        Err(e) => Observations::Views(
            Scan::parse(&data).map_err(|why| error("INVERSE", format!("{e}. {why}")))?,
        ),
    };
    let t = std::time::Instant::now();
    let (result, scan, requested) = match &input {
        Observations::Points(c) => (c.infer_detailed(), None, requested),
        Observations::Views(s) => (
            s.infer_detailed(),
            Some(s.report()),
            requested.or(Some(s.cloud().link_m)),
        ),
    };
    let result = result.map_err(|r| {
        let mut diagnostic = json!(r);
        diagnostic["code"] = json!("INVERSE");
        diagnostic
    })?;
    let fit_s = t.elapsed().as_secs_f64();
    let session = axiom_language::Session::new(&result.source).map_err(|e| json!(e))?;
    let parts = &session.current().parts;
    if parts.len() != result.samples.len() {
        return Err(error("INVERSE", "generated part count mismatch"));
    }
    let mut sum = 0.;
    let mut max = 0f64;
    let mut reverse = 0f64;
    let mut count = 0;
    let mut support = coverage::Support::default();
    for (i, pts) in result.samples.iter().enumerate() {
        let name = format!("piece{i}");
        let mesh = &parts
            .iter()
            .find(|p| p.name == name)
            .ok_or_else(|| error("INVERSE", "missing generated part"))?
            .mesh;
        let idx = axiom_geometry::Bvh::new(mesh);
        if let Some(limit) = requested {
            support.check(&name, mesh, pts, limit)?;
        }
        for &p in pts {
            let (q, _) = idx
                .nearest_surface(p)
                .ok_or_else(|| error("INVERSE", "empty generated surface"))?;
            let d = p.distance(q);
            sum += d * d;
            max = max.max(d);
        }
        for &v in mesh.positions() {
            reverse = reverse.max(
                pts.iter()
                    .map(|p| p.distance(v))
                    .fold(f64::INFINITY, f64::min),
            );
            count += 1;
        }
    }
    let elapsed = t.elapsed().as_secs_f64();
    write_new(dest, result.source.as_bytes())?;
    Ok((
        json!({"status":"generated","command":"infer","experimental":true,"fit":result,
        "scan":scan,
        "surface_support":requested.map(|limit|support.report(limit)),
        "mesh":{"points_to_triangles_max_m":max,"points_to_triangles_rms_m":(sum/result.point_count as f64).sqrt(),"vertices_to_points_max_m":reverse,"vertices":count},
        "fit_seconds":fit_s,"fit_and_validation_seconds":elapsed,"output":{"path":dest,"bytes":result.source.len()}}),
        format!(
            "Inferred {} parts in {} groups. Maximum observed point-to-mesh error {:.6} m. Wrote {}",
            parts.len(),
            result.fits.len(),
            max,
            dest.display()
        ),
        true,
    ))
}
