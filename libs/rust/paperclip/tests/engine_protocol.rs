use paperclip::{validate_graph, MemoryFileLoader, PcGraph};
use paperclip::engine::EngineRegistry;

#[test]
fn zero_rust_custom_target_compiles_via_generic_json_registry() {
    let mut reg = EngineRegistry::new();
    reg.register_json_schema(
        r#"{
            "id": "three/scene",
            "label": "Three.js Scene",
            "description": "Custom JS-only 3D renderer",
            "allowUnknownElements": false,
            "elements": [
                { "tag": "Scene", "description": "Root 3D scene", "allowedArgs": ["bg"], "strictArgs": true },
                { "tag": "Mesh", "description": "3D mesh", "allowedArgs": ["geometry", "color"], "strictArgs": true }
            ],
            "triggers": []
        }"#,
    )
    .unwrap();

    let mem = MemoryFileLoader::default().with_file(
        "world.pc",
        r##"
target three/scene
token sky = #09101d
public component World {
  prop spins = 1.5
  render Scene main(bg: var(sky)) {
    Mesh orb(geometry: "icosahedron", color: #ff66aa)
  }
}
"##,
    );
    let graph = PcGraph::load("world.pc", &mem).unwrap();
    let diags = validate_graph(&graph, &reg.schema_registry());
    assert!(diags.is_empty(), "expected clean validation, got: {diags:?}");

    let compiled = reg.compile(&graph).unwrap();
    assert_eq!(compiled.target_id, "three/scene");
    assert_eq!(compiled.payload["tokens"]["sky"], "#09101d");
    assert_eq!(
        compiled.payload["components"][0]["root"]["args"]["bg"],
        "#09101d"
    );
    assert_eq!(compiled.nodes.len(), 1);
    assert_eq!(compiled.nodes[0].children[0].label, "Mesh orb");
}
