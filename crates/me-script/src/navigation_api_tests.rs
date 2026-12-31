use super::*;
use me_base::Vec3;
use me_nav::{BakedNavMesh3D, NavBakeSettings3D, NavPoly3D};

fn single_quad_mesh(x_offset: f32) -> Arc<NavMesh3D> {
    let mut baked = BakedNavMesh3D::empty(NavBakeSettings3D::default());
    let lo = Vec3::new(x_offset, 0.0, -2.0);
    let hi = Vec3::new(x_offset + 4.0, 0.0, 2.0);
    baked.vertices.extend([lo.to_array(), [x_offset, 0.0, 2.0], hi.to_array(), [x_offset + 4.0, 0.0, -2.0]]);
    baked.polygons.push(NavPoly3D {
        vertex_indices: vec![0, 1, 2, 3],
        neighbors: vec![None; 4],
        island_id: 0,
        area_m2: 16.0,
        aabb_min: lo.to_array(),
        aabb_max: hi.to_array(),
    });
    baked.triangles.extend([[0, 1, 2], [0, 2, 3]]);
    baked.triangle_poly_ids.extend([0, 0]);
    baked.bounds_min = lo.to_array();
    baked.bounds_max = hi.to_array();
    baked.island_count = 1;
    Arc::new(NavMesh3D::from_baked(baked))
}

#[test]
fn parse_agent_type_id_validates_u32_range() {
    assert_eq!(parse_agent_type_id(None), Ok(0));
    assert_eq!(parse_agent_type_id(Some(0.0)), Ok(0));
    assert_eq!(parse_agent_type_id(Some(1.0)), Ok(1));
    assert_eq!(parse_agent_type_id(Some(f64::from(u32::MAX))), Ok(u32::MAX));
    for bad in [-1.0, 0.5, f64::NAN, f64::INFINITY, f64::NEG_INFINITY, f64::from(u32::MAX) + 1.0] {
        assert!(parse_agent_type_id(Some(bad)).is_err(), "expected error for {bad}");
    }
}

