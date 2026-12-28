use axiom_geometry::{Glass, Palette, Part, Pattern, Point, Surface, Texture, cuboid};
#[test]
fn glb_extension_registry_and_pattern_metadata() {
    let s = Surface {
        color: Point::ONE,
        metallic: 0.,
        roughness: 0.,
        emission: 0.,
        texture: None,
        glass: Some(Glass {
            ior: 1.48,
            tint: Point::splat(0.8),
            distance_m: 0.03,
        }),
    };
    let p = Surface {
        glass: None,
        texture: Some(Texture {
            kind: Pattern::Stone,
            scale_m: 0.002,
            second: Point::ZERO,
        }),
        ..s
    };
    let parts = [1, 2].map(|i| Part {
        name: format!("part_{i}"),
        mesh: cuboid(Point::ONE).unwrap().with_material(i),
    });
    let glb = axiom_export::glb_with_finishes(&parts, &Palette::from([(1, s), (2, p)])).unwrap();
    let n = u32::from_le_bytes(glb.bytes[12..16].try_into().unwrap()) as usize;
    let doc: serde_json::Value = serde_json::from_slice(&glb.bytes[20..20 + n]).unwrap();
    let extensions = &doc["materials"][0]["extensions"];
    assert_eq!(extensions["KHR_materials_ior"]["ior"], 1.48);
    assert_eq!(
        extensions["KHR_materials_transmission"]["transmissionFactor"],
        1.
    );
    assert_eq!(
        extensions["KHR_materials_volume"]["attenuationDistance"],
        0.03
    );
    assert_eq!(doc["extensionsUsed"].as_array().unwrap().len(), 3);
    assert_eq!(
        doc["materials"][1]["extras"]["axiomPattern"]["kind"],
        "Stone"
    );
}
