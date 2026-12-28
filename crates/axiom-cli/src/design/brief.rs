use axiom_motion::drive::Requirements;
use std::collections::BTreeMap;

// Accept whole clauses only. Unknown, ambiguous and duplicate requirements
// must never silently disappear from a design problem.
pub(super) fn parse(text: &str) -> Result<Requirements, String> {
    let q = if text.trim_start().starts_with('{') {
        serde_json::from_str::<Requirements>(text).map_err(|e| e.to_string())?
    } else {
        sentence(text)?
    };
    q.validate()?;
    Ok(q)
}

pub(super) fn normalize(text: &str) -> String {
    let s = text
        .to_ascii_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    s.trim_end_matches('.').replace(" and ", ", ")
}

fn sentence(text: &str) -> Result<Requirements, String> {
    let s = normalize(text);
    let s = [
        "design a slider-crank with ",
        "build a slider-crank with ",
        "design a slider crank with ",
        "build a slider crank with ",
    ]
    .iter()
    .find_map(|start| s.strip_prefix(start))
    .ok_or("expected 'Design a slider-crank with ...' or a JSON request")?;
    let s = s
        .strip_suffix(". minimize rod length")
        .ok_or("expected '. Minimize rod length.'")?;
    let fields = clauses(s, false)?;
    direct(fields)
}

pub(super) fn clauses(s: &str, automatic: bool) -> Result<BTreeMap<&'static str, f64>, String> {
    let (params, limits) = s
        .split_once(". limit ")
        .ok_or("expected '. Limit torque to ..., side force to ...'")?;
    let mut fields = BTreeMap::new();
    let number = |s: &str| {
        s.trim()
            .parse::<f64>()
            .map_err(|_| format!("invalid value '{s}'"))
    };
    for item in params.split(',').map(str::trim) {
        let (name, value) = [
            ("mm stroke", "stroke"),
            ("mm travel", "stroke"),
            ("mm offset", "offset"),
            ("rpm", "speed"),
            ("n resistance", "force"),
            ("n guide friction", "friction"),
            ("kg moving mass", "mass"),
            ("ns/m drag", "drag"),
            ("% load variation", "variation"),
        ]
        .into_iter()
        .filter(|(_, key)| {
            if automatic {
                *key != "offset"
            } else {
                *key != "variation"
            }
        })
        .find_map(|(suffix, key)| item.strip_suffix(suffix).map(|value| (key, value)))
        .ok_or_else(|| format!("unrecognized requirement '{item}'"))?;
        if fields.insert(name, number(value)?).is_some() {
            return Err(format!("duplicate {name}"));
        }
    }
    for item in limits.split(',').map(str::trim) {
        let (name, value) = [
            ("torque", "nm"),
            ("side force", "n"),
            ("rod length", "mm"),
            ("guide moment", "nm"),
            ("width", "mm"),
            ("height", "mm"),
        ]
        .into_iter()
        .filter(|(key, _)| {
            if automatic {
                *key != "rod length"
            } else {
                matches!(*key, "torque" | "side force" | "rod length")
            }
        })
        .find_map(|(key, unit)| {
            item.strip_prefix(key)?
                .strip_prefix(" to ")?
                .strip_suffix(unit)
                .map(|value| (key, value))
        })
        .ok_or_else(|| format!("unrecognized limit '{item}'"))?;
        if fields.insert(name, number(value)?).is_some() {
            return Err(format!("duplicate {name}"));
        }
    }
    Ok(fields)
}

fn direct(fields: BTreeMap<&str, f64>) -> Result<Requirements, String> {
    let required = |key: &str| {
        fields
            .get(key)
            .copied()
            .ok_or_else(|| format!("missing {key}"))
    };
    let length = required("rod length")?;
    if length != f64::from(length as u32) {
        return Err("rod length limit must be an integer in mm".into());
    }
    Ok(Requirements {
        stroke_mm: required("stroke")?,
        speed_rpm: required("speed")?,
        offset_mm: fields.get("offset").copied().unwrap_or_default(),
        resistance_n: required("force")?,
        guide_friction_n: fields.get("friction").copied().unwrap_or_default(),
        slider_kg: required("mass")?,
        drag_ns_m: fields.get("drag").copied().unwrap_or_default(),
        max_torque_nm: required("torque")?,
        max_side_n: required("side force")?,
        max_rod_mm: length as u32,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const EXAMPLE: &str = include_str!("../../../../examples/drive.txt");
    #[test]
    fn reordered_clauses_and_structured_requests_agree() {
        let q = parse(EXAMPLE).unwrap();
        assert_eq!(q.max_side_n, 32.);
        let expected = serde_json::to_value(q).unwrap();
        let other =
            parse(&EXAMPLE.replace("80 mm stroke, 12 mm offset", "12mm offset, 80mm travel"))
                .unwrap();
        assert_eq!(serde_json::to_value(other).unwrap(), expected);
        assert_eq!(
            serde_json::to_value(parse(&expected.to_string()).unwrap()).unwrap(),
            expected
        );
    }
    #[test]
    fn no_partial_briefs() {
        for (a, b) in [
            ("180 rpm", "180 hz"),
            ("32 N", "0 N"),
            ("260 mm", "260.5 mm"),
            ("12 mm offset", "10 mm offset, 12 mm offset"),
            ("2 kg moving mass", "20 kg"),
            ("100 N resistance", "NaN N resistance"),
            ("6 Ns/m drag", "6 Ns/m drag, 5 N backlash"),
            ("Minimize rod length", "Maximize torque"),
        ] {
            assert!(parse(&EXAMPLE.replace(a, b)).is_err(), "{b}");
        }
    }
}
