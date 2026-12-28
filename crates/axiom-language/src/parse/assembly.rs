//! Compile reusable, non-recursive subassemblies into ordinary named bindings.
use super::*;

pub(super) struct Definition<'a> {
    parameters: Vec<&'a str>,
    names: BTreeSet<String>,
    body: Vec<(Span, Op)>,
}
impl<'a> Definition<'a> {
    pub(super) fn new(parameters: Vec<&'a str>, body: Vec<(Span, Op)>, span: Span) -> Result<Self> {
        let mut names: BTreeSet<_> = parameters.iter().map(|x| x.to_string()).collect();
        if body.is_empty() {
            return Err(span.error("ASSEMBLY", "empty template"));
        }
        for (s, op) in &body {
            let id = match op {
                Op::Emit(_) => {
                    return Err(
                        s.error("ASSEMBLY", "select outputs with emit outside the template")
                    );
                }
                Op::Directive(op, ids, ..) if op == "group" => &ids[0],
                Op::Bind(id, _) => id,
                _ => continue,
            };
            if id == "root" || !names.insert(id.clone()) {
                return Err(s.error("ASSEMBLY", format!("duplicate or reserved local name {id}")));
            }
        }
        Ok(Self {
            parameters,
            names,
            body,
        })
    }
}

fn entities(op: &str) -> &'static [usize] {
    match op {
        "finish" | "glass" | "wood" | "marble" | "stone" | "checker" => &[],
        "part" => &[0, 2],
        "group" | "member" | "inside" | "gap" | "min_gap" | "max_gap" | "clearance" => &[0, 1],
        "mate" | "align" | "distance" | "angle" | "parallel" | "perpendicular" | "concentric"
        | "hinge" => &[0, 2],
        "midpoint" => &[0, 1, 2],
        _ => &[0],
    }
}
impl<'a> Parser<'a> {
    pub(super) fn place(
        &mut self,
        definitions: &BTreeMap<String, Definition<'a>>,
        span: Span,
    ) -> Result<()> {
        self.require("(")?;
        let template = self.name()?;
        let def = definitions.get(template.s).ok_or_else(|| {
            template.span.error(
                "ASSEMBLY",
                "declare the assembly before placing it, recursion is disabled",
            )
        })?;
        self.require(",")?;
        let id = self.name()?.s;
        self.require(",")?;
        let parent = self.name()?.s;
        let qualify = |s: &str| -> Result<String> {
            if s.len() + id.len() > 254 {
                return Err(span.error("LIMIT", "qualified name exceeds 256 bytes"));
            }
            Ok(format!("{id}__{s}"))
        };
        for _ in 0..3 {
            self.require(",")?;
            self.expr(0, 0)?;
        }
        self.ops.push((
            span,
            Op::Directive("group".into(), vec![id.into(), parent.into()], 3, false),
        ));
        self.ops.push((
            span,
            Op::Directive(
                "prototype".into(),
                vec![id.into(), template.s.into()],
                0,
                false,
            ),
        ));
        for param in &def.parameters {
            self.require(",")?;
            self.expr(0, 0)?;
            self.ops.push((span, Op::Bind(qualify(param)?, true)));
        }
        self.require(")")?;
        if self.ops.len() + def.body.len() > 65536 {
            return Err(span.error("LIMIT", "expanded assembly too large"));
        }
        for (source, op) in &def.body {
            let mut clone = op.clone();
            match &mut clone {
                Op::Bind(name, _) => {
                    *name = qualify(name)?;
                }
                Op::Load(name) if def.names.contains(name) => *name = qualify(name)?,
                Op::Directive(op, ids, ..) => {
                    for &k in entities(op) {
                        if ids[k] == "root" {
                            ids[k] = id.into();
                        } else if def.names.contains(&ids[k]) {
                            ids[k] = qualify(&ids[k])?;
                        }
                    }
                }
                _ => (),
            }
            if let Op::Bind(name, _) = &clone {
                let member =
                    Op::Directive("member".into(), vec![name.clone(), id.into()], 0, false);
                self.ops.push((*source, clone));
                self.ops.push((*source, member));
            } else {
                self.ops.push((*source, clone));
            }
        }
        Ok(())
    }
}
