mod breakaway;
mod calibrate;
mod common;
mod fitplan;
mod manufacturing;
mod preload;
mod removal;
mod resonator;
mod rotor;
use common::{error, failure, io_error, write_new};
mod design;
mod infer;
mod motion;
mod retention;
mod standalone;

use axiom_language::{MAX_BYTES, SPEC};
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{Read, Write},
    path::Path,
    process::ExitCode,
};

const HELP: &str = "axiom spec [geometry|constraints|render|game|world|motion|dynamics|design|retention|breakaway|manufacture|removal|calibrate|preload|fitplan|resonator|rotor|lifecycle|spindle|inverse] | capabilities | retention REQUEST.json | breakaway REQUEST.json | manufacture REQUEST.json | removal REQUEST.json | calibrate REQUEST.json | preload REQUEST.json | fitplan REQUEST.json | resonator REQUEST.json | rotor REQUEST.json | lifecycle REQUEST.json | spindle REQUEST.json | design BRIEF --out NEW_DIRECTORY | eval FILE | inspect FILE | solve FILE | validate FILE | export FILE --out FILE.glb|FILE.obj|FILE.stl | motion FILE --motion CLIP --check PLAN | simulate|flight|ik FILE --plan PLAN --out CLIP.json | transmit FILE --motion CLIP --plan LOADS | sweep FILE --motion CLIP --pair A:B | segment VIEWS.json | infer-housing VIEWS.json --out MODEL.ax [--side-views SIDES.json [--details] [--oblique-views ANGLES.json] [--expect-side-count N]] [--check-views EXTRA.json] | infer-plate VIEWS.json --out MODEL.ax [--expect-count N] | infer-recess VIEWS.json --out TOOL.ax [--multiple [--expect-count N]] [--min-confidence Q] | infer CLOUD.json --out MODEL.ax [--max-gap-mm N] | world --out scene.ax | build FILE --target game --out FILE.glb | render FILE --out IMAGE.png | preview FILE [--out IMAGE.png] | serve\nUse --stdin in place of FILE for a model from standard input.\nOptions: --json, --set name=value (repeatable), --contacts, --budget work_units";
const MOTION:&str="axiom motion FILE.ax --motion CLIP.json --check PLAN.json [--budget N] [--json]
CLIP has name and tracks. Tracks contain name, members, pivot_part, axis, keys and optional parent, kind, limits.
Hinge keys are [seconds, degrees] and slider keys [seconds, metres]. Parent tracks precede children.
Optional linkages name input, coupler, output and pin, in dependency order. Coupler and output omit keys.
Use aligned grounded hinges or a grounded slider output perpendicular to the input axis.
The coupler pivots on the input pin and the output owns the far pin. The rest pose selects the branch.
With scotch_yoke=true the coupler is one counter-rotating sliding block and pin names the slotted carriage.
Native motion solves each pose. GLB export samples these channels for interpolation.
axiom transmit FILE.ax --motion CLIP.json --plan LOADS.json [--budget N] [--json]
LOADS contains start_s, end_s, steps and loads, each with joint and signed delivered force_n
(slider) or torque_nm (hinge). Ideal quasi-static transmission excludes inertia and friction.
PLAN contains start_s, end_s, steps, optional max_depth and groups of left and right part arrays with minimum_m.
Checks closed solved f64 meshes on the inclusive grid, refining uncertain spans. Exit 0 clear, 1 violation or unresolved, 2 error.
Use --motion CLIP.json --time S on render, preview, validate or export for a snapshot.
Use preview FILE --motion CLIP.json --frames N --out NEW_DIRECTORY for PNG frames at i*duration/N.
Windowed preview --motion CLIP.json plays the clip. Space pauses, arrows step, Home resets time.
Build --target game --motion CLIP.json exports the visual channels. Collision and socket nodes remain at rest.";
const RENDER: &str = "axiom render FILE --out IMAGE.png [--set key=value] [--json]
--width 640 --height 480 --samples 16 --bounces 4 --seed 0
--view studio|front|left|right|back|top|quad   quad uses even dimensions
--azimuth 24 --elevation 17 --fov 30   degrees, configure after --view
--exposure 0   stops in [-12,12]     --aperture 0   lens radius in [0,0.15] scene extents
--studio 1    light multiplier in [0,100]     --no-floor   --denoise
--adaptive 0..1   relative error target (0 disables), --min-samples 16
--progressive N   write intermediate PNG snapshots every N samples, up to 64
preview FILE [--out IMAGE.png | --frames N]   GPU, 1 or 4 samples. Without --out opens an interactive window.
--motion CLIP.json --time S   pose at seconds, omit --time in windowed preview for playback. See axiom spec motion.
Glass uses glass(slot,ior[,r,g,b,distance]). Patterns use wood|marble|stone|checker(slot,scale,r,g,b) after finish.
Output .png for display or .pfm for linear HDR beauty
--pass beauty|albedo|normals|depth|ao|object|material|roughness|position|silhouette
Limits: 8..4096 per side, 4 MP, 1..4096 samples, 1..32 bounces, <= 2^31 pixel-sample-bounces.
Use finish(slot,r,g,b,roughness,metallic[,emission]) in source. Colors are linear.
ID passes use pixel centers. RGB carries low, middle, high bytes of a 24-bit ID.";
fn read_limited(file: &str, limit: usize) -> Result<String, Value> {
    let mut text = String::new();
    fs::File::open(file)
        .map_err(io_error)?
        .take((limit + 1) as u64)
        .read_to_string(&mut text)
        .map_err(io_error)?;
    if text.len() > limit {
        return Err(error("LIMIT", format!("input exceeds {limit} bytes")));
    }
    Ok(text)
}
fn world(args: &[String]) -> Result<(Value, String, bool), Value> {
    use axiom_world::{
        grammar::Grammar,
        village::{self, Village},
    };
    let mut iter = args.iter().map(String::as_str);
    let mut flags = std::collections::BTreeMap::new();
    let mut seeds = [None; 4];
    let usage = || error("USAGE", axiom_world::SPEC);
    while let Some(flag) = iter.next() {
        let val = iter.next().ok_or_else(usage)?;
        if flag == "--district" {
            let (name, num) = val.split_once('=').ok_or_else(usage)?;
            let i = village::NAMES
                .iter()
                .position(|&n| n == name)
                .ok_or_else(usage)?;
            if seeds[i]
                .replace(num.parse().map_err(|_| usage())?)
                .is_some()
            {
                return Err(usage());
            }
        } else if flags.insert(flag, val).is_some() {
            return Err(usage());
        }
    }
    let dest = Path::new(flags.remove("--out").ok_or_else(usage)?);
    if dest.extension().and_then(|e| e.to_str()) != Some("ax") {
        return Err(error("FORMAT", "world output requires .ax"));
    }
    let fail = |e: String| error("WORLD", e);
    let (program, mut report) = if let Some(file) = flags.remove("--reroll") {
        if !flags.is_empty() {
            return Err(usage());
        }
        village::reroll(&read_limited(file, MAX_BYTES)?, seeds).map_err(fail)?
    } else {
        let seed = flags
            .remove("--seed")
            .unwrap_or("47")
            .parse()
            .map_err(|_| usage())?;
        let trees = flags
            .remove("--trees")
            .map(str::parse)
            .transpose()
            .map_err(|_| usage())?;
        match flags.remove("--preset").unwrap_or("lakeside") {
            "village" => {
                let erosion = flags
                    .remove("--erosion")
                    .unwrap_or("5")
                    .parse()
                    .map_err(|_| usage())?;
                let file = flags.remove("--rules");
                if !flags.is_empty() {
                    return Err(usage());
                }
                let rules = file.map(|p| read_limited(p, 65536)).transpose()?;
                let grammar =
                    Grammar::parse(rules.as_deref().unwrap_or(village::RULES)).map_err(fail)?;
                Village {
                    seed,
                    trees: trees.unwrap_or(96),
                    erosion,
                    grammar,
                }
                .generate(seeds)
                .map_err(fail)?
            }
            "forest" if flags.is_empty() && seeds.iter().all(Option::is_none) => {
                axiom_world::forest(seed, trees.unwrap_or(2000)).map_err(fail)?
            }
            "lakeside" if seeds.iter().all(Option::is_none) => {
                let cabins = flags
                    .remove("--cabins")
                    .unwrap_or("2")
                    .parse()
                    .map_err(|_| usage())?;
                if !flags.is_empty() {
                    return Err(usage());
                }
                let trees = trees.unwrap_or(24);
                let generated = axiom_world::generate(axiom_world::Options {
                    seed,
                    trees,
                    cabins,
                })
                .map_err(fail)?;
                (
                    generated.program,
                    json!({"seed":seed,"cabins":cabins,"trees":trees,"terrain_control_heights_m":generated.heights,"tree_sites_m":generated.sites}),
                )
            }
            _ => return Err(usage()),
        }
    };
    let model = axiom_language::Session::new(&program).map_err(|e| json!(e))?;
    let evaluated = model.current();
    let count: usize = evaluated
        .parts
        .iter()
        .map(|p| p.mesh.triangles().len())
        .sum();
    write_new(dest, program.as_bytes())?;
    report["command"] = json!("world");
    report["status"] = json!("generated");
    report["parts"] = json!(evaluated.parts.len());
    report["triangles"] = json!(count);
    report["output"] = json!({"path":dest,"bytes":program.len()});
    Ok((
        report,
        format!(
            "Wrote {} with {} parts and {count} triangles.",
            dest.display(),
            evaluated.parts.len()
        ),
        true,
    ))
}
fn run(
    args: &[String],
    structured: bool,
    parsed: Option<axiom_language::Program>,
) -> Result<(Value, String, bool), Value> {
    #[cfg(not(feature = "desktop"))]
    if matches!(args.first().map(String::as_str), Some("preview" | "serve")) {
        return Err(error(
            "FEATURE",
            "GPU preview and the agent server require the desktop feature",
        ));
    }
    if args.first().is_some_and(|s| s == "spindle") {
        return rotor::run_spindle(&args[1..]);
    }
    if args.first().is_some_and(|s| s == "lifecycle") {
        return rotor::run_lifecycle(&args[1..]);
    }
    if args.first().is_some_and(|s| s == "rotor") {
        return rotor::run(&args[1..]);
    }
    if args.first().is_some_and(|s| s == "resonator") {
        return resonator::run(&args[1..]);
    }
    if args.first().is_some_and(|s| s == "fitplan") {
        return fitplan::run(&args[1..]);
    }
    if args.first().is_some_and(|s| s == "preload") {
        return preload::run(&args[1..]);
    }
    if args.first().is_some_and(|s| s == "calibrate") {
        return calibrate::run(&args[1..]);
    }
    if args.first().is_some_and(|s| s == "removal") {
        return removal::run(&args[1..]);
    }
    if args.first().is_some_and(|s| s == "manufacture") {
        return manufacturing::run(&args[1..]);
    }
    if args.first().is_some_and(|s| s == "breakaway") {
        return breakaway::run(&args[1..]);
    }
    if args.first().is_some_and(|s| s == "retention") {
        return retention::run(&args[1..]);
    }
    if args.first().is_some_and(|s| s == "design") {
        return design::run(&args[1..]);
    }
    if args.first().is_some_and(|s| s == "segment") {
        return infer::segment(&args[1..]);
    }
    if args.first().is_some_and(|s| s == "infer-housing") {
        return infer::housing(&args[1..]);
    }
    if args.first().is_some_and(|s| s == "infer-plate") {
        return infer::plate(&args[1..]);
    }
    if args.first().is_some_and(|s| s == "infer-recess") {
        return infer::recess(&args[1..]);
    }
    if args.first().is_some_and(|s| s == "infer") {
        return infer::run(&args[1..]);
    }
    if args.first().is_some_and(|s| s == "world") {
        return world(&args[1..]);
    }
    if matches!(
        args.first().map(String::as_str),
        Some("simulate" | "flight" | "ik" | "transmit" | "sweep")
    ) {
        return motion::compute(args);
    }
    let args_source = args;
    let mut rest = args.iter().map(String::as_str);
    let mut args = vec![];
    let mut changes = vec![];
    let mut game = axiom_game::Options::default();
    let mut game_flags = false;
    let mut motion_path = None;
    let mut time = None::<f64>;
    let mut check_path = None;
    let mut game_target = false;
    let mut contacts = false;
    let mut budget = axiom_geometry::DEFAULT_SCAN_BUDGET;
    let mut render = axiom_render::Settings::default();
    let mut rendering = false;
    let mut progressive: Option<u32> = None;
    let mut frames: Option<u32> = None;

    while let Some(arg) = rest.next() {
        match arg {
            "--set" => changes.push(
                rest.next()
                    .and_then(|s| s.split_once('='))
                    .ok_or_else(|| error("USAGE", "expected --set name=value"))?,
            ),
            "--motion" | "--time" | "--check" => {
                let usage = || error("USAGE", MOTION);
                let val = rest.next().ok_or_else(usage)?;
                match arg {
                    "--motion" if motion_path.is_none() => motion_path = Some(val),
                    "--time" if time.is_none() => time = Some(val.parse().map_err(|_| usage())?),
                    "--check" if check_path.is_none() => check_path = Some(val),
                    _ => return Err(usage()),
                }
            }
            "--instances" => {
                game_flags = true;
                game.instances = true;
            }
            "--target" | "--max-error-mm" | "--triangles" | "--textures" | "--ao" | "--lods"
            | "--collision" | "--pivot" | "--socket" => {
                use axiom_game::Collision;
                let invalid = || {
                    error(
                        "USAGE",
                        format!("invalid or missing {arg}, see axiom spec game"),
                    )
                };
                let v = rest.next().ok_or_else(invalid)?;
                game_flags = true;
                match arg {
                    "--target" if v == "game" => game_target = true,
                    "--max-error-mm" => {
                        game.max_error_m = Some(v.parse::<f64>().map_err(|_| invalid())? / 1000.)
                    }
                    "--triangles" => game.triangles = v.parse().map_err(|_| invalid())?,
                    "--lods" => game.lods = v.parse().map_err(|_| invalid())?,
                    "--textures" => game.textures = v.parse().map_err(|_| invalid())?,
                    "--ao" => game.ao = v.parse().map_err(|_| invalid())?,
                    "--pivot" => game.pivot = v.into(),
                    "--collision" => {
                        game.collision = match v {
                            "none" => Collision::None,
                            "box" => Collision::Box,
                            "convex" => Collision::Convex,
                            "compound" => Collision::Compound,
                            "mesh" => Collision::Mesh,
                            _ => return Err(invalid()),
                        }
                    }
                    "--socket" => {
                        let (name, part) = v.split_once('=').ok_or_else(invalid)?;
                        game.sockets.push((name.into(), part.into()));
                    }
                    _ => return Err(invalid()),
                }
            }
            "--contacts" => contacts = true,
            "--budget" => {
                budget = rest
                    .next()
                    .and_then(|s| s.parse().ok())
                    .ok_or_else(|| error("USAGE", "expected nonnegative budget"))?
            }
            "--width" | "--height" | "--samples" | "--bounces" | "--seed" | "--view"
            | "--azimuth" | "--elevation" | "--exposure" | "--aperture" | "--studio" | "--fov"
            | "--adaptive" | "--min-samples" | "--progressive" | "--frames" | "--pass"
            | "--no-floor" | "--denoise" => {
                rendering = true;
                if arg == "--denoise" {
                    render.denoise = true;
                    continue;
                }
                if arg == "--no-floor" {
                    render.floor = false;
                    continue;
                }
                let invalid = || {
                    error(
                        "USAGE",
                        format!("bad or missing argument to {arg}, see axiom spec render"),
                    )
                };
                let v = rest.next().ok_or_else(invalid)?;
                macro_rules! value {
                    () => {
                        v.parse().map_err(|_| invalid())?
                    };
                }
                match arg {
                    "--adaptive" => render.adaptive = value!(),
                    "--min-samples" => render.min_samples = value!(),
                    "--progressive" => progressive = Some(value!()),
                    "--frames" => frames = Some(value!()),
                    "--width" => render.width = value!(),
                    "--height" => render.height = value!(),
                    "--samples" => render.samples = value!(),
                    "--bounces" => render.bounces = value!(),
                    "--seed" => render.seed = value!(),
                    "--exposure" => render.exposure = value!(),
                    "--aperture" => render.aperture = value!(),
                    "--azimuth" => render.azimuth = value!(),
                    "--elevation" => render.elevation = value!(),
                    "--fov" => render.fov = value!(),
                    "--studio" => render.studio = value!(),
                    "--pass" => render.pass = value!(),
                    "--view" => {
                        render.quad = v == "quad";
                        (render.azimuth, render.elevation) = match v {
                            "studio" | "quad" => (24., 17.),
                            "front" => (0., 0.),
                            "back" => (180., 0.),
                            "left" => (-90., 0.),
                            "right" => (90., 0.),
                            "top" => (0., 90.),
                            _ => return Err(invalid()),
                        }
                    }
                    _ => unreachable!(),
                }
            }
            _ => args.push(arg),
        }
    }
    let command = args.first().copied().unwrap_or("");
    if (command == "motion") != check_path.is_some()
        || (command == "motion" && (motion_path.is_none() || contacts))
        || time.is_some()
            && (motion_path.is_none()
                || !matches!(command, "render" | "preview" | "validate" | "export"))
        || motion_path.is_some()
            && !matches!(
                command,
                "motion" | "build" | "render" | "preview" | "validate" | "export"
            )
        || motion_path.is_some() && matches!(command, "validate" | "export") && time.is_none()
    {
        return Err(error("USAGE", MOTION));
    }
    if game_flags && args.first() != Some(&"build")
        || args.first() == Some(&"build") && !game_target
    {
        return Err(error("USAGE", axiom_game::SPEC));
    }
    let preview = args.first() == Some(&"preview");
    #[cfg(not(feature = "desktop"))]
    if preview {
        return Err(error("FEATURE", "GPU preview requires the desktop feature"));
    }
    if preview {
        render.bounces = 10;
        if !args_source.iter().any(|s| s == "--samples") {
            render.samples = 1;
        }
    }
    if preview
        && args_source.iter().any(|s| {
            matches!(
                s.as_str(),
                "--bounces"
                    | "--progressive"
                    | "--seed"
                    | "--min-samples"
                    | "--adaptive"
                    | "--aperture"
                    | "--denoise"
            )
        })
    {
        return Err(error("USAGE", "CPU sampling controls require render"));
    }
    let sequence =
        frames.is_some() && preview && args.len() == 4 && motion_path.is_some() && time.is_none();
    if frames.is_some() && !sequence && (!preview || args.len() != 2 || time.is_some()) {
        return Err(error(
            "USAGE",
            "--frames needs a window or an animated preview directory without --time",
        ));
    }
    if !preview && rendering && args.first() != Some(&"render") {
        return Err(error("USAGE", "render options require render"));
    }
    let (cmd, file, output) = match args.as_slice() {
        ["spec", "inverse"] => return Ok((json!({"spec":infer::SPEC}), infer::SPEC.into(), true)),
        ["spec", "spindle"] => {
            return Ok((json!({"spec":rotor::SPINDLE}), rotor::SPINDLE.into(), true));
        }
        ["spec", "lifecycle"] => {
            return Ok((
                json!({"spec":rotor::LIFE_SPEC}),
                rotor::LIFE_SPEC.into(),
                true,
            ));
        }
        ["spec", "rotor"] => return Ok((json!({"spec":rotor::SPEC}), rotor::SPEC.into(), true)),
        ["spec", "resonator"] => {
            return Ok((
                json!({"spec":resonator::SPEC}),
                resonator::SPEC.into(),
                true,
            ));
        }
        ["spec", "fitplan"] => {
            return Ok((json!({"spec":fitplan::SPEC}), fitplan::SPEC.into(), true));
        }
        ["spec", "preload"] => {
            return Ok((json!({"spec":preload::SPEC}), preload::SPEC.into(), true));
        }
        ["spec", "calibrate"] => {
            return Ok((
                json!({"spec":calibrate::SPEC}),
                calibrate::SPEC.into(),
                true,
            ));
        }
        ["spec", "removal"] => {
            return Ok((json!({"spec":removal::SPEC}), removal::SPEC.into(), true));
        }
        ["spec", "manufacture"] => {
            return Ok((
                json!({"spec":manufacturing::SPEC}),
                manufacturing::SPEC.into(),
                true,
            ));
        }
        ["spec", "breakaway"] => {
            return Ok((
                json!({"spec":breakaway::SPEC}),
                breakaway::SPEC.into(),
                true,
            ));
        }
        ["spec", "retention"] => {
            return Ok((
                json!({"spec":retention::SPEC}),
                retention::SPEC.into(),
                true,
            ));
        }
        ["spec", "design"] => return Ok((json!({"spec":design::SPEC}), design::SPEC.into(), true)),
        ["spec", "dynamics"] => {
            return Ok((json!({"spec":motion::SPEC}), motion::SPEC.into(), true));
        }
        ["spec", "motion"] => return Ok((json!({"spec":MOTION}), MOTION.into(), true)),
        ["spec", "world"] => {
            return Ok((
                json!({"spec":axiom_world::SPEC}),
                axiom_world::SPEC.into(),
                true,
            ));
        }
        ["spec", "game"] => {
            return Ok((
                json!({"spec":axiom_game::SPEC}),
                axiom_game::SPEC.into(),
                true,
            ));
        }
        ["spec", "render"] => return Ok((json!({"spec":RENDER}), RENDER.into(), true)),
        ["spec", "constraints"] => {
            let s = axiom_language::CONSTRAINTS;
            return Ok((json!({"spec":s}), s.to_owned(), true));
        }
        ["spec"] | ["spec", "geometry"] => {
            return Ok((json!({"spec":SPEC}), SPEC.to_owned(), true));
        }
        ["--help"] | ["-h"] => {
            let help = if cfg!(feature = "desktop") {
                HELP.to_owned()
            } else {
                HELP.replace(" | preview FILE [--out IMAGE.png] | serve", "")
            };
            return Ok((json!({"usage":help}), help, true));
        }
        ["--version"] => {
            return Ok((
                json!({"version":env!("CARGO_PKG_VERSION")}),
                env!("CARGO_PKG_VERSION").into(),
                true,
            ));
        }
        ["capabilities"] => {
            let c = json!({"version":env!("CARGO_PKG_VERSION"),"commands":["spec","eval","inspect","solve","validate","export","build","world","design","retention","breakaway","manufacture","removal","calibrate","preload","fitplan","resonator","rotor","lifecycle","spindle","infer","infer-recess","infer-plate","infer-housing","segment","motion","simulate","flight","ik","transmit","sweep","render","preview","serve"],"formats":["glb","obj","stl","png","pfm"],"design":design::SPEC,"retention":retention::SPEC,"breakaway":breakaway::SPEC,"manufacture":manufacturing::SPEC,"removal":removal::SPEC,"calibrate":calibrate::SPEC,"preload":preload::SPEC,"fitplan":fitplan::SPEC,"resonator":resonator::SPEC,"rotor":rotor::SPEC,"lifecycle":rotor::LIFE_SPEC,"spindle":rotor::SPINDLE,"game":axiom_game::SPEC,"world":axiom_world::SPEC,"motion":MOTION,"dynamics":motion::SPEC,"inverse":infer::SPEC,"renderer":RENDER,"validation":["topology","adaptive_intersections","shell_orientation","pair_proximity"],"spec":SPEC,"constraints":axiom_language::CONSTRAINTS,"options":["--set","--json","--contacts","--budget"]});
            #[cfg(not(feature = "desktop"))]
            let c = {
                let mut c = c;
                c["commands"]
                    .as_array_mut()
                    .unwrap()
                    .retain(|s| s != "preview" && s != "serve");
                c
            };
            return Ok((c.clone(), c.to_string(), true));
        }
        [
            c @ ("eval" | "inspect" | "validate" | "solve" | "preview" | "motion"),
            f,
        ] => (*c, *f, None),
        [
            c @ ("export" | "build" | "render" | "preview"),
            f,
            "--out",
            p,
        ] => (*c, *f, Some(Path::new(p))),
        _ => return Err(error("USAGE", HELP)),
    };
    let program = match parsed {
        Some(ir) => ir,
        None => common::parse(&common::read_source(file)?)?,
    };
    let evaluation = program.evaluate_with(&changes).map_err(|e| json!(e))?;
    let motion_error = |e: String| error("MOTION", e);
    let clip = motion_path
        .map(|file| axiom_motion::Clip::parse(&read_limited(file, 65536)?).map_err(motion_error))
        .transpose()?;
    let timeline = clip
        .as_ref()
        .filter(|_| cmd != "build")
        .map(|c| c.bind(&evaluation.parts))
        .transpose()
        .map_err(motion_error)?;
    if let (Some(plan), Some(tl)) = (check_path, timeline.as_ref()) {
        let plan = axiom_motion::Plan::parse(&read_limited(plan, 65536)?).map_err(motion_error)?;
        let start = std::time::Instant::now();
        let audit = tl.check(&plan, budget).map_err(motion_error)?;
        let elapsed = start.elapsed().as_secs_f64();
        let ok = audit.verdict == axiom_motion::Verdict::Clear;
        let closest = audit
            .pairs
            .iter()
            .min_by(|a, b| {
                a.closest
                    .solid_distance_m
                    .total_cmp(&b.closest.solid_distance_m)
            })
            .unwrap();
        let mut text = format!(
            "{} {:?}. {} pairs, {} samples. Smallest observed distance {:.9} m for {} / {} at {:.9} s.",
            tl.name,
            audit.verdict,
            audit.pairs.len(),
            audit.pair_samples,
            closest.closest.solid_distance_m,
            closest.a,
            closest.b,
            closest.witness_time_s
        );
        for p in audit
            .pairs
            .iter()
            .filter(|p| p.verdict != axiom_motion::Verdict::Clear)
        {
            text += &format!(
                "\n{} / {} {:?}, required {:.9} m, observed {:.9} m at {:.9} s, first observed violation {:?}, first unresolved span {:?}",
                p.a,
                p.b,
                p.verdict,
                p.minimum_m,
                p.closest.solid_distance_m,
                p.witness_time_s,
                p.first_observed_violation_s,
                p.first_unresolved_s
            );
        }
        return Ok((
            json!({"command":"motion","status":audit.verdict,"clip":tl.name,"duration_s":tl.duration(),"method":"f64 solid proximity, uniform samples and adaptive speed bounds","unchecked":["unlisted pairs","penetration depth","rounded runtime animation"],"check":audit,"seconds":elapsed,"overrides":changes}),
            text,
            ok,
        ));
    }
    let live = preview && (output.is_none() || sequence) && time.is_none() && timeline.is_some();
    let posed = timeline
        .as_ref()
        .filter(|_| !live)
        .map(|tl| tl.pose(time.unwrap_or(0.)))
        .transpose()
        .map_err(motion_error)?;
    let parts = posed.as_ref().unwrap_or(&evaluation.parts);
    let mut objects = Vec::with_capacity(parts.len());
    let mut passes = true;
    let mut empty_count = 0;
    let mut total = 0;
    let mut summary = String::new();
    for p in parts {
        let r = p.mesh.inspect();
        let scan = p.mesh.intersection_scan(budget);
        let shells = if r.watertight && scan.complete && scan.suspect_pairs == 0 {
            p.mesh.shell_report(budget)
        } else {
            Err("requires a closed non-intersecting mesh".to_string())
        };
        let ok = r.passes_basic_checks
            && shells
                .as_ref()
                .is_ok_and(|s| s.iter().all(|x| x.orientation_ok));
        if r.triangles == 0 {
            empty_count += 1
        } else {
            passes &= ok;
        }
        total += r.triangles;
        if !structured {
            summary += &format!(
                "{}  {} triangles  {} shells  genus {}  area {:.8} m²  signed volume {:.9} m³  {}\n",
                p.name,
                r.triangles,
                r.components,
                r.genus
                    .map_or_else(|| "undefined".into(), |g| g.to_string()),
                r.area,
                r.signed_volume,
                if r.triangles == 0 {
                    "empty"
                } else if ok {
                    "pass"
                } else {
                    "FAIL"
                }
            );
        }
        let mut item = json!(r);
        item["intersection_screen"] = json!(scan);
        match shells {
            Ok(s) => {
                item["shell_count"] = json!(s.len());
                item["misoriented_shells"] = json!(s.iter().filter(|x| !x.orientation_ok).count());
                if cmd == "inspect" {
                    item["shells"] = json!(s)
                }
            }
            Err(e) => item["shell_diagnostic"] = json!(e),
        }
        if let Some(tags) = p.mesh.labels() {
            let mut counts = std::collections::BTreeMap::new();
            for tag in tags {
                *counts.entry(tag.material).or_insert(0usize) += 1
            }
            item["material_triangles"] = json!(counts);
        }
        if !ok && r.triangles > 0 {
            summary += &format!(
                "{} suspect triangle pairs, scan complete: {}. See --json for locations.\n",
                scan.suspect_pairs, scan.complete
            );
        }
        item["name"] = json!(p.name);
        if matches!(cmd, "solve" | "inspect") {
            item["entity"] = json!(evaluation.scene.entities[&p.name]);
        }
        if let Some(v) = r.first_problem_vertex {
            item["problem_location_m"] = json!(p.mesh.positions()[v as usize])
        }
        objects.push(item);
    }
    let mut result = json!({"command":cmd,"units":"m","axis_up":"Y","triangles":total,
        "status":if !passes{"failed_screen"}else if empty_count==parts.len(){"empty"}else if empty_count>0{"contains_empty"}else{"passed_screen"},
        "unchecked":["part_collisions","wall_thickness"]});
    result["parts"] = Value::Array(objects);
    if let Some(tl) = timeline.as_ref() {
        result["motion"] = json!({"clip":tl.name,"duration_s":tl.duration(),"time_s":if live{None}else{Some(time.unwrap_or(0.))},"playback":live,"solver_scope":"rest pose only"});
        if tl.linkage_count() > 0 {
            result["motion"]["solver_scope"] =
                json!("rest assembly plus native planar closure at each requested time");
            result["motion"]["linkages"] = json!(tl.linkage_count());
            if !live {
                result["motion"]["joint_degrees_or_metres"] =
                    json!(tl.joint_values(time.unwrap_or(0.)).map_err(motion_error)?);
            }
        }
    }
    result["booleans"] = json!(evaluation.booleans);
    if !evaluation.conversions.is_empty() {
        result["conversions"] = json!(evaluation.conversions);
        for (name, steps) in &evaluation.conversions {
            for step in steps {
                summary += &format!(
                    "{name}  {}  {} triangles  tolerance {:.5e} m  bound {:.5e} m ({})\n",
                    step.method, step.triangles, step.tolerance_m, step.bound_m, step.bound_scope
                );
            }
        }
    }
    result["finishes"] = json!(evaluation.finishes);
    result["overrides"] = json!(
        changes
            .into_iter()
            .collect::<std::collections::BTreeMap<_, _>>()
    );
    let solve = &evaluation.scene.solve;
    if cmd == "solve" || cmd == "inspect" || !evaluation.scene.constraints.is_empty() {
        result["solver"] = json!(solve);
        result["rotation"] = json!(evaluation.scene.rotation);
        let r = &evaluation.scene.rotation;
        if r.variables > 0 || !r.residuals_rad.is_empty() {
            summary += &format!(
                "Rotation rank {}/{}, {} free angular coordinates, max error {:.3e} rad\n",
                r.rank, r.variables, r.degrees_of_freedom, r.max_error_rad
            );
        }
        result["clearances"] = json!(evaluation.scene.clearances);
        if !evaluation.scene.clearances.is_empty() {
            summary += &format!(
                "Verified {} surface clearances\n",
                evaluation.scene.clearances.len()
            );
        }
        summary += &format!(
            "Solver converged in {} iteration(s), {} free translation coordinates, max hard residual {:.3e} m\n",
            solve.iterations, solve.degrees_of_freedom, solve.max_hard_error_m
        );
    }
    if matches!(cmd, "solve" | "inspect") {
        result["groups"] = json!(
            evaluation
                .scene
                .entities
                .values()
                .filter(|e| e.group)
                .collect::<Vec<_>>()
        );
        result["constraints"] = json!(evaluation.scene.constraints);
        result["bindings"] = json!(evaluation.bindings);
        result["profile"] = json!(evaluation.profile);
    }
    if contacts && passes && empty_count == 0 {
        let trees = parts
            .iter()
            .map(|p| axiom_geometry::Bvh::new(&p.mesh))
            .collect::<Vec<_>>();
        let mut remaining = budget;
        let mut pairs = vec![];
        let mut incomplete = None;
        'outer: for (i, tree) in trees.iter().enumerate() {
            for j in i + 1..trees.len() {
                if pairs.len() >= 10000 {
                    incomplete = Some("pair report limit reached".to_owned());
                    break 'outer;
                }
                match tree.proximity(&trees[j], remaining) {
                    Ok(d) => {
                        remaining -= d.work;
                        pairs.push(json!({"a":parts[i].name,"b":parts[j].name,"query":d}));
                    }
                    Err(e) => {
                        incomplete = Some(e);
                        break 'outer;
                    }
                }
            }
        }
        let complete = incomplete.is_none();
        summary += &format!(
            "Proximity checked {} pairs, complete = {complete}\n",
            pairs.len()
        );
        result["contacts"] = json!({"pairs":pairs,"complete":complete,"reason":incomplete,"budget":budget,"work":budget-remaining});
        if complete {
            result["unchecked"] = json!(["penetration_depth", "wall_thickness"])
        } else {
            passes = false;
            result["status"] = json!("incomplete")
        }
    }
    if empty_count > 0 && matches!(cmd, "validate" | "export" | "build" | "render" | "preview") {
        passes = false;
        summary += "Empty outputs are not exportable solids.\n";
    }
    if !evaluation.booleans.is_empty() {
        summary += &format!(
            "CSG operations: {} (see --json for methods and tolerances)\n",
            evaluation.booleans.len()
        );
    }
    #[cfg(feature = "desktop")]
    if passes && cmd == "preview" && output.is_none() {
        let report = if live {
            axiom_gpu::play(
                timeline.as_ref().unwrap(),
                &evaluation.finishes,
                &render,
                frames,
            )
        } else {
            axiom_gpu::interactive(parts, &evaluation.finishes, &render, frames)
        }
        .map_err(|e| error("GPU", e))?;
        summary += &format!(
            "{} {} frames on {} in {:.3} s\n",
            report.backend, report.frames, report.adapter, report.seconds
        );
        result["preview"] = json!({"settings":render,"gpu":report,
        "object_ids":parts.iter().enumerate().map(|(i,p)|(i+1,&p.name)).collect::<std::collections::BTreeMap<_,_>>()});
    }
    #[cfg(feature = "desktop")]
    if passes && sequence {
        let path = output.unwrap();
        if path.extension().is_some() {
            return Err(error(
                "FORMAT",
                "sequence output needs a fresh directory without a file extension",
            ));
        }
        if path.exists() {
            return Err(error("IO", "choose an unused sequence directory"));
        }
        let tl = timeline.as_ref().unwrap();
        let mut bytes = 0;
        let started = std::time::Instant::now();
        let count = frames.unwrap();
        let report = axiom_gpu::sequence(tl, &evaluation.finishes, &render, count, |i, png| {
            if i == 0 {
                fs::create_dir(path).map_err(|e| e.to_string())?;
            }
            let out = path.join(format!("frame-{i:04}.png"));
            fs::File::create_new(&out)
                .and_then(|mut f| f.write_all(png))
                .map_err(|e| format!("frame {i}: {e}"))?;
            bytes += png.len();
            Ok(())
        })
        .map_err(|e| error("SEQUENCE", e))?;
        result["preview"] = json!({"settings":render,"gpu":report,"sequence_seconds":started.elapsed().as_secs_f64(),"step_s":tl.duration()/count as f64,"frame_pattern":"frame-%04d.png","end_exclusive_s":tl.duration()});
        result["output"] = json!({"path":path,"bytes":bytes});
        summary += &format!("Wrote {count} frames to {}\n", path.display());
    }
    if let Some(path) = output.filter(|_| passes && !sequence) {
        let ext = path.extension().and_then(|s| s.to_str());
        let (bytes, deviation) = if cmd == "build" {
            if ext != Some("glb") {
                return Err(error("FORMAT", "game builds require .glb"));
            }
            if path.exists() {
                return Err(error("IO", "choose an unused output name"));
            }
            let start = std::time::Instant::now();
            let asset = axiom_game::build_with_motion(
                parts,
                &evaluation.finishes,
                &game,
                clip.as_ref(),
                |lod| evaluation.scene.check_f32_clearance(lod).map(|_| ()),
            )
            .map_err(|e| error("GAME", e))?;
            let seconds = start.elapsed().as_secs_f64();
            for level in asset.report["levels"].as_array().unwrap() {
                summary += &format!(
                    "LOD{}  {} triangles, {} UV charts, {}px atlas\n",
                    level["scene"],
                    level["triangles"],
                    level["uv"]["islands"],
                    level["uv"]["resolution"]
                );
            }
            summary += &format!(
                "{} collision pieces, game build {seconds:.3} s\n",
                asset.report["collision"]["pieces"]
            );
            result["game"] = asset.report;
            result["game_seconds"] = json!(seconds);
            (asset.bytes, None)
        } else if cmd == "preview" {
            #[cfg(not(feature = "desktop"))]
            return Err(error("FEATURE", "GPU preview requires the desktop feature"));
            #[cfg(feature = "desktop")]
            {
                if ext != Some("png") {
                    return Err(error("FORMAT", "preview requires .png"));
                }
                if path.exists() {
                    return Err(error("IO", "choose an unused output name"));
                }
                let (png, report) = axiom_gpu::preview(parts, &evaluation.finishes, &render)
                    .map_err(|e| error("GPU", e))?;
                summary += &format!(
                    "{} GPU preview on {} in {:.3} s\n",
                    report.backend, report.adapter, report.seconds
                );
                result["preview"] = json!({"settings":render,"gpu":report,
        "object_ids":parts.iter().enumerate().map(|(i,p)|(i+1,&p.name)).collect::<std::collections::BTreeMap<_,_>>()});
                (png, None)
            }
        } else if cmd == "render" {
            if !matches!(ext, Some("png" | "pfm")) {
                return Err(error("FORMAT", "render requires a .png or .pfm file"));
            }
            if path.exists() {
                return Err(error("IO", "choose an unused output name"));
            }
            let start = std::time::Instant::now();
            let mut job = axiom_render::Progressive::new(parts, &evaluation.finishes, &render)
                .map_err(|e| error("RENDER", e))?;
            let batch = progressive.unwrap_or(render.samples);
            if batch == 0 || render.samples.div_ceil(batch) > 65 {
                return Err(error(
                    "USAGE",
                    "positive batch size with at most 64 intermediate frames required",
                ));
            }
            let mut checkpoints = vec![];
            let stats = loop {
                let stats = job.advance(batch).map_err(|e| error("RENDER", e))?;
                if stats.active == 0 {
                    break stats;
                }
                let dest = path.with_extension(format!("s{:04}.png", stats.max_spp));
                let png = job
                    .frame()
                    .and_then(|f| f.png())
                    .map_err(|e| error("IMAGE", e))?;
                write_new(&dest, &png)?;
                eprintln!(
                    "{} spp, {} pixels active, {}",
                    stats.max_spp,
                    stats.active,
                    dest.display()
                );
                checkpoints.push(json!({"path":dest,"stats":stats}));
            };
            let frame = job.frame().map_err(|e| error("RENDER", e))?;
            let elapsed = start.elapsed().as_secs_f64();
            let bytes = if ext == Some("png") {
                frame.png()
            } else {
                frame.pfm()
            }
            .map_err(|e| error("IMAGE", e))?;
            result["render"] = json!({"settings":render,"sampling":stats,"checkpoints":checkpoints,"seconds":elapsed,"threads":frame.threads,"world_center_m":frame.world_center,"world_scale_m":frame.world_scale_m,"object_ids":parts.iter().enumerate().map(|(i,p)|(i+1,&p.name)).collect::<std::collections::BTreeMap<_,_>>()});
            summary += &format!(
                "Rendered {}x{} {:?} in {:.3} s\n",
                frame.width, frame.height, render.pass, elapsed
            );
            (bytes, None)
        } else {
            let encoded = match ext {
                Some("glb") => {
                    result["rounded_clearances"] = json!(
                        evaluation
                            .scene
                            .check_f32_clearance(parts)
                            .map_err(|e| error("EXPORT_CLEARANCE", e))?
                    );
                    axiom_export::glb_with_finishes(parts, &evaluation.finishes)
                }
                Some("obj") => axiom_export::obj(parts),
                Some("stl") => axiom_export::stl(parts),
                _ => return Err(error("FORMAT", "use .glb, .obj or .stl")),
            }
            .map_err(|e| error("EXPORT", e))?;
            (encoded.bytes, Some(encoded.max_position_error_m))
        };
        write_new(path, &bytes)?;
        result["output"] = json!({"path":path,"bytes":bytes.len()});
        if !structured {
            summary += &format!("Wrote {} ({} bytes)\n", path.display(), bytes.len());
        }
        if cmd == "export" && ext == Some("stl") {
            result["output"]["units"] = json!("mm");
            result["output"]["axis_up"] = json!("Z");
            result["output"]["format"] = json!("binary_stl");
            if !structured {
                summary += "Binary STL in millimetres, Z up. Set the slicer to mm.\n";
            }
        }
        if let Some(d) = deviation {
            result["output"]["max_position_error_m"] = json!(d);
            if !structured {
                summary += &format!("Maximum position error {d:.3e} m\n");
            }
        }
    }
    if !structured {
        summary += if passes {
            "Per-mesh checks passed for nonempty outputs. Wall thickness unchecked."
        } else {
            "Validation failed or incomplete. See --json for diagnostics."
        };
    }
    Ok((result, summary, passes))
}

fn main() -> ExitCode {
    let mut args: Vec<_> = env::args().skip(1).collect();
    #[cfg(feature = "desktop")]
    if args == ["serve"] {
        return match axiom_agent::serve(std::io::stdin().lock(), std::io::stdout()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("MCP transport error {e}");
                ExitCode::FAILURE
            }
        };
    }
    let structured = args.iter().any(|s| s == "--json");
    args.retain(|s| s != "--json");
    let mut parsed = None;
    match standalone::request(&args, structured, false, &mut parsed) {
        Ok(Some(data)) => {
            println!("{data}");
            return ExitCode::SUCCESS;
        }
        Ok(None) => (),
        Err(e) => return failure(e, structured),
    }
    match run(&args, structured, parsed.and_then(|(_, ir)| ir)) {
        Ok((data, summary, passed)) => {
            if structured {
                println!("{data}")
            } else {
                println!("{summary}")
            }
            if passed {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        Err(e) => failure(e, structured),
    }
}
