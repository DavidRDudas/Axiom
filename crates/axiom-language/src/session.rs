use super::*;
use std::sync::Arc;

fn linkage_value(span: Span, name: &str, args: &[Value]) -> Result<Value> {
    use axiom_scene::linkage::{Branch, ClosureError, four_bar, slider_crank};
    let units = |message: String| span.error("TYPE", message);
    if name == "yoke_position" {
        let [radius, angle] = args else {
            return Err(units("expected crank radius and angle".into()));
        };
        let x = axiom_scene::linkage::yoke_position(
            radius.length().map_err(units)?,
            angle.angle().map_err(units)?,
        )
        .map_err(|_| {
            span.error(
                "LINKAGE_INVALID",
                "expected a positive crank radius and finite angle",
            )
        })?;
        return Ok(Value::Num(Number(x, Unit::Length)));
    }
    let slider = matches!(name, "slider_position" | "slider_rod");
    if args.len() != if slider { 5 } else { 6 } {
        return Err(span.error("TYPE", "wrong number of linkage arguments"));
    }
    let side = &args[args.len() - 1];
    let branch = match side.scalar().map_err(units)? {
        1. => Branch::Left,
        -1. => Branch::Right,
        _ => return Err(span.error("LINKAGE_BRANCH", "choose branch 1 or -1")),
    };
    let failure = |error| match error {
        ClosureError::Invalid => span.error(
            "LINKAGE_INVALID",
            "use positive link lengths and finite inputs",
        ),
        ClosureError::Unreachable => span.error(
            "LINKAGE_UNREACHABLE",
            "the links cannot close at this drive angle",
        ),
        ClosureError::Singular => span.error(
            "LINKAGE_SINGULAR",
            "the branches are indistinguishable here, change the drive angle or lengths",
        ),
        ClosureError::Precision => span.error(
            "LINKAGE_PRECISION",
            "the linkage is poorly scaled for reliable closure",
        ),
    };
    if slider {
        let [crank, rod, offset, drive, _] = args else {
            return Err(span.error("TYPE", "expected crank, rod, offset, drive and branch"));
        };
        let p = slider_crank(
            crank.length().map_err(units)?,
            rod.length().map_err(units)?,
            offset.length().map_err(units)?,
            drive.angle().map_err(units)?,
            branch == Branch::Left,
        )
        .map_err(failure)?;
        return Ok(Value::Num(if name == "slider_position" {
            Number(p.position_m, Unit::Length)
        } else {
            Number(p.rod_angle, Unit::Angle)
        }));
    }
    let [ground, crank, bar, rocker, drive, _] = args else {
        return Err(span.error(
            "TYPE",
            "expected ground, crank, coupler, rocker, drive and branch",
        ));
    };
    let pose = four_bar(
        ground.length().map_err(units)?,
        crank.length().map_err(units)?,
        bar.length().map_err(units)?,
        rocker.length().map_err(units)?,
        drive.angle().map_err(units)?,
        branch,
    )
    .map_err(failure)?;
    let angle = if name == "fourbar_coupler" {
        pose.coupler
    } else {
        pose.rocker
    };
    Ok(Value::Num(Number(angle, Unit::Angle)))
}

