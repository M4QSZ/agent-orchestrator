use super::*;

/// Helper puro para asignar una ruta de proyecto a una sección (o quitarla de todas si `section_id` es `None`).
pub(in crate::app) fn assign_project_path_in_sections(
    sections: &mut [ProjectSection],
    project_path: &str,
    target_section_id: Option<&str>,
) {
    for sec in sections.iter_mut() {
        sec.projects.retain(|p| p != project_path);
    }
    if let Some(target_id) = target_section_id
        && let Some(sec) = sections.iter_mut().find(|s| s.id == target_id)
    {
        sec.projects.push(project_path.to_string());
        sec.collapsed = false;
    }
}

/// Helper puro para reordenar secciones arrastrando una sección sobre otra.
pub(in crate::app) fn drop_section_onto_section(
    sections: &mut Vec<ProjectSection>,
    dragged_section_id: &str,
    target_section_id: &str,
) -> bool {
    if dragged_section_id == target_section_id {
        return false;
    }
    let Some(from_idx) = sections.iter().position(|s| s.id == dragged_section_id) else {
        return false;
    };
    let Some(to_idx) = sections.iter().position(|s| s.id == target_section_id) else {
        return false;
    };
    let item = sections.remove(from_idx);
    sections.insert(to_idx, item);
    true
}

/// Helper puro para reordenar secciones (`delta = -1` subir, `+1` bajar).
#[allow(dead_code)]
pub(in crate::app) fn reorder_project_section(
    sections: &mut [ProjectSection],
    section_id: &str,
    delta: isize,
) -> bool {
    let Some(pos) = sections.iter().position(|s| s.id == section_id) else {
        return false;
    };
    let next = pos as isize + delta;
    if next < 0 || next >= sections.len() as isize {
        return false;
    }
    sections.swap(pos, next as usize);
    true
}

/// Helper puro para reordenar un proyecto dentro de una sección (`delta = -1` subir, `+1` bajar).
#[allow(dead_code)]
pub(in crate::app) fn reorder_project_in_section(
    sections: &mut [ProjectSection],
    section_id: &str,
    project_path: &str,
    delta: isize,
) -> bool {
    let Some(sec) = sections.iter_mut().find(|s| s.id == section_id) else {
        return false;
    };
    let Some(pos) = sec.projects.iter().position(|p| p == project_path) else {
        return false;
    };
    let next = pos as isize + delta;
    if next < 0 || next >= sec.projects.len() as isize {
        return false;
    }
    sec.projects.swap(pos, next as usize);
    true
}

/// Helper puro para reordenar un proyecto fuera de secciones (sin asignar) en `open_projects`.
#[allow(dead_code)]
pub(in crate::app) fn reorder_unassigned_project(
    sections: &[ProjectSection],
    open_projects: &mut [PathBuf],
    project_path: &Path,
    delta: isize,
) -> bool {
    let assigned: HashSet<&str> = sections
        .iter()
        .flat_map(|s| s.projects.iter().map(String::as_str))
        .collect();
    let unassigned_indices: Vec<usize> = open_projects
        .iter()
        .enumerate()
        .filter(|(_, p)| !assigned.contains(p.display().to_string().as_str()))
        .map(|(ix, _)| ix)
        .collect();
    let Some(pos_in_unassigned) = unassigned_indices
        .iter()
        .position(|&ix| open_projects[ix] == project_path)
    else {
        return false;
    };
    let next_in_unassigned = pos_in_unassigned as isize + delta;
    if next_in_unassigned < 0 || next_in_unassigned >= unassigned_indices.len() as isize {
        return false;
    }
    open_projects.swap(
        unassigned_indices[pos_in_unassigned],
        unassigned_indices[next_in_unassigned as usize],
    );
    true
}

/// Helper puro para soltar un proyecto sobre otro proyecto (reordena dentro de su sección,
/// mueve entre secciones a esa posición exacta, o reordena fuera de secciones).
pub(in crate::app) fn drop_project_onto_project(
    sections: &mut [ProjectSection],
    open_projects: &mut Vec<PathBuf>,
    dragged_path: &Path,
    target_path: &Path,
) -> bool {
    if dragged_path == target_path {
        return false;
    }
    let dragged_key = dragged_path.display().to_string();
    let target_key = target_path.display().to_string();

    if let Some(target_sec_ix) = sections
        .iter()
        .position(|s| s.projects.iter().any(|p| p == &target_key))
    {
        let same_section = sections[target_sec_ix]
            .projects
            .iter()
            .any(|p| p == &dragged_key);
        if same_section {
            let Some(from_idx) = sections[target_sec_ix]
                .projects
                .iter()
                .position(|p| p == &dragged_key)
            else {
                return false;
            };
            let Some(to_idx) = sections[target_sec_ix]
                .projects
                .iter()
                .position(|p| p == &target_key)
            else {
                return false;
            };
            let item = sections[target_sec_ix].projects.remove(from_idx);
            sections[target_sec_ix].projects.insert(to_idx, item);
        } else {
            for sec in sections.iter_mut() {
                sec.projects.retain(|p| p != &dragged_key);
            }
            let to_idx = sections[target_sec_ix]
                .projects
                .iter()
                .position(|p| p == &target_key)
                .unwrap_or(sections[target_sec_ix].projects.len());
            sections[target_sec_ix].projects.insert(to_idx, dragged_key);
            sections[target_sec_ix].collapsed = false;
        }
        return true;
    }

    // Target está fuera de secciones: quitar `dragged` de cualquier sección y reordenar en `open_projects`.
    let mut was_in_section = false;
    for sec in sections.iter_mut() {
        let before = sec.projects.len();
        sec.projects.retain(|p| p != &dragged_key);
        if sec.projects.len() != before {
            was_in_section = true;
        }
    }
    if !open_projects.iter().any(|p| p == target_path) {
        open_projects.push(target_path.to_path_buf());
    }
    if !open_projects.iter().any(|p| p == dragged_path) {
        open_projects.push(dragged_path.to_path_buf());
    }
    if was_in_section {
        open_projects.retain(|p| p != dragged_path);
        let to_idx = open_projects
            .iter()
            .position(|p| p == target_path)
            .unwrap_or(open_projects.len());
        open_projects.insert(to_idx, dragged_path.to_path_buf());
    } else {
        let Some(from_idx) = open_projects.iter().position(|p| p == dragged_path) else {
            return false;
        };
        let Some(to_idx) = open_projects.iter().position(|p| p == target_path) else {
            return false;
        };
        let item = open_projects.remove(from_idx);
        open_projects.insert(to_idx, item);
    }
    true
}

