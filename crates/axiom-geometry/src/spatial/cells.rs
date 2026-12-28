//! Certify a surface made of elementary faces of a rectilinear grid.
//! Only neighbouring grid points may share an edge or face diagonal.
use super::*;

pub(super) fn certify(mesh: &Mesh) -> Option<IntersectionScan> {
    let r = &mesh.component_report().0;
    if !r.passes_basic_checks || r.components != 1 || r.vertices > 512 {
        return None;
    }
    let mut axes = [Vec::new(), Vec::new(), Vec::new()];
    for p in mesh.positions() {
        for k in 0..3 {
            if !axes[k].contains(&p[k]) {
                axes[k].push(p[k]);
                if axes[k].len() > 64 {
                    return None;
                }
            }
        }
    }
    let dims = axes.each_ref().map(Vec::len);
    let n = dims.iter().product::<usize>();
    if n > 512 {
        return None;
    }
    for axis in &mut axes {
        axis.sort_unstable_by(f64::total_cmp);
    }
    let index = |[i, j, k]: [usize; 3]| (k * dims[1] + j) * dims[0] + i;
    let mut used = vec![false; n];
    let mut lattice = Vec::with_capacity(r.vertices);
    for p in mesh.positions() {
        let v = [0, 1, 2].map(|k| axes[k].iter().position(|&x| x == p[k]).unwrap());
        if std::mem::replace(&mut used[index(v)], true) {
            return None;
        }
        lattice.push(v);
    }
    let mut counts = vec![[0u8; 3]; n];
    for t in mesh.triangles() {
        let [a, b, c] = t.map(|v| lattice[v as usize]);
        let lo = [0, 1, 2].map(|k| a[k].min(b[k]).min(c[k]));
        let span = [0, 1, 2].map(|k| a[k].max(b[k]).max(c[k]) - lo[k]);
        let k = span.iter().position(|&s| s == 0)?;
        if span[(k + 1) % 3] != 1 || span[(k + 2) % 3] != 1 {
            return None;
        }
        // Closed topology pairs each diagonal. A third triangle would
        // allow both diagonals and overlapping sheets on one rectangle.
        let count = &mut counts[index(lo)][k];
        *count += 1;
        if *count > 2 {
            return None;
        }
    }
    Some(IntersectionScan {
        complete: true,
        budget: DEFAULT_SCAN_BUDGET,
        work: r.triangles,
        certificate: Some("rectilinear_cells"),
        ..Default::default()
    })
}
