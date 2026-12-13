use super::*;

#[test]
fn project_reference_graph_handles_cycles_slices_and_same_path_replacements() {
    let mut g = Graph::default();
    let hit = g.insert("assets/renamed.png".into());
    let other = g.insert("assets/sheet.png".into());
    let a = g.insert("assets/a.prefab.ron".into());
    let b = g.insert("assets/b.prefab.ron".into());
    let c = g.insert("assets/c.mscene.ron".into());
    let original = AssetGuid([1; 16]);
    g.claim(original, hit);
    g.claim(AssetGuid([2; 16]), other);
    g.reference(a, "Image", Some(original), "assets/sheet.png", 2);
    g.reference(a, "Button", Some(original), "", 2);
    g.reference(a, "Image", Some(original), "assets/sheet.png", 2);
    g.reference(a, "A", None, "assets/b.prefab.ron", 0);
    g.reference(b, "B", None, "assets/a.prefab.ron", 0);
    g.reference(c, "C", None, "assets/b.prefab.ron", 0);
    g.reference(c, "Different slice", Some(original), "assets/renamed.png", 3);
    g.reference(c, "Uses replacement", None, "assets/sheet.png", 2);
    let result = g.finish("assets/renamed.png", 2, false);
    assert_eq!(result.owners.iter().map(|r| (r.path.as_str(), r.depth)).collect::<Vec<_>>(),
        [("assets/a.prefab.ron", 1), ("assets/b.prefab.ron", 2), ("assets/c.mscene.ron", 3)]);
    assert_eq!(result.owners[0].detail, "Button #2 (+1)");
    assert_eq!(result.owners[2].detail, "C · via assets/b.prefab.ron");
    assert_eq!(result.problem_count, 0);
}

#[test]
fn project_reference_graph_keeps_folder_edges_external_and_ambiguous_guids_unresolved() {
    let mut g = Graph::default();
    let a = g.insert("assets/Set/a.ron".into());
    let b = g.insert("assets/Set/b.ron".into());
    let c = g.insert("assets/Set2/c.ron".into());
    let d = g.insert("assets/d.ron".into());
    let e = g.insert("assets/e.ron".into());
    let shared = AssetGuid([7; 16]);
    g.claim(shared, a);
    g.claim(shared, e);
    g.reference(c, "Ambiguous", Some(shared), "assets/Set/a.ron", 0);
    g.reference(b, "Inside", None, "assets/Set/a.ron", 0);
    g.reference(a, "Outside", None, "assets/Set2/c.ron", 0);
    g.reference(d, "Owner", Some(AssetGuid::ZERO), r"assets\Set\b.ron", 0);
    let report = g.finish("assets/Set", 0, true);
    assert_eq!(report.problem_count, 2);
    assert_eq!(report.dependencies.len(), 1);
    assert_eq!(report.dependencies[0].path, "assets/Set2/c.ron");
    assert_eq!(report.owners.len(), 1);
    assert_eq!(report.owners[0].path, "assets/d.ron");
}