pub(in crate::app) fn expand_project_and_section(
    dir: &Path,
    collapsed_folders: &mut HashSet<PathBuf>,
    project_sections: &mut [ProjectSection],
) {
    if is_general_chat_dir(dir) {
        return;
    }
    collapsed_folders.remove(dir);
    let dir_key = dir.display().to_string();
    for sec in project_sections.iter_mut() {
        let contains = if cfg!(windows) {
            sec.projects.iter().any(|p| p.eq_ignore_ascii_case(&dir_key))
        } else {
            sec.projects.iter().any(|p| p == &dir_key)
        };
        if contains {
            sec.collapsed = false;
        }
    }
}

pub(in crate::app) fn is_folder_visible_expanded(
    dir: &Path,
    open_projects: &[PathBuf],
    collapsed_folders: &HashSet<PathBuf>,
    project_sections: &[ProjectSection],
) -> bool {
    if is_general_chat_dir(dir)
        || !open_projects.iter().any(|p| p == dir)
        || collapsed_folders.contains(dir)
    {
        return false;
    }
    if !project_sections.iter().any(|sec| sec.collapsed) {
        return true;
    }
    let matches_key = |p: &str, key: &str| {
        if cfg!(windows) {
            p.eq_ignore_ascii_case(key)
        } else {
            p == key
        }
    };
    match dir.to_str() {
        Some(dir_key) => !project_sections
            .iter()
            .any(|sec| sec.collapsed && sec.projects.iter().any(|p| matches_key(p, dir_key))),
        None => {
            let dir_key = dir.to_string_lossy();
            !project_sections.iter().any(|sec| {
                sec.collapsed
                    && sec
                        .projects
                        .iter()
                        .any(|p| matches_key(p, dir_key.as_ref()))
            })
        }
    }
}

pub(in crate::app) fn relink_project_in_collections(
    old_dir: &Path,
    new_dir: &Path,
    open_projects: &mut Vec<PathBuf>,
    project_sections: &mut [ProjectSection],
    pinned_projects: &mut HashSet<PathBuf>,
    collapsed_folders: &mut HashSet<PathBuf>,
    expanded_folder_all: &mut HashSet<PathBuf>,
) {
    let already_open = open_projects.iter().any(|p| p == new_dir);
    if already_open {
        open_projects.retain(|p| p != old_dir);
    } else if let Some(slot) = open_projects.iter_mut().find(|p| p.as_path() == old_dir) {
        *slot = new_dir.to_path_buf();
    } else {
        open_projects.push(new_dir.to_path_buf());
    }

    let old_key = old_dir.display().to_string();
    let new_key = new_dir.display().to_string();
    for sec in project_sections.iter_mut() {
        let mut touched = false;
        let has_new = if cfg!(windows) {
            sec.projects.iter().any(|p| p.eq_ignore_ascii_case(&new_key))
        } else {
            sec.projects.iter().any(|p| p == &new_key)
        };
        if has_new {
            let before = sec.projects.len();
            if cfg!(windows) {
                sec.projects.retain(|p| !p.eq_ignore_ascii_case(&old_key));
            } else {
                sec.projects.retain(|p| p != &old_key);
            }
            if sec.projects.len() != before {
                touched = true;
            }
        } else {
            for item in &mut sec.projects {
                let matches = if cfg!(windows) {
                    item.eq_ignore_ascii_case(&old_key)
                } else {
                    *item == old_key
                };
                if matches {
                    *item = new_key.clone();
                    touched = true;
                }
            }
        }
        if touched {
            sec.collapsed = false;
        }
    }

    if pinned_projects.remove(old_dir) {
        pinned_projects.insert(new_dir.to_path_buf());
    }
    collapsed_folders.remove(old_dir);
    collapsed_folders.remove(new_dir);
    if expanded_folder_all.remove(old_dir) {
        expanded_folder_all.insert(new_dir.to_path_buf());
    }
}
