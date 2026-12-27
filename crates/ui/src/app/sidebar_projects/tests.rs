use super::*;

#[test]
fn assign_and_reorder_project_sections_cleanly() {
    let mut sections = vec![
        ProjectSection {
            id: "s1".into(),
            name: "Clientes".into(),
            projects: vec!["/repo/a".into()],
            collapsed: true,
        },
        ProjectSection {
            id: "s2".into(),
            name: "Personal".into(),
            projects: vec![],
            collapsed: true,
        },
    ];

    assign_project_path_in_sections(&mut sections, "/repo/a", Some("s2"));
    assert!(sections[0].projects.is_empty());
    assert_eq!(sections[1].projects, vec!["/repo/a"]);
    assert!(!sections[1].collapsed);

    assign_project_path_in_sections(&mut sections, "/repo/a", None);
    assert!(sections[1].projects.is_empty());

    assert!(reorder_project_section(&mut sections, "s2", -1));
    assert_eq!(sections[0].id, "s2");
    assert!(!reorder_project_section(&mut sections, "s2", -1));

    // Drag-and-drop section reordering
    sections.push(ProjectSection {
        id: "s3".into(),
        name: "Archivo".into(),
        projects: vec![],
        collapsed: false,
    });
    assert!(drop_section_onto_section(&mut sections, "s3", "s2"));
    assert_eq!(
        sections.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
        vec!["s3", "s2", "s1"]
    );
    assert!(!drop_section_onto_section(&mut sections, "s3", "s3"));
}

#[test]
fn reorder_and_drop_projects_inside_and_outside_sections() {
    let mut sections = vec![ProjectSection {
        id: "s1".into(),
        name: "Clientes".into(),
        projects: vec!["/repo/a".into(), "/repo/b".into(), "/repo/c".into()],
        collapsed: false,
    }];
    let mut open_projects = vec![
        PathBuf::from("/repo/a"),
        PathBuf::from("/repo/x"),
        PathBuf::from("/repo/b"),
        PathBuf::from("/repo/y"),
        PathBuf::from("/repo/z"),
    ];

    // Reorder inside section
    assert!(reorder_project_in_section(&mut sections, "s1", "/repo/c", -1));
    assert_eq!(sections[0].projects, vec!["/repo/a", "/repo/c", "/repo/b"]);

    // Drag-and-drop inside section: move /repo/b onto /repo/a -> moves before /repo/a
    assert!(drop_project_onto_project(
        &mut sections,
        &mut open_projects,
        Path::new("/repo/b"),
        Path::new("/repo/a"),
    ));
    assert_eq!(sections[0].projects, vec!["/repo/b", "/repo/a", "/repo/c"]);

    // Reorder unassigned projects outside sections (skips assigned entries cleanly)
    assert!(reorder_unassigned_project(
        &sections,
        &mut open_projects,
        Path::new("/repo/y"),
        -1,
    ));
    let unassigned: Vec<&str> = open_projects
        .iter()
        .filter(|p| !sections[0].projects.iter().any(|s| s == &p.display().to_string()))
        .map(|p| p.to_str().unwrap())
        .collect();
    assert_eq!(unassigned, vec!["/repo/y", "/repo/x", "/repo/z"]);

    // Drag-and-drop unassigned /repo/z onto /repo/y -> moves before /repo/y
    assert!(drop_project_onto_project(
        &mut sections,
        &mut open_projects,
        Path::new("/repo/z"),
        Path::new("/repo/y"),
    ));
    let unassigned_after: Vec<&str> = open_projects
        .iter()
        .filter(|p| !sections[0].projects.iter().any(|s| s == &p.display().to_string()))
        .map(|p| p.to_str().unwrap())
        .collect();
    assert_eq!(unassigned_after, vec!["/repo/z", "/repo/y", "/repo/x"]);

    // Drag project from inside section onto an unassigned project -> detaches and places at target
    assert!(drop_project_onto_project(
        &mut sections,
        &mut open_projects,
        Path::new("/repo/a"),
        Path::new("/repo/y"),
    ));
    assert_eq!(sections[0].projects, vec!["/repo/b", "/repo/c"]);
    let pos_a = open_projects.iter().position(|p| p == Path::new("/repo/a")).unwrap();
    let pos_y = open_projects.iter().position(|p| p == Path::new("/repo/y")).unwrap();
    assert!(pos_a <= pos_y);
}

#[test]
fn multi_expand_auto_reveal_and_relink_collections() {
    let mut open_projects = vec![PathBuf::from("/repo/a"), PathBuf::from("/repo/b")];
    let mut collapsed = HashSet::from([PathBuf::from("/repo/a")]);
    let mut pinned = HashSet::from([PathBuf::from("/repo/a")]);
    let mut expanded_all = HashSet::from([PathBuf::from("/repo/a")]);
    let mut sections = vec![ProjectSection {
        id: "s1".into(),
        name: "Suite".into(),
        projects: vec!["/repo/a".into()],
        collapsed: true,
    }];

    // Collapsed folder and collapsed section both hide /repo/a, while /repo/b stays visible-expanded.
    assert!(!is_folder_visible_expanded(
        Path::new("/repo/a"),
        &open_projects,
        &collapsed,
        &sections
    ));
    assert!(is_folder_visible_expanded(
        Path::new("/repo/b"),
        &open_projects,
        &collapsed,
        &sections
    ));

    // Auto-reveal expands both the folder and its parent section without collapsing /repo/b.
    expand_project_and_section(Path::new("/repo/a"), &mut collapsed, &mut sections);
    assert!(!sections[0].collapsed);
    assert!(is_folder_visible_expanded(
        Path::new("/repo/a"),
        &open_projects,
        &collapsed,
        &sections
    ));
    assert!(is_folder_visible_expanded(
        Path::new("/repo/b"),
        &open_projects,
        &collapsed,
        &sections
    ));

    // Relinking /repo/a -> /repo/a-real preserves section, pin, expanded_all, and order.
    relink_project_in_collections(
        Path::new("/repo/a"),
        Path::new("/repo/a-real"),
        &mut open_projects,
        &mut sections,
        &mut pinned,
        &mut collapsed,
        &mut expanded_all,
    );
    assert_eq!(open_projects, vec![PathBuf::from("/repo/a-real"), PathBuf::from("/repo/b")]);
    assert_eq!(sections[0].projects, vec!["/repo/a-real"]);
    assert!(pinned.contains(Path::new("/repo/a-real")));
    assert!(expanded_all.contains(Path::new("/repo/a-real")));
}
