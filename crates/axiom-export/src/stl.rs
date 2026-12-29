//! Binary STL for slicers. STL itself has no standard units or up-axis field.
use super::{Encoded, normal, validate};
use axiom_geometry::{DEFAULT_SCAN_BUDGET, Mesh, Part, Point, Result};

/// Rotate Y up to Z up without reflecting the winding. Validate the coordinates
/// that a reader actually gets, including contacts between separate solids.
pub fn stl(parts: &[Part]) -> Result<Encoded> {
    validate(parts)?;
    let mut vertices = Vec::new();
    let mut triangles = Vec::new();
    let mut max_position_error_m = 0_f64;
    for part in parts {
        let mesh = &part.mesh;
        if mesh.triangles().is_empty() {
            return Err(format!("{} has no STL facets", part.name));
        }
        let offset = vertices.len();
        for &p in mesh.positions() {
            let oriented = Point::new(p.x, -p.z, p.y);
            let mm = (oriented * 1000.).as_vec3();
            if !mm.is_finite() {
                return Err(format!("{} exceeds STL range", part.name));
            }
            let decoded = mm.as_dvec3() / 1000.;
            max_position_error_m = max_position_error_m.max(decoded.distance(oriented));
            vertices.push(decoded);
        }
        for (id, &face) in mesh.triangles().iter().enumerate() {
            let n = normal(mesh.positions(), face);
            let indices = face.map(|i| i + offset as u32);
            if normal(&vertices, indices).dot(Point::new(n.x, -n.z, n.y)) <= 0. {
                return Err(format!(
                    "{} triangle {id} collapses or flips at STL precision, recenter or use OBJ",
                    part.name
                ));
            }
            triangles.push(indices);
        }
    }
    // STL readers typically weld equal coordinates. Reject a collision instead
    // of silently joining vertices or fusing touching parts.
    let mesh = Mesh::new(vertices, triangles)?;
    let mut unique = std::collections::HashSet::with_capacity(mesh.positions().len());
    for p in mesh.positions() {
        if !unique.insert(p.to_array().map(|v| if v == 0. { 0 } else { v.to_bits() })) {
            return Err(
                "coincident STL vertices, combine touching parts or export separately".into(),
            );
        }
    }
    drop(unique);
    if !mesh.inspect().passes_basic_checks {
        return Err("invalid topology after STL conversion".into());
    }
    mesh.check_intersections()
        .and_then(|()| mesh.check_shells(DEFAULT_SCAN_BUDGET))
        .map_err(|reason| {
            format!(
                "STL solid check failed ({reason}). Combine touching parts or export separately."
            )
        })?;

    let count = mesh.triangles().len();
    let mut bytes = Vec::with_capacity(84 + 50 * count);
    bytes.extend_from_slice(b"Axiom | millimetres | Z up");
    bytes.resize(80, 0);
    bytes.extend_from_slice(&(count as u32).to_le_bytes());
    for &face in mesh.triangles() {
        let n = normal(mesh.positions(), face)
            .try_normalize()
            .ok_or("invalid STL normal")?;
        for point in [n]
            .into_iter()
            .chain(face.map(|i| mesh.positions()[i as usize] * 1000.))
        {
            for coord in point.as_vec3().to_array() {
                bytes.extend_from_slice(&coord.to_le_bytes());
            }
        }
        bytes.extend_from_slice(&[0; 2]);
    }
    Ok(Encoded {
        bytes,
        max_position_error_m,
    })
}
