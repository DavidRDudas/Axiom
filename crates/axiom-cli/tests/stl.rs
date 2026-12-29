use axiom_geometry::Point;
use serde_json::Value;
use std::{
    collections::BTreeSet,
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

fn export(src: &str, out: &Path, success: bool) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_axiom"))
        .args(["export", "--stdin", "--json", "--out"])
        .arg(out)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(src.as_bytes())
        .unwrap();
    let result = child.wait_with_output().unwrap();
    let info: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(result.status.success(), success, "{info}");
    info
}
fn output(name: &str) -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
    fs::create_dir_all(&root).unwrap();
    root.join(format!("stl-{}-{name}.stl", std::process::id()))
}

#[test]
fn stl_printer_coordinates_normals_and_winding() {
    let src = "base = box(12mm,8mm,6mm) | translate(10mm,4mm,-8mm)";
    let file = output("box");
    let info = export(src, &file, true);
    assert_eq!(info["output"]["format"], "binary_stl");
    assert_eq!(info["output"]["units"], "mm");
    assert_eq!(info["output"]["axis_up"], "Z");
    let bytes = fs::read(&file).unwrap();
    assert_eq!(bytes.len(), 84 + 12 * 50);
    assert_eq!(u32::from_le_bytes(bytes[80..84].try_into().unwrap()), 12);
    let mut edges = BTreeSet::new();
    let mut volume = 0.;
    let mut min = Point::splat(f64::INFINITY);
    let mut max = -min;
    for face in bytes[84..].as_chunks::<50>().0 {
        let point = |i: usize| {
            Point::from_array([0, 4, 8].map(|j| {
                let pos = 12 * i + j;
                f32::from_le_bytes(face[pos..pos + 4].try_into().unwrap()) as f64
            }))
        };
        let [n, a, b, c] = [0, 1, 2, 3].map(point);
        assert_eq!(n, (b - a).cross(c - a).normalize());
        assert_eq!(&face[48..], &[0, 0]);
        for (p, q) in [(a, b), (b, c), (c, a)] {
            min = min.min(p);
            max = max.max(p);
            assert!(edges.insert((
                p.to_array().map(f64::to_bits),
                q.to_array().map(f64::to_bits)
            )));
        }
        volume += a.dot(b.cross(c)) / 6.;
    }
    assert!(edges.iter().all(|&(a, b)| edges.contains(&(b, a))));
    assert_eq!(min, Point::new(4., 5., 0.));
    assert_eq!(max, Point::new(16., 11., 8.));
    assert_eq!(volume, 576.);
    assert_eq!(export(src, &file, false)["diagnostic"]["code"], "IO");
    assert_eq!(bytes, fs::read(&file).unwrap());
    fs::remove_file(file).unwrap();
}

#[test]
fn stl_rechecks_the_combined_print_and_leaves_no_partial_file() {
    for (name, src) in [
        (
            "overlap",
            "a=box(1,1,1)\nb=box(1,1,1) | translate(0.4,0.2,0.1)",
        ),
        ("precision", "a=box(1mm,1mm,1mm) | translate(100000m,0,0)"),
        ("touch", "a=box(1,1,1)\nb=box(1,1,1) | translate(1,0,0)"),
    ] {
        let file = output(name);
        let info = export(src, &file, false);
        assert_eq!(info["diagnostic"]["code"], "EXPORT", "{info}");
        assert!(!file.exists());
    }
    let file = output("multiple");
    let info = export("a=box(1,1,1)\nb=box(1,1,1) | translate(2,0,0)", &file, true);
    assert_eq!(info["output"]["bytes"], 84 + 24 * 50);
    fs::remove_file(file).unwrap();
}
