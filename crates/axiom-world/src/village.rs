//! Generate ordinary source and replace selected, marked district blocks.
use super::{
    Stream,
    grammar::{Grammar, Kind, Rect},
    plan::layout,
    tile::{D, Tile, W},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::fmt::Write;

pub const NAMES: [&str; 4] = ["nw", "ne", "sw", "se"];
pub const RULES: &str = include_str!("district.json");
const HEADER: &str = "# Axiom village v1 ";
pub type Seeds = [Option<u64>; 4];

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Village {
    pub seed: u64,
    pub trees: usize,
    pub erosion: usize,
    pub grammar: Grammar,
}
impl Village {
    fn validate(&self) -> Result<(), String> {
        if self.trees > 128 || self.erosion > 32 {
            return Err("village accepts 0..128 trees and 0..32 erosion steps".into());
        }
        if serde_json::to_string(&self.grammar).unwrap().len() > 65536 {
            return Err("encoded grammar exceeds 64 KiB".into());
        }
        self.grammar.validate()
    }
    fn region(&self, index: usize, seed: u64) -> Result<(String, Value), String> {
        let name = NAMES[index];
        let root = Stream(seed);
        let mut tile = Tile::new(self.seed, &root, index, self.erosion);
        let lots = self.grammar.expand(
            seed,
            Rect {
                x: 7,
                z: 0,
                width: W - 7,
                depth: D,
            },
        )?;
        let n = self.trees / 4 + usize::from(index < self.trees % 4);
        let plan = layout(&mut tile, &lots, &root, n).map_err(|e| format!("{name}: {e}"))?;
        let mut out = format!("# region {name} BEGIN\n# seed {seed}\n");
        tile.emit(name, &mut out);
        for s in &plan.sites {
            let [x, y, z] = s.center;
            let preset = match s.kind {
                Kind::Cottage => "cottage",
                Kind::Tower => "tower",
                Kind::Mill => "mill",
                Kind::Hall => "hall",
                Kind::Green => unreachable!(),
            };
            let mut color = super::plan::seed_for(&root, &s.lot).child(905, 0);
            let roof = [14, 15, 16, 14][color.next() as usize % 4];
            let wall = 17 + color.next() % 3;
            writeln!(
                out,
                "place({preset},{name}_{},root,{x}m,{y:.4}m,{z}m,{roof},{wall})",
                s.lot
            )
            .unwrap();
        }
        for (i, t) in plan.trees.iter().enumerate() {
            let [x, y, z] = t.at;
            let preset = if t.species == 0 { "fir" } else { "linden" };
            writeln!(
                out,
                "place({preset},{name}_tree{i},root,{x:.4}m,{y:.6}m,{z:.4}m,{:.5}m)",
                t.height
            )
            .unwrap();
        }
        writeln!(out, "# region {name} END").unwrap();
        let report = json!({"name":name,"seed":seed,"orientation_xz":tile.sign,"erosion":{"cumulative_transfer":tile.moved,"height_sum_drift":tile.drift},"lots":lots,"layout":plan});
        Ok((out, report))
    }
    fn report(&self, regions: Vec<Value>) -> Value {
        json!({"preset":"village","seed":self.seed,"trees":self.trees,"erosion":self.erosion,"cell_size_m":1,"generated_regions":regions})
    }
    pub fn generate(&self, seeds: Seeds) -> Result<(String, Value), String> {
        self.validate()?;
        let mut out = format!(
            "{HEADER}{}\n{}\n",
            serde_json::to_string(self).unwrap(),
            include_str!("village.ax")
        );
        super::botany::linden(&mut out);
        let mut reports = vec![];
        for (index, seed) in seeds.iter().enumerate() {
            let (block, report) = self.region(
                index,
                seed.unwrap_or_else(|| Stream(self.seed).child(809, index).0),
            )?;
            out.push_str(&block);
            reports.push(report);
        }
        Ok((out, self.report(reports)))
    }
}
pub fn reroll(source: &str, seeds: Seeds) -> Result<(String, Value), String> {
    if seeds.iter().all(Option::is_none) {
        return Err("supply at least one --district name=seed".into());
    }
    let header = source
        .lines()
        .next()
        .and_then(|line| line.strip_prefix(HEADER))
        .ok_or("missing Axiom village v1 metadata")?;
    let config: Village =
        serde_json::from_str(header).map_err(|e| format!("invalid village metadata: {e}"))?;
    config.validate()?;
    let mut result = String::new();
    let mut reports = vec![];
    let mut next = 0;
    let mut in_region = false;
    let mut skip = false;
    for line in source.split_inclusive('\n') {
        let label = line.trim_end_matches(['\r', '\n']);
        if label.starts_with("# region ") {
            let name = NAMES.get(next).ok_or("unexpected extra region marker")?;
            if !in_region && label == format!("# region {name} BEGIN") {
                in_region = true;
                if let Some(seed) = seeds[next] {
                    let (block, report) = config.region(next, seed)?;
                    result.push_str(&block);
                    reports.push(report);
                    skip = true;
                }
            } else if in_region && label == format!("# region {name} END") {
                if !skip {
                    result.push_str(line);
                }
                in_region = false;
                skip = false;
                next += 1;
                continue;
            } else {
                return Err(format!("invalid district boundary: {label}"));
            }
        }
        if !skip {
            result.push_str(line);
        }
    }
    if next != 4 {
        return Err("incomplete district markers".into());
    }
    Ok((result, config.report(reports)))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn example(trees: usize) -> Village {
        Village {
            seed: 47,
            trees,
            erosion: 5,
            grammar: Grammar::parse(RULES).unwrap(),
        }
    }
    #[test]
    fn reroll_equals_fresh_build_and_preserves_manual_edits() {
        let v = example(80);
        let (a, _) = v.generate([None; 4]).unwrap();
        for index in 0..4 {
            let mut seeds = [None; 4];
            seeds[index] = Some(125);
            let (b, report) = reroll(&a, seeds).unwrap();
            assert_eq!(report["generated_regions"].as_array().unwrap().len(), 1);
            assert_ne!(a, b);
            assert_eq!(v.generate(seeds).unwrap().0, b);
            let edited = a
                .replace("# region ne BEGIN", "# region ne BEGIN\n# hand edit")
                .replace('\n', "\r\n");
            let new = reroll(&edited, seeds).unwrap().0;
            assert_eq!(new.contains("# hand edit\r\n"), index != 1);
            assert!(reroll(&a.replace("# region sw END", ""), seeds).is_err());
        }
        assert!(reroll(&a, [None; 4]).is_err());
        assert!(example(129).generate([None; 4]).is_err());
    }
    #[test]
    fn tree_prefix_independent_of_buildings() {
        let (a, _) = example(100).generate([None; 4]).unwrap();
        let (b, _) = example(101).generate([None; 4]).unwrap();
        assert_eq!(
            a.lines().skip(1).collect::<Vec<_>>(),
            b.lines()
                .skip(1)
                .filter(|l| !l.contains("nw_tree25,"))
                .collect::<Vec<_>>()
        );
    }
}
