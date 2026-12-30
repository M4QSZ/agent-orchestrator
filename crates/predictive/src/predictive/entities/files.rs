use super::WorkspaceEntityIndex;

/// Entrada pre-normalizada de archivo del workspace para búsqueda `<20 µs` sin allocs por tecla.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceFileEntry {
    pub rel_path: String,
    pub lower_rel: String,
    pub lower_base: String,
}

impl WorkspaceFileEntry {
    pub fn from_rel_path(raw: &str) -> Option<Self> {
        let rel_path = raw.trim().replace('\\', "/");
        if rel_path.is_empty() {
            return None;
        }
        let lower_rel = rel_path.to_ascii_lowercase();
        let lower_base = lower_rel
            .rsplit('/')
            .next()
            .unwrap_or(&lower_rel)
            .to_string();
        Some(Self {
            rel_path,
            lower_rel,
            lower_base,
        })
    }
}

impl WorkspaceEntityIndex {
    /// Busca archivos del workspace pre-normalizados (prefijo basename > prefijo ruta > segmento `/` > subcadena).
    pub fn match_workspace_files(&self, query_low: &str, limit: usize) -> Vec<String> {
        if query_low.is_empty() || limit == 0 || self.workspace_files.is_empty() {
            return Vec::new();
        }
        let mut prefix_hits: Vec<String> = Vec::new();
        let mut segment_hits: Vec<String> = Vec::new();
        let mut sub_hits: Vec<String> = Vec::new();
        let has_slash = query_low.contains('/');
        for f in &self.workspace_files {
            if f.lower_base.starts_with(query_low) || f.lower_rel.starts_with(query_low) {
                prefix_hits.push(f.rel_path.clone());
                if prefix_hits.len() >= limit {
                    break;
                }
            } else if has_slash && segment_hits.len() < limit / 2 + 8 {
                let matched_seg = f
                    .lower_rel
                    .match_indices('/')
                    .any(|(idx, _)| f.lower_rel[idx + 1..].starts_with(query_low));
                if matched_seg {
                    segment_hits.push(f.rel_path.clone());
                }
            } else if sub_hits.len() < limit / 2 && f.lower_rel.contains(query_low) {
                sub_hits.push(f.rel_path.clone());
            }
        }
        if prefix_hits.len() < limit {
            let need = limit - prefix_hits.len();
            prefix_hits.extend(segment_hits.into_iter().take(need));
        }
        if prefix_hits.len() < limit {
            let need = limit - prefix_hits.len();
            prefix_hits.extend(sub_hits.into_iter().take(need));
        }
        prefix_hits
    }
}
