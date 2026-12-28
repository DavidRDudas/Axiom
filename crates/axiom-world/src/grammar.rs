//! Bounded, weighted rectangular shape grammar. Coordinates are integer terrain cells.
use super::Stream;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Grammar {
    pub root: String,
    pub rules: BTreeMap<String, Rule>,
}
#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Cottage,
    Hall,
    Mill,
    Tower,
    Green,
}
#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Axis {
    X,
    Z,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, tag = "op", rename_all = "snake_case")]
pub enum Rule {
    Leaf {
        kind: Kind,
    },
    Split {
        axis: Axis,
        percent: u32,
        first: String,
        second: String,
    },
    Repeat {
        axis: Axis,
        count: u32,
        rule: String,
    },
    Choice {
        options: Vec<Pick>,
    },
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pick {
    pub weight: u32,
    pub rule: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Rect {
    pub x: usize,
    pub z: usize,
    pub width: usize,
    pub depth: usize,
}
impl Rect {
    fn span(self, a: Axis) -> usize {
        match a {
            Axis::X => self.width,
            Axis::Z => self.depth,
        }
    }
    fn slice(mut self, a: Axis, start: usize, end: usize) -> Self {
        match a {
            Axis::X => {
                self.x += start;
                self.width = end - start;
            }
            Axis::Z => {
                self.z += start;
                self.depth = end - start;
            }
        }
        self
    }
}
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Lot {
    pub id: String,
    pub bounds: Rect,
    pub kind: Kind,
}

impl Grammar {
    pub fn parse(text: &str) -> Result<Self, String> {
        if text.len() > 65536 {
            return Err("grammar exceeds 64 KiB".into());
        }
        let g: Self =
            serde_json::from_str(text).map_err(|e| format!("invalid district grammar: {e}"))?;
        g.validate()?;
        Ok(g)
    }
    pub(super) fn validate(&self) -> Result<(), String> {
        let ref_ok = |id: &str| self.rules.contains_key(id);
        if !ref_ok(&self.root) || self.rules.len() > 128 {
            return Err("expected a valid root and at most 128 productions".into());
        }
        for (name, r) in &self.rules {
            let valid = match r {
                Rule::Leaf { .. } => true,
                Rule::Split {
                    percent,
                    first,
                    second,
                    ..
                } => (1..100).contains(percent) && ref_ok(first) && ref_ok(second),
                Rule::Repeat { count, rule, .. } => (2..=8).contains(count) && ref_ok(rule),
                Rule::Choice { options } => {
                    !options.is_empty()
                        && options.len() <= 32
                        && options.iter().all(|o| o.weight > 0 && ref_ok(&o.rule))
                }
            };
            if !valid {
                return Err(format!(
                    "invalid subdivision, weight or reference in rule {name}"
                ));
            }
        }
        Ok(())
    }
    pub fn expand(&self, seed: u64, bounds: Rect) -> Result<Vec<Lot>, String> {
        self.validate()?;
        if bounds.width == 0
            || bounds.depth == 0
            || bounds.width > 4096
            || bounds.depth > 4096
            || bounds.x.checked_add(bounds.width).is_none()
            || bounds.z.checked_add(bounds.depth).is_none()
        {
            return Err("invalid region rectangle".into());
        }
        let mut pending = vec![(&self.root, bounds, Stream(seed), String::from("p"), 0)];
        let mut lots = vec![];
        let mut work = 0;
        while let Some((name, b, s, id, depth)) = pending.pop() {
            work += 1;
            if work > 512 || depth > 16 || lots.len() >= 64 {
                return Err("grammar exceeds 16 levels, 512 steps or 64 lots".into());
            }
            if b.width == 0 || b.depth == 0 {
                return Err(format!("subdivision produced empty lot {id}"));
            }
            let child = |index: usize| s.child(700, index);
            match &self.rules[name] {
                Rule::Leaf { kind } => lots.push(Lot {
                    id,
                    bounds: b,
                    kind: *kind,
                }),
                Rule::Split {
                    axis,
                    percent,
                    first,
                    second,
                } => {
                    let n = b.span(*axis);
                    let k = (n * *percent as usize + 50) / 100;
                    pending.push((
                        second,
                        b.slice(*axis, k, n),
                        child(1),
                        format!("{id}1"),
                        depth + 1,
                    ));
                    pending.push((
                        first,
                        b.slice(*axis, 0, k),
                        child(0),
                        format!("{id}0"),
                        depth + 1,
                    ));
                }
                Rule::Repeat { axis, count, rule } => {
                    let n = b.span(*axis);
                    let count = *count as usize;
                    for i in (0..count).rev() {
                        pending.push((
                            rule,
                            b.slice(*axis, i * n / count, (i + 1) * n / count),
                            child(i),
                            format!("{id}{i}"),
                            depth + 1,
                        ));
                    }
                }
                Rule::Choice { options } => {
                    let sum: u64 = options.iter().map(|p| p.weight as u64).sum();
                    let mut pick = s.child(701, 0).next() % sum;
                    for p in options {
                        if pick < p.weight as u64 {
                            pending.push((&p.rule, b, child(0), id, depth + 1));
                            break;
                        }
                        pick -= p.weight as u64;
                    }
                }
            }
        }
        Ok(lots)
    }
}
#[test]
fn grammar_coverage_identity_and_guardrails() {
    let g = Grammar::parse(include_str!("district.json")).unwrap();
    let rect = Rect {
        x: 7,
        z: 1,
        width: 25,
        depth: 23,
    };
    let a = g.expand(8, rect).unwrap();
    assert_eq!(a, g.expand(8, rect).unwrap());
    assert_eq!(a.len(), 4);
    let mut cells = std::collections::BTreeSet::new();
    for b in a.iter().map(|l| l.bounds) {
        for x in b.x..b.x + b.width {
            for z in b.z..b.z + b.depth {
                assert!(cells.insert((x, z)));
            }
        }
    }
    assert_eq!(cells.len(), 25 * 23);
    let bad = r#"{"root":"a","rules":{"a":{"op":"choice","options":[{"weight":1,"rule":"a"}]}}}"#;
    assert!(Grammar::parse(bad).unwrap().expand(1, rect).is_err());
    assert!(Grammar::parse(&bad.replace("weight\":1", "weight\":0")).is_err());
    assert!(Grammar::parse(&bad.replace("rule\":\"a", "rule\":\"x")).is_err());
    assert!(g.expand(5, Rect { width: 1, ..rect }).is_err());
}