fn finish(palette: &mut geo::Palette, name: &str, args: &[Value]) -> Check<()> {
    let slot = args.first().ok_or("missing material slot")?.scalar()?;
    if slot != (slot as u32) as f64 {
        return Err("expected a nonnegative integer slot".into());
    }
    let slot = slot as u32;
    if name == "glass" {
        let (tint, distance_m) = match args {
            [_, _] => (Point::ONE, 1.),
            [_, _, r, g, b, d] => (
                Point::new(r.scalar()?, g.scalar()?, b.scalar()?),
                d.length()?,
            ),
            _ => return Err("expected glass(slot,ior[,r,g,b,distance])".into()),
        };
        let glass = geo::Glass {
            ior: args[1].scalar()?,
            tint,
            distance_m,
        };
        if !glass.valid() || palette.contains_key(&slot) {
            return Err(
                "use a unique slot, IOR 1..4, transmission channels in (0,1] and positive distance"
                    .into(),
            );
        }
        palette.insert(
            slot,
            geo::Surface {
                glass: Some(glass),
                texture: None,
                color: Point::ONE,
                roughness: 0.,
                metallic: 0.,
                emission: 0.,
            },
        );
    } else {
        let [_, size, r, g, b] = args else {
            return Err("expected pattern(slot,scale,r,g,b)".into());
        };
        let s = palette
            .get_mut(&slot)
            .ok_or("declare finish(slot,...) before its pattern")?;
        if s.texture.is_some() {
            return Err("only one pattern per finish".into());
        }
        use geo::Pattern::*;
        let kind = match name {
            "wood" => Wood,
            "marble" => Marble,
            "stone" => Stone,
            _ => Checker,
        };
        s.texture = Some(geo::Texture {
            kind,
            scale_m: size.length()?,
            second: Point::new(r.scalar()?, g.scalar()?, b.scalar()?),
        });
        if !s.valid() {
            return Err(
                "pattern needs opaque nonemissive finish, positive scale and RGB in 0..1".into(),
            );
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
pub struct Binding {
    pub span: Span,
    pub parameter: bool,
    pub dependencies: Vec<String>,
    pub operations: Vec<String>,
    pub value: Option<f64>,
    pub unit: Option<&'static str>,
    pub triangles: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field_metric: Option<axiom_field::Metric>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Profile {
    #[cfg(feature = "assembly-timing")]
    #[serde(skip)]
    pub timing: SessionTiming,
    pub reused: Vec<String>,
    pub rebuilt: Vec<String>,
    pub generated_triangles: usize,
    pub reused_geometry_calls: usize,
    pub reused_placements: usize,
    pub reused_validations: usize,
    pub reused_solver_components: usize,
    pub rotation_components: usize,
    pub reused_rotation_components: usize,
    pub reused_rotation_steps: usize,
}

#[cfg(feature = "assembly-timing")]
#[derive(Clone, Debug, Default, Serialize)]
pub struct SessionTiming {
    pub parse_us: u128,
    pub declarations_us: u128,
    #[serde(flatten)]
    pub scene: axiom_scene::SceneTiming,
    pub validate_us: u128,
}

#[derive(Debug, Clone)]
pub struct Evaluation {
    pub conversions: BTreeMap<String, Vec<axiom_field::Conversion>>,
    pub finishes: geo::Palette,
    pub parts: Vec<Part>,
    pub booleans: Vec<axiom_csg::Info>,
    pub scene: axiom_scene::Scene,
    pub bindings: BTreeMap<String, Binding>,
    pub profile: Profile,
}

struct Entry {
    cache: BTreeMap<usize, GeometryCall>,
    value: Value,
    operations: Vec<axiom_csg::Info>,
    reports: Vec<axiom_field::Conversion>,
    work: usize,
}

struct GeometryCall {
    arguments: Vec<Value>,
    result: Value,
    reports: Vec<axiom_field::Conversion>,
    booleans: Vec<axiom_csg::Info>,
}
impl GeometryCall {
    fn matches(&self, args: &[Value]) -> bool {
        args.len() == self.arguments.len()
            && args.iter().zip(&self.arguments).all(|(a, b)| match (a, b) {
                (Value::Num(x), Value::Num(y)) => x == y,
                (Value::Field(x), Value::Field(y)) => x.shares_expression(y),
                (Value::Shape(x), Value::Shape(y)) => {
                    x.shares_geometry(y) && x.labels() == y.labels()
                }
                _ => false,
            })
    }
}

struct Snapshot {
    scene_cache: axiom_scene::SceneCache,
    values: BTreeMap<String, Arc<Entry>>,
    overrides: BTreeMap<String, Number>,
    output: Evaluation,
}

/// A session owns one parsed model. Parameter batches are published after solving and validation.
pub struct Session {
    program: Program,
    projections: axiom_scene::ProjectionStores,
    current: Arc<Snapshot>,
    history: Vec<Arc<Snapshot>>,
    future: Vec<Arc<Snapshot>>,
    last_was_undo: bool,
    checkpoints: BTreeMap<String, (u64, Arc<Snapshot>)>,
    revision: u64,
}
impl Session {
    pub fn new(src: &str) -> Result<Self> {
        Self::with_settings(src, &[])
    }
    pub fn with_settings(src: &str, changes: &[(&str, &str)]) -> Result<Self> {
        #[cfg(feature = "assembly-timing")]
        let start = std::time::Instant::now();
        let program = parse(src)?;
        #[cfg(feature = "assembly-timing")]
        let parse_us = start.elapsed().as_micros();
        let mut current = program.build(program.settings(changes)?, None, true)?;
        #[cfg(feature = "assembly-timing")]
        {
            current.output.profile.timing.parse_us = parse_us;
        }
        current.validate(None)?;
        Ok(Self {
            program,
            projections: current.scene_cache.take_projections(),
            current: Arc::new(current),
            checkpoints: BTreeMap::new(),
            history: vec![],
            future: vec![],
            last_was_undo: false,
            revision: 0,
        })
    }
    pub fn current(&self) -> &Evaluation {
        &self.current.output
    }
    /// State immediately before the last successful revision, including
    /// undo, redo or checkpoint restoration. Failed changes leave it intact.
    pub fn previous(&self) -> Option<&Evaluation> {
        let states = if self.last_was_undo {
            &self.future
        } else {
            &self.history
        };
        states.last().map(|state| &state.output)
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    /// Charged storage for both projection stores, shared across all revisions.
    pub fn projection_bytes(&self) -> usize {
        self.projections.charged_bytes()
    }
    pub fn edit(&mut self, changes: &[(&str, &str)]) -> Result<&Evaluation> {
        let mut overrides = self.current.overrides.clone();
        overrides.extend(self.program.settings(changes)?);
        let mut next =
            self.program
                .build(overrides, Some((&self.current, &self.projections)), true)?;
        next.validate(Some(&self.current.output))?;
        // Neither the store nor its recency order changes on failed edits.
        self.projections = next.scene_cache.take_projections();
        self.publish(Arc::new(next));
        Ok(self.current())
    }
    fn publish(&mut self, next: Arc<Snapshot>) {
        self.history
            .push(std::mem::replace(&mut self.current, next));
        if self.history.len() > 16 {
            self.history.remove(0);
        }
        self.future.clear();
        self.last_was_undo = false;
        self.revision += 1;
    }
    /// Pin an immutable, validated snapshot. Names and history are scoped to this program.
    pub fn save_checkpoint(&mut self, name: &str) -> Result<()> {
        if name.trim().is_empty() || name.chars().count() > 64 || name.chars().any(char::is_control)
        {
            return Err(Span::START.error("CHECKPOINT_NAME", "use 1..64 visible characters"));
        }
        if self.checkpoints.contains_key(name) {
            return Err(Span::START.error("CHECKPOINT_EXISTS", "checkpoint name already in use"));
        }
        if self.checkpoints.len() >= 8 {
            return Err(Span::START.error(
                "CHECKPOINT_LIMIT",
                "release a checkpoint before saving another",
            ));
        }
        self.checkpoints
            .insert(name.to_owned(), (self.revision, self.current.clone()));
        Ok(())
    }
    pub fn checkpoints(&self) -> impl Iterator<Item = (&str, u64)> {
        self.checkpoints
            .iter()
            .map(|(name, (rev, _))| (name.as_str(), *rev))
    }
    pub fn checkpoint(&self, name: &str) -> Option<(u64, &Evaluation)> {
        self.checkpoints
            .get(name)
            .map(|(rev, state)| (*rev, &state.output))
    }
    pub fn remove_checkpoint(&mut self, name: &str) -> bool {
        self.checkpoints.remove(name).is_some()
    }
    /// Restoring is a fresh publication, so it is undoable and invalidates redo.
    pub fn restore_checkpoint(&mut self, name: &str) -> Result<&Evaluation> {
        let (_, snapshot) = self.checkpoints.get(name).ok_or_else(|| {
            Span::START.error("UNKNOWN_CHECKPOINT", format!("unknown checkpoint {name}"))
        })?;
        self.publish(snapshot.clone());
        Ok(self.current())
    }
    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.history.pop() else {
            return false;
        };
        self.future.push(std::mem::replace(&mut self.current, prev));
        self.last_was_undo = true;
        self.revision += 1;
        true
    }
    pub fn redo(&mut self) -> bool {
        let Some(next) = self.future.pop() else {
            return false;
        };
        self.history
            .push(std::mem::replace(&mut self.current, next));
        self.last_was_undo = false;
        self.revision += 1;
        true
    }
}

impl Snapshot {
    fn validate(&mut self, prev: Option<&Evaluation>) -> Result<()> {
        #[cfg(feature = "assembly-timing")]
        let start = std::time::Instant::now();
        self.output.profile.reused_validations = validate(&self.output, prev)?;
        #[cfg(feature = "assembly-timing")]
        {
            self.output.profile.timing.validate_us = start.elapsed().as_micros();
        }
        Ok(())
    }
}

fn validate(out: &Evaluation, prev: Option<&Evaluation>) -> Result<usize> {
    let mut reused = 0;
    for (i, part) in out.parts.iter().enumerate() {
        if prev.is_some_and(|old| part.mesh.is_exact_translation_of(&old.parts[i].mesh)) {
            reused += 1;
            continue;
        }
        let span = out.bindings[&part.name].span;
        if !part.mesh.inspect().passes_basic_checks {
            return Err(span.error(
                "INVALID_SOLID",
                format!("{} fails basic solid checks", part.name),
            ));
        }
        part.mesh
            .check_intersections()
            .map_err(|e| span.error("INVALID_SOLID", format!("{}: {e}", part.name)))?;
    }
    Ok(reused)
}

/// One independent mesh binding without scene metadata or placements.
pub struct Standalone {
    pub part: Part,
    pub booleans: Vec<axiom_csg::Info>,
}

impl Program {
    /// Evaluate a self-contained expression with the regular opcodes and
    /// budgets. More complex programs need the complete scene evaluator.
    pub fn standalone(&self) -> Result<Option<Standalone>> {
        let Some(((span, Op::Bind(id, false)), expr)) = self.0.split_last() else {
            return Ok(None);
        };
        // Hybrid conversions need the detailed per-binding report. Decline
        // them before doing an extraction or a parametric tessellation.
        if id == "root"
            || !expr.iter().all(|(_, op)| match op {
                Op::Literal(_) => true,
                Op::Call(name, _) => {
                    !matches!(name.as_str(), "to_field" | "to_mesh" | "bezier_panel")
                        && !name.ends_with("_lathe")
                }
                _ => false,
            })
        {
            return Ok(None);
        }
        let mut result = expression(
            expr,
            &BTreeMap::new(),
            false,
            None,
            false,
            &mut Profile::default(),
        )?;
        if !result.reports.is_empty() {
            return Ok(None);
        }
        if result.log.len() > 128 {
            return Err(span.error("LIMIT", "model exceeds triangle or CSG budget"));
        }
        let Some(Value::Shape(mesh)) = result.stack.pop() else {
            return Ok(None);
        };
        Ok(Some(Standalone {
            part: Part {
                name: id.clone(),
                mesh: mesh.labeled(id),
            },
            booleans: result.log,
        }))
    }

    pub fn evaluate(&self) -> Result<Vec<Part>> {
        Ok(self.evaluate_detailed()?.parts)
    }
    pub fn evaluate_detailed(&self) -> Result<Evaluation> {
        self.evaluate_with(&[])
    }
    pub fn evaluate_with(&self, changes: &[(&str, &str)]) -> Result<Evaluation> {
        Ok(self.build(self.settings(changes)?, None, false)?.output)
    }
    fn settings(&self, changes: &[(&str, &str)]) -> Result<BTreeMap<String, Number>> {
        let mut map = BTreeMap::new();
        for &(key, val) in changes {
            let n = Number::parse(val).map_err(|e| Span::START.error("PARAMETER", e))?;
            if map.insert(key.to_string(), n).is_some() {
                return Err(Span::START.error("PARAMETER", format!("duplicate override {key}")));
            }
        }
        Ok(map)
    }

    fn build(
        &self,
        overrides: BTreeMap<String, Number>,
        previous: Option<(&Snapshot, &axiom_scene::ProjectionStores)>,
        retain_calls: bool,
    ) -> Result<Snapshot> {
        let prev = previous.map(|(snapshot, _)| snapshot);
        #[cfg(feature = "assembly-timing")]
        let start = std::time::Instant::now();
        // A session never changes its parsed program. Once the initial build
        // has checked name order, clone the ordered maps and replace only
        // affected entries. Values themselves are immutable Arc handles.
        let mut values = prev.map(|p| p.values.clone()).unwrap_or_default();
        let mut used = BTreeSet::new();
        let mut order = vec![];
        let mut emit = vec![];
        let mut graph = prev.map(|p| p.output.bindings.clone()).unwrap_or_default();
        let mut dirty = BTreeSet::new();
        let mut profile = Profile::default();
        let mut booleans = vec![];
        let mut conversions = BTreeMap::new();
        let mut conversion_count = 0;
        let mut total_work = 0;
        let mut directives = vec![];
        let mut finishes = geo::Palette::new();
        let mut begin = 0;
        for (end, (span, op)) in self.0.iter().enumerate() {
            if !matches!(op, Op::Bind(..) | Op::Emit(..) | Op::Directive(..)) {
                continue;
            }
            let expr = &self.0[begin..end];
            begin = end + 1;
            let mut deps = BTreeSet::new();
            let mut operations = vec![];
            let mut depends_on_edit = false;
            for (at, node) in expr {
                match *node {
                    Op::Load(ref id) => {
                        let id = id.as_str();
                        if prev.is_none() && !values.contains_key(id) {
                            let cyclic = self.dependency_cycle();
                            return Err(at.error(
                                if cyclic {
                                    "DEPENDENCY_CYCLE"
                                } else {
                                    "UNKNOWN_NAME"
                                },
                                format!("define '{id}' earlier and remove dependency cycles"),
                            ));
                        }
                        used.insert(id);
                        if prev.is_none() {
                            deps.insert(id);
                        } else {
                            depends_on_edit |= dirty.contains(id);
                        }
                    }
                    Op::Call(ref name, _) if prev.is_none() => operations.push(name.to_string()),
                    _ => (),
                }
            }
            match *op {
                Op::Emit(ref id) => {
                    let id = id.as_str();
                    if !matches!(values.get(id).map(|e| &e.value), Some(Value::Shape(_))) {
                        return Err(span.error("TYPE", "emit requires an existing mesh"));
                    }
                    emit.push(id);
                }
                Op::Directive(ref name, ref names, n, soft) => {
                    let name = name.as_str();
                    let args = expression(expr, &values, true, None, false, &mut profile)?.stack;
                    if args.len() != n {
                        return Err(span.error("SYNTAX", "incorrect scene arguments"));
                    }
                    if matches!(name, "glass" | "wood" | "marble" | "checker" | "stone") {
                        if soft {
                            return Err(
                                span.error("FINISH", "material declarations cannot be weighted")
                            );
                        }
                        finish(&mut finishes, name, &args).map_err(|e| span.error("FINISH", e))?;
                        continue;
                    }
                    if name == "finish" {
                        let p = args
                            .iter()
                            .map(Value::scalar)
                            .collect::<Check<Vec<_>>>()
                            .map_err(|e| span.error("FINISH", e))?;
                        if soft || !(6..=7).contains(&p.len()) || p[0] != (p[0] as u32) as f64 {
                            return Err(span.error(
                                "FINISH",
                                "expected finish(slot,r,g,b,roughness,metallic[,emission])",
                            ));
                        }
                        let surface = geo::Surface {
                            glass: None,
                            texture: None,
                            color: Point::from_slice(&p[1..]),
                            roughness: p[4],
                            metallic: p[5],
                            emission: p.get(6).copied().unwrap_or(0.),
                        };
                        if !surface.valid() || finishes.insert(p[0] as u32, surface).is_some() {
                            return Err(span.error("FINISH","use a unique slot, linear RGB, roughness and metallic in 0..1 and emission in 0..10000"));
                        }
                        continue;
                    }
                    let weight = if soft {
                        Some(args[0].scalar().map_err(|e| span.error("WEIGHT", e))?)
                    } else {
                        None
                    };
                    let lengths = args[usize::from(soft)..]
                        .iter()
                        .map(if matches!(name, "orient" | "angle" | "hinge") {
                            Value::angle
                        } else {
                            Value::length
                        })
                        .collect::<Check<Vec<_>>>()
                        .map_err(|e| span.error("TYPE", e))?;
                    directives.push(axiom_scene::Directive {
                        op: name.into(),
                        names: names.clone(),
                        values: lengths,
                        weight,
                        line: span.line,
                    })
                }
                Op::Bind(ref id, param) => {
                    let id = id.as_str();
                    if prev.is_none() && values.contains_key(id) {
                        return Err(span.error("DUPLICATE", format!("'{id}' already defined")));
                    }
                    let setting = overrides.get(id);
                    if !param && setting.is_some() {
                        return Err(span.error("PARAMETER", format!("'{id}' is not a parameter")));
                    }
                    let cache = prev
                        .filter(|p| setting == p.overrides.get(id) && !depends_on_edit)
                        .and_then(|p| p.values.get(id));
                    let entry = if let Some(e) = cache {
                        profile.reused.push(id.into());
                        e.clone()
                    } else {
                        let Expression {
                            mut stack,
                            reports,
                            log,
                            work,
                            cache,
                        } = expression(
                            expr,
                            &values,
                            false,
                            prev.and_then(|s| s.values.get(id)).map(Arc::as_ref),
                            retain_calls,
                            &mut profile,
                        )?;
                        let mut value = stack.pop().expect("binding has one expression");
                        if param && matches!(value, Value::Field(_)) {
                            return Err(span.error("TYPE", "parameters must be numeric"));
                        }
                        if let Value::Shape(shape) = value {
                            if param {
                                return Err(span.error("TYPE", "parameters must be numeric"));
                            }
                            value = Value::Shape(shape.labeled(id));
                        }
                        if let Some(&override_value) = setting {
                            let original = value.number().map_err(|e| span.error("TYPE", e))?;
                            if override_value.1 != original.1 {
                                return Err(span.error(
                                    "PARAMETER",
                                    format!("'{id}' requires {:?} units", original.1),
                                ));
                            }
                            value = Value::Num(override_value);
                        }
                        dirty.insert(id);
                        profile.rebuilt.push(id.into());
                        Arc::new(Entry {
                            cache,
                            value,
                            operations: log,
                            reports,
                            work,
                        })
                    };
                    if !entry.reports.is_empty() {
                        conversion_count += entry.reports.len();
                        if conversion_count > 64 {
                            return Err(
                                span.error("LIMIT", "model exceeds 64 representation conversions")
                            );
                        }
                        conversions.insert(id.to_owned(), entry.reports.clone());
                    }
                    total_work += entry.work;
                    booleans.extend_from_slice(&entry.operations);
                    if total_work > geo::MAX_TRIANGLES * 2 || booleans.len() > 128 {
                        return Err(span.error("LIMIT", "model exceeds triangle or CSG budget"));
                    }
                    let (value, unit, triangles) = match &entry.value {
                        Value::Shape(m) => {
                            order.push(id);
                            (None, None, m.triangles().len())
                        }
                        Value::Field(_) => (None, Some("field"), 0),
                        Value::Num(Number(x, u)) => (
                            Some(*x),
                            Some(match u {
                                Unit::Length => "m",
                                Unit::Angle => "rad",
                                Unit::Scalar => "scalar",
                            }),
                            0,
                        ),
                    };
                    if cache.is_some() {
                        continue;
                    }
                    let field_metric = match &entry.value {
                        Value::Field(f) => Some(f.metric()),
                        _ => None,
                    };
                    if let Some(binding) = graph.get_mut(id) {
                        binding.field_metric = field_metric;
                        binding.value = value;
                        binding.unit = unit;
                        binding.triangles = triangles;
                    } else {
                        graph.insert(
                            id.to_owned(),
                            Binding {
                                span: *span,
                                parameter: param,
                                dependencies: deps.into_iter().map(String::from).collect(),
                                operations,
                                field_metric,
                                value,
                                unit,
                                triangles,
                            },
                        );
                    }
                    values.insert(id.into(), entry);
                }
                _ => unreachable!(),
            }
        }
        for id in overrides.keys() {
            if !values.contains_key(id) {
                return Err(Span::START.error("PARAMETER", format!("unknown parameter '{id}'")));
            }
        }
        if emit.is_empty() {
            emit.extend(order.into_iter().filter(|id| !used.contains(id)));
        }
        if emit.is_empty() {
            return Err(Span::START.error("EMPTY", "no output mesh"));
        }
        let mut count = 0;
        let mut parts = vec![];
        let mut seen = BTreeSet::new();
        for id in emit {
            if !seen.insert(id) {
                return Err(Span::START.error("DUPLICATE", "duplicate output"));
            }
            let Value::Shape(mesh) = &values[id].value else {
                unreachable!()
            };
            count += mesh.triangles().len();
            if count > geo::MAX_TRIANGLES {
                return Err(Span::START.error("LIMIT", "scene exceeds one million triangles"));
            }
            parts.push(Part {
                name: id.into(),
                mesh: mesh.clone(),
            });
        }
        #[cfg(feature = "assembly-timing")]
        {
            profile.timing.declarations_us = start.elapsed().as_micros();
        }
        let result = axiom_scene::Scene::build_with_projections(
            parts,
            directives,
            prev.map(|p| &p.scene_cache),
            previous.map(|(_, stores)| stores),
        )
        .map_err(|f| {
            let span = self
                .0
                .iter()
                .find(|(s, op)| s.line == f.line && matches!(op, Op::Directive(..)))
                .map_or(Span::START, |p| p.0);
            Diagnostic {
                code: if f.report.is_some() || f.rotation.is_some() {
                    "CONFLICT"
                } else {
                    "SCENE"
                },
                span,
                message: f.message,
                solve: f.report,
                rotation: f.rotation,
            }
        })?;
        #[cfg(feature = "assembly-timing")]
        {
            profile.timing.scene = result.timing;
        }
        profile.reused_placements = result.reused_placements;
        profile.reused_solver_components = result.scene.solve.reused_components;
        profile.rotation_components = result.cache.rotation.components();
        profile.reused_rotation_components = result.cache.rotation.reused_components;
        profile.reused_rotation_steps = result.cache.rotation.reused_steps;
        Ok(Snapshot {
            scene_cache: result.cache,
            values,
            overrides,
            output: Evaluation {
                finishes,
                parts: result.parts,
                scene: result.scene,
                bindings: graph,
                conversions,
                booleans,
                profile,
            },
        })
    }

    // Kahn's algorithm is only needed for distinguishing forward references from a real cycle.
    fn dependency_cycle(&self) -> bool {
        let mut degrees = BTreeMap::new();
        let mut edges = BTreeMap::<&str, Vec<&str>>::new();
        let mut deps = vec![];
        for (_, op) in &self.0 {
            match *op {
                Op::Load(ref x) => deps.push(x.as_str()),
                Op::Directive(..) => deps.clear(),
                Op::Bind(ref id, _) => {
                    let id = id.as_str();
                    if degrees.insert(id, deps.len()).is_some() {
                        return false;
                    }
                    for dep in deps.drain(..) {
                        edges.entry(dep).or_default().push(id);
                    }
                }
                _ => (),
            }
        }
        if edges.keys().any(|k| !degrees.contains_key(k)) {
            return false;
        }
        let mut queue: Vec<_> = degrees
            .iter()
            .filter_map(|(&k, &d)| (d == 0).then_some(k))
            .collect();
        while let Some(k) = queue.pop() {
            for &id in edges.get(k).into_iter().flatten() {
                let d = degrees.get_mut(id).unwrap();
                if *d == 0 {
                    continue;
                }
                *d -= 1;
                if *d == 0 {
                    queue.push(id)
                }
            }
        }
        degrees.values().any(|&n| n != 0)
    }
}

struct Expression {
    reports: Vec<axiom_field::Conversion>,
    stack: Vec<Value>,
    log: Vec<axiom_csg::Info>,
    work: usize,
    cache: BTreeMap<usize, GeometryCall>,
}
fn expression(
    expr: &[(Span, Op)],
    values: &BTreeMap<String, Arc<Entry>>,
    numeric: bool,
    previous: Option<&Entry>,
    retain_calls: bool,
    profile: &mut Profile,
) -> Result<Expression> {
    let mut cache = BTreeMap::new();
    let mut stack = vec![];
    let mut log = vec![];
    let mut reports = vec![];
    let mut work = 0;
    for (index, (span, op)) in expr.iter().enumerate() {
        match *op {
            Op::Literal(n) => stack.push(Value::Num(n)),
            Op::Load(ref id) => stack.push(values[id].value.clone()),
            Op::Call(ref name, n) => {
                let name = name.as_str();
                let linkage = matches!(
                    name,
                    "fourbar_coupler"
                        | "fourbar_rocker"
                        | "slider_position"
                        | "slider_rod"
                        | "yoke_position"
                );
                if numeric && !linkage && !matches!(name, "+" | "-" | "*" | "/") {
                    return Err(span.error("TYPE", "expected a numeric constraint argument"));
                }
                let start = stack.len() - n;
                let args = &stack[start..];
                let before = log.len();
                let start_report = reports.len();
                let hit = previous
                    .and_then(|e| e.cache.get(&index))
                    .filter(|c| c.matches(args));
                let value = if linkage {
                    linkage_value(*span, name, args)?
                } else if let Some(c) = hit {
                    profile.reused_geometry_calls += 1;
                    log.extend_from_slice(&c.booleans);
                    reports.extend_from_slice(&c.reports);
                    c.result.clone()
                } else {
                    call(name, args, &mut log, &mut reports)
                        .map_err(|e| span.error("OPERATION", e))?
                };
                if retain_calls
                    && matches!(value, Value::Shape(_) | Value::Field(_))
                    && !matches!(name, "instance" | "material")
                {
                    cache.insert(
                        index,
                        GeometryCall {
                            arguments: args.to_vec(),
                            result: value.clone(),
                            booleans: log[before..].to_vec(),
                            reports: reports[start_report..].to_vec(),
                        },
                    );
                }
                if let Value::Shape(m) = &value {
                    if hit.is_none() && !matches!(name, "instance" | "material") {
                        profile.generated_triangles += m.triangles().len()
                    }
                    work += m.triangles().len();
                    if work > 2 * geo::MAX_TRIANGLES {
                        return Err(span.error("LIMIT", "expression exceeds triangle budget"));
                    }
                }
                stack.truncate(start);
                stack.push(value)
            }
            _ => unreachable!(),
        }
    }
    Ok(Expression {
        stack,
        reports,
        log,
        work,
        cache,
    })
}

#[test]
fn versioned_solutions_do_not_pin_projection_stores() {
    use std::fmt::Write;
    let mut src = String::from(
        "param weight=1\nparam gap=0mm\ncell=box(4mm)\nstop=instance(cell)\npin(stop,2m,0,0)\n",
    );
    for i in 0..26 {
        writeln!(src, "x{i}=instance(cell)").unwrap();
    }
    for i in (1..26).rev() {
        writeln!(src, "mate(x{i},origin,x{},origin,10mm,0,0)", i - 1).unwrap();
    }
    src.push_str(
        "soft(1) pin(x0,0,0,0)\nsoft(weight) pin(x25,260mm,0,0)\nclearance(x25,stop,1mm+gap)",
    );
    let mut s = Session::new(&src).unwrap();
    let first = s.projection_bytes();
    assert!(first > 0);
    for i in 0..32 {
        if i % 4 == 0 {
            s.save_checkpoint(&format!("v{i}")).unwrap();
        }
        let weight = (i + 2).to_string();
        let change = [("weight", weight.as_str())];
        let edit = s.edit(&change).unwrap();
        let fresh = Session::with_settings(&src, &change).unwrap();
        assert_eq!(
            edit.scene.solve.residuals,
            fresh.current().scene.solve.residuals
        );
        assert!(s.projection_bytes() <= 8 * first);
    }
    let bytes = s.projection_bytes();
    assert_eq!(bytes, 8 * first);
    assert_eq!(
        s.edit(&[("weight", "75"), ("gap", "-2mm")])
            .unwrap_err()
            .code,
        "SCENE"
    );
    assert_eq!(s.revision(), 32);
    assert_eq!(s.projection_bytes(), bytes);
    for _ in 0..16 {
        assert!(s.undo());
    }
    assert!(!s.undo());
    for state in s
        .history
        .iter()
        .chain(&s.future)
        .chain(s.checkpoints.values().map(|(_, v)| v))
        .chain([&s.current])
    {
        assert_eq!(state.scene_cache.projection_bytes(), 0);
    }
    for _ in 0..16 {
        assert!(s.redo());
    }
    s.restore_checkpoint("v0").unwrap();
    assert_eq!(s.projection_bytes(), bytes);
    let changes = [("weight", "3")];
    let fresh = Session::with_settings(&src, &changes).unwrap();
    let edited = s.edit(&changes).unwrap();
    assert_eq!(
        edited.scene.solve.residuals,
        fresh.current().scene.solve.residuals
    );
    assert_eq!(
        edited.parts[0].mesh.positions(),
        fresh.current().parts[0].mesh.positions()
    );
}
