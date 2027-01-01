use super::*;
use crate::cook::sources::{SourceItem, collect_sources};
use std::fs;

const MIN_OBJ: &str = "\
mtllib prop.mtl
v 0.0 0.0 0.0
v 1.0 0.0 0.0
v 0.0 1.0 0.0
vt 0.0 0.0
vt 1.0 0.0
vt 0.0 1.0
vn 0.0 0.0 1.0
usemtl matte
f 1/1/1 2/2/1 3/3/1
";

const MIN_MTL: &str = "\
newmtl matte
Kd 0.8 0.4 0.2
";

const MIN_FBX: &str = "\
; FBX 7.4.0 project file
Objects:  {
    Geometry: 1, \"Geometry::Tri\", \"Mesh\" {
        Vertices: *9 {
            a: 0,0,0,1,0,0,0,1,0
        }
        PolygonVertexIndex: *3 {
            a: 0,1,-3
        }
        GeometryElementNormal: 0 {
            MappingInformationType: \"ByPolygonVertex\"
            ReferenceInformationType: \"Direct\"
            Normals: *9 {
                a: 0,0,1,0,0,1,0,0,1
            }
        }
    }
}
";

#[test]
fn obj_with_mtl_and_fbx_cook_and_dependency_discovery() {
    let artifacts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts");
    fs::create_dir_all(&artifacts).unwrap();
    let stage = me_project::StagingDir::new(&artifacts).unwrap();
    let root = stage.path();
    let models = root.join("assets/models");
    fs::create_dir_all(&models).unwrap();

    let obj_path = models.join("prop.obj");
    let mtl_path = models.join("prop.mtl");
    let fbx_path = models.join("tri.fbx");
    fs::write(&obj_path, MIN_OBJ).unwrap();
    fs::write(&mtl_path, MIN_MTL).unwrap();
    fs::write(&fbx_path, MIN_FBX).unwrap();

    let mut sources = Vec::new();
    collect_sources(root, &models, true, root, false, &mut sources).unwrap();
    let mesh_paths: BTreeSet<_> = sources
        .iter()
        .filter_map(|item| match item {
            SourceItem::Mesh { path } => Some(path.clone()),
            _ => None,
        })
        .collect();
    assert!(mesh_paths.contains(&obj_path));
    assert!(mesh_paths.contains(&fbx_path));

    let obj_deps = model_dependencies(root, Path::new("assets/models/prop.obj"), MIN_OBJ.as_bytes()).unwrap();
    assert_eq!(obj_deps, vec![PathBuf::from("assets/models/prop.mtl")]);
    validate_model_dependencies(root, &obj_path, MIN_OBJ.as_bytes()).unwrap();

    let fbx_deps = model_dependencies(root, Path::new("assets/models/tri.fbx"), MIN_FBX.as_bytes()).unwrap();
    assert!(fbx_deps.is_empty());
    validate_model_dependencies(root, &fbx_path, MIN_FBX.as_bytes()).unwrap();

    let obj_model = me_asset::obj_import::cook_obj_model(&obj_path).unwrap();
    assert_eq!(obj_model.mesh.indices.len(), 3);
    assert!((obj_model.material.base_color[0] - 0.8).abs() < 1e-4);
    assert!(obj_model.valid_material_sections());

    let fbx_model = me_asset::fbx_import::cook_fbx_model(&fbx_path).unwrap();
    assert_eq!(fbx_model.mesh.indices.len(), 3);
}
