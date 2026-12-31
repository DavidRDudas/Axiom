use axiom_csg::blend_path;
use axiom_geometry::{Point, Point2, Rotation, Transform, loft};
use std::f64::consts::TAU;

#[test]
fn two_curved_flanks_and_an_irregular_crease_in_any_orientation() {
    let section = |scale: f64| {
        (0..64)
            .map(|i| {
                let t = TAU * i as f64 / 64.;
                let wave = 0.003 * (3. * t).cos();
                Point2::new((0.042 + wave) * t.cos(), (0.029 + wave) * t.sin()) * scale
            })
            .collect::<Vec<_>>()
    };
    let rim = section(1.);
    let stock = loft(&[(0., &section(0.7)), (0.02, &rim), (0.04, &section(0.76))])
        .unwrap()
        .with_material(4);
    let seed = [0, 1].map(|i| Point::new(rim[i].x, 0.02, -rim[i].y));
    let law = [0.002, 0.005, 0.002];
    let mesh = blend_path(&stock, seed, law).unwrap();
    assert!(mesh.inspect().signed_volume < stock.inspect().signed_volume);
    assert!(mesh.labels().unwrap().iter().all(|f| f.material == 4));
    let t = Transform::from_rotation_translation(
        Rotation::from_rotation_x(0.38) * Rotation::from_rotation_z(-0.42),
        Point::splat(0.06),
    );
    let rotated = blend_path(
        &stock.transformed(t).unwrap(),
        seed.map(|p| t.transform_point3(p)),
        law,
    )
    .unwrap();
    assert_eq!(rotated.triangles(), mesh.triangles());
    assert!(
        mesh.positions()
            .iter()
            .zip(rotated.positions())
            .all(|(a, b)| t.transform_point3(*a).distance(*b) < 1e-10)
    );
}

#[test]
fn inward_root_adds_material() {
    let p = [
        [0., 0.],
        [40., 0.],
        [40., 10.],
        [18., 10.],
        [18., 30.],
        [0., 30.],
    ]
    .map(|a| Point2::from(a) * 0.001);
    let blank = axiom_geometry::revolve(&p, 64).unwrap();
    let seeds = [0., TAU / 64.].map(|t| Point::new(0.018 * t.cos(), 0.01, -0.018 * t.sin()));
    let rounded = blend_path(&blank, seeds, [0.002, 0.005, 0.002]).unwrap();
    assert!(rounded.inspect().signed_volume > blank.inspect().signed_volume);
    assert!(rounded.inspect().watertight);
}
