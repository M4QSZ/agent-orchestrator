//! Pruebas unitarias del router híbrido 3D, tarjetas de estilo y snippets MCP de Blender.

use super::*;

#[test]
fn builds_valid_mcp_snippet_for_audit_and_polish() {
    let dir = tempfile::tempdir().expect("tempdir");
    let snippet = build_mcp_snippet(
        dir.path(),
        &BlenderAuditOptions {
            mode: "polish".into(),
            blend_file: None,
            export_path: Some("out/sword.glb".into()),
            render_dir: Some("out/views".into()),
            max_tris: 10_000,
            retopo_quads: true,
            target_faces: Some(4000),
            separate_parts: Some("loose".into()),
            material_preset: Some("metal".into()),
            bake_pbr_dir: Some("out/pbr".into()),
            bake_res: 1024,
            rig_r15: true,
            ..Default::default()
        },
    );
    assert!(snippet.contains("mode='polish'"));
    assert!(snippet.contains("max_tris=10000"));
    assert!(snippet.contains("retopo_quads=True"));
    assert!(snippet.contains("target_faces=4000"));
    assert!(snippet.contains("separate_parts=r'loose'"));
    assert!(snippet.contains("material_preset=r'metal'"));
    assert!(snippet.contains("bake_pbr_dir=r'out/pbr'"));
    assert!(snippet.contains("rig_r15=True"));

    let ik = build_mcp_snippet(
        dir.path(),
        &BlenderAuditOptions {
            mode: "setup_ik".into(),
            ..Default::default()
        },
    );
    assert!(ik.contains("setup_r15_ik"));
    let sheet = build_mcp_snippet(
        dir.path(),
        &BlenderAuditOptions {
            mode: "contact_sheet".into(),
            contact_sheet_path: Some("sheet.jpg".into()),
            ..Default::default()
        },
    );
    assert!(sheet.contains("render_contact_sheet(r'sheet.jpg')"));
    let retarget = build_mcp_snippet(
        dir.path(),
        &BlenderAuditOptions {
            mode: "retarget_r15".into(),
            source_anim_path: Some("slash.fbx".into()),
            ..Default::default()
        },
    );
    assert!(retarget.contains("retarget_to_r15"));
    let art = build_mcp_snippet(
        dir.path(),
        &BlenderAuditOptions {
            mode: "articulate".into(),
            object_name: Some("Door".into()),
            joint_type: Some("hinge".into()),
            ..Default::default()
        },
    );
    assert!(art.contains("articulate_mechanical"));
}

#[test]
fn hybrid_3d_router_and_four_view_prompt_classify_accurately() {
    let organic = plan_3d_asset("personaje guerrero boss", Some("Roblox anime"));
    assert_eq!(organic.route, Route3DKind::OrganicNeuralThenPolish);
    assert!(organic.turnaround_prompt.contains("Orthographic 4-view"));
    assert!(organic.turnaround_prompt.contains("ZERO harsh shadows"));

    let hard = plan_3d_asset("espada medieval con pedestal", None);
    assert_eq!(hard.route, Route3DKind::HardSurfaceProcedural);

    let neon_sign = plan_3d_asset("cartel neon sci-fi cyberpunk", None);
    assert_eq!(neon_sign.route, Route3DKind::HardSurfaceProcedural);
    assert!(neon_sign.rationale.contains("Enum.Material.Neon"));

    let hybrid_pet = plan_3d_asset("mascota dragón con ojos neon", None);
    assert_eq!(hybrid_pet.route, Route3DKind::OrganicNeuralThenPolish);
    assert!(hybrid_pet.rationale.contains("HÍBRIDA"));
    assert!(
        hybrid_pet
            .recommended_steps
            .iter()
            .any(|s| s.contains("HÍBRIDO NEON"))
    );

    let dir = tempfile::tempdir().expect("tempdir");
    save_art_style(
        dir.path(),
        &ArtStyleCard {
            project_name: "Circuito del Puerto".into(),
            visual_style: "arcade GT racing semi-realistic".into(),
            palette: vec!["#FF2E4C".into(), "#1A1F2B".into()],
            max_tris_per_part: 7500,
            default_material_preset: "metal".into(),
            reference_notes: "clean headlights, grounded wheels".into(),
        },
    )
    .expect("save art style");
    let styled = plan_3d_asset_in(dir.path(), "coche deportivo GT", None);
    assert!(styled.turnaround_prompt.contains("arcade GT racing"));
    assert!(styled.turnaround_prompt.contains("#FF2E4C"));

    let pr = build_mcp_snippet(
        dir.path(),
        &BlenderAuditOptions {
            mode: "place_relative".into(),
            object_name: Some("Wheel_FL".into()),
            relation: Some("flush_left".into()),
            target_name: Some("Chassis".into()),
            ..Default::default()
        },
    );
    assert!(pr.contains("place_relative"));
    let xray = build_mcp_snippet(
        dir.path(),
        &BlenderAuditOptions {
            mode: "topology_xray".into(),
            ..Default::default()
        },
    );
    assert!(xray.contains("topology_xray"));
    let kit = build_mcp_snippet(
        dir.path(),
        &BlenderAuditOptions {
            mode: "spawn_kit".into(),
            kit_part: Some("car_chassis".into()),
            ..Default::default()
        },
    );
    assert!(kit.contains("spawn_kit_part(part_kind='car_chassis'"));

    let colab = colab_3d_playbook(dir.path());
    assert!(colab["model"].as_str().unwrap().contains("TripoSR"));
    assert!(
        colab["notebook_path"]
            .as_str()
            .unwrap()
            .contains("triposr_colab.ipynb")
    );

    let imp_snip = build_mcp_snippet(
        dir.path(),
        &BlenderAuditOptions {
            mode: "polish".into(),
            import_mesh: Some("raw/dragon.glb".into()),
            export_path: Some("out/dragon_roblox.glb".into()),
            retopo_quads: true,
            ..Default::default()
        },
    );
    assert!(imp_snip.contains("import_mesh=r'raw/dragon.glb'"));

    let pbr_snip = build_mcp_snippet(
        dir.path(),
        &BlenderAuditOptions {
            mode: "blender_to_roblox_pbr".into(),
            export_path: Some("out/crate_roblox.glb".into()),
            bake_res: 2048,
            max_tris: 25_000,
            target_studs: Some(6.0),
            studs_to_meters: true,
            ..Default::default()
        },
    );
    assert!(pbr_snip.contains("mod.blender_to_roblox_pbr("));
    assert!(pbr_snip.contains("bake_res=1024"));
    assert!(pbr_snip.contains("max_tris=10000"));
    assert!(pbr_snip.contains("target_studs=6"));
    assert!(pbr_snip.contains("studs_to_meters=True"));
    assert!(pbr_snip.contains("export_path=r'out/crate_roblox.glb'"));
}