#[test]
fn snapshot_queries_agent_types_independently() {
    let mut snapshot = NavMeshSnapshot::default();
    snapshot.meshes.insert(0, single_quad_mesh(0.0));
    snapshot.meshes.insert(1, single_quad_mesh(20.0));

    assert_eq!(snapshot.find(0, [0.5, 0.0, 0.0], [3.5, 0.0, 0.0], Default::default()).status, NavPathStatus3D::Complete);
    assert_eq!(snapshot.find(0, [20.5, 0.0, 0.0], [23.5, 0.0, 0.0], Default::default()).status, NavPathStatus3D::InvalidStart);
    assert_eq!(snapshot.find(1, [20.5, 0.0, 0.0], [23.5, 0.0, 0.0], Default::default()).status, NavPathStatus3D::Complete);
    assert_eq!(snapshot.find(1, [0.5, 0.0, 0.0], [3.5, 0.0, 0.0], Default::default()).status, NavPathStatus3D::InvalidStart);
    assert_eq!(snapshot.find(2, [0.5, 0.0, 0.0], [3.5, 0.0, 0.0], Default::default()).status, NavPathStatus3D::NavMeshUnavailable);

    let single = NavMeshSnapshot::from_single(Some(single_quad_mesh(0.0)), Arc::from([]));
    assert_eq!(single.find(0, [0.5, 0.0, 0.0], [3.5, 0.0, 0.0], Default::default()).status, NavPathStatus3D::Complete);
    assert_eq!(single.find(1, [0.5, 0.0, 0.0], [3.5, 0.0, 0.0], Default::default()).status, NavPathStatus3D::NavMeshUnavailable);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn find_path_script_respects_agent_type_id_option_and_status_field() {
    use crate::{
        LoadedScriptModule, ScriptComponents, ScriptHost, ScriptHostAdapter,
        ScriptPlugin, ScriptSessionOptions, ScriptSlot, ScriptSourceLoader,
        begin_play_session, end_play_session,
    };
    use me_app::App;
    use me_ecs::{Entity, LocalTransform, World};

    struct MultiNavAdapter {
        humanoid: Arc<NavMesh3D>,
        giant: Arc<NavMesh3D>,
    }

    impl ScriptHostAdapter for MultiNavAdapter {
        fn navigation_meshes(&self, _world: &World) -> BTreeMap<u32, Arc<NavMesh3D>> {
            BTreeMap::from([(0, self.humanoid.clone()), (1, self.giant.clone())])
        }
        fn navigation_agent(&self, _world: &World, _entity: Entity) -> Option<ScriptAgentStatus3D> {
            Some(ScriptAgentStatus3D {
                enabled: true,
                state: AgentState::Stopped,
                path_status: None,
                has_path: false,
                velocity: [0.0; 3],
                speed: 0.0,
                remaining_distance: 0.0,
                destination: None,
                waypoint_count: 0,
                current_waypoint_index: 0,
                avoidance: NavAvoidanceSettings3D::default(),
                agent_type_id: 1,
            })
        }
    }

    struct Source;
    impl ScriptSourceLoader for Source {
        fn load(&self, _: Option<me_base::AssetGuid>, path: &str) -> Result<LoadedScriptModule, crate::ScriptError> {
            Ok(LoadedScriptModule {
                module_specifier: path.into(),
                source_map_v3: None,
                content_blake3: [9; 32],
                executable_js: r#"
                    export default {
                        onAwake(ctx) {
                            if (ctx.getAgentStatus()?.agentTypeId !== 1) throw Error("missing agentTypeId");
                            if (ctx.findPath3D([0.5, 0, 0], [3.5, 0, 0]).status !== "Complete") throw Error("default type 0");
                            if (ctx.findPath3D([20.5, 0, 0], [23.5, 0, 0], { agentTypeId: 1 }).status !== "Complete") throw Error("type 1");
                            if (ctx.findPath3D([0.5, 0, 0], [3.5, 0, 0], { agentTypeId: 1 }).status !== "InvalidStart") throw Error("type 1 isolation");
                            if (ctx.findPath3D([0.5, 0, 0], [3.5, 0, 0], { agentTypeId: 2 }).status !== "NavMeshUnavailable") throw Error("missing type 2");
                            for (const bad of [-1, 1.5, NaN, Infinity, 4294967296]) {
                                let threw = false;
                                try { ctx.findPath3D([0, 0, 0], [1, 0, 0], { agentTypeId: bad }); }
                                catch (e) { threw = e instanceof RangeError; }
                                if (!threw) throw Error("expected RangeError for " + bad);
                            }
                            let threwType = false;
                            try { ctx.findPath3D([0, 0, 0], [1, 0, 0], { agentTypeId: "1" }); }
                            catch (e) { threwType = e instanceof TypeError; }
                            if (!threwType) throw Error("expected TypeError for string agentTypeId");
                        }
                    };
                "#.into(),
            })
        }
    }

    let mut app = App::new();
    app.add_plugin(ScriptPlugin);
    let scripts = ScriptComponents::from_slots(
        vec![ScriptSlot { slot_id: 1, script_path: "assets/multi_nav.js".into(), ..Default::default() }],
        2,
    );
    app.world.spawn((LocalTransform::IDENTITY, scripts));
    let mut options = ScriptSessionOptions::editor(std::path::Path::new(""), None).with_adapter(MultiNavAdapter {
        humanoid: single_quad_mesh(0.0),
        giant: single_quad_mesh(20.0),
    });
    options.loader = Some(Arc::new(Source));
    begin_play_session(&mut app.world, options).unwrap();
    let logs = app.world.non_send_mut::<ScriptHost>().drain_logs();
    assert!(logs.iter().all(|log| log.fault_kind.is_none()), "{logs:?}");
    end_play_session(&mut app.world);
}
