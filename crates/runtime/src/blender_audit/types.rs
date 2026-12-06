//! Tipos de opciones, tarjetas de estilo (`.cockpit/art_style.json`) y planes de ruteo 3D.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Opciones de ejecución para las operaciones de auditoría, pulido, rigging y kitbashing en Blender.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlenderAuditOptions {
    /// Modo de operación (`audit`, `polish`, `setup_ik`, `cage_atlas`, `spawn_kit`, etc.).
    pub mode: String,
    /// Archivo `.blend` opcional para ejecución headless (`blender --background`).
    pub blend_file: Option<String>,
    /// Malla cruda opcional (`.glb`/`.gltf`/`.obj`/`.fbx`/`.stl`) para importar y pulir en un paso.
    #[serde(default)]
    pub import_mesh: Option<String>,
    /// Ruta de exportación opcional (`.glb` o `.fbx`) para `mode == "polish"`.
    pub export_path: Option<String>,
    /// Carpeta de salida opcional para renders de auditoría de 4 vistas.
    pub render_dir: Option<String>,
    /// Límite máximo de triángulos por MeshPart (límite duro de Roblox: 10,000).
    pub max_tris: u32,
    /// Activa retopología Quadriflow en CPU antes de decimar.
    #[serde(default)]
    pub retopo_quads: bool,
    /// Conteo objetivo de caras quads para Quadriflow.
    #[serde(default)]
    pub target_faces: Option<u32>,
    /// Separación determinista de piezas (`"loose"` o `"material"`).
    #[serde(default)]
    pub separate_parts: Option<String>,
    /// Preset procedural de material (`"wood"`, `"metal"`, `"stone"`, `"stylized_roblox"`).
    #[serde(default)]
    pub material_preset: Option<String>,
    /// Carpeta opcional para hornear mapas PBR (Albedo/Normal/Roughness/AO).
    #[serde(default)]
    pub bake_pbr_dir: Option<String>,
    /// Resolución de texturas PBR horneadas (por defecto 1024).
    #[serde(default = "default_bake_res")]
    pub bake_res: u32,
    /// Añade un rig estándar Roblox R15 con pesos automáticos por CPU.
    #[serde(default)]
    pub rig_r15: bool,
    #[serde(default)]
    pub source_anim_path: Option<String>,
    #[serde(default)]
    pub contact_sheet_path: Option<String>,
    #[serde(default)]
    pub object_name: Option<String>,
    #[serde(default)]
    pub joint_type: Option<String>,
    #[serde(default)]
    pub joint_axis: Option<String>,
    #[serde(default)]
    pub hinge_edge: Option<String>,
    #[serde(default)]
    pub min_limit: Option<f64>,
    #[serde(default)]
    pub max_limit: Option<f64>,
    #[serde(default)]
    pub target_name: Option<String>,
    #[serde(default)]
    pub relation: Option<String>,
    #[serde(default)]
    pub margin: Option<f64>,
    #[serde(default)]
    pub mesh_op_name: Option<String>,
    #[serde(default)]
    pub bevel_width: Option<f64>,
    #[serde(default)]
    pub bevel_segments: Option<u32>,
    #[serde(default)]
    pub kit_part: Option<String>,
    #[serde(default)]
    pub scale: Option<f64>,
    #[serde(default)]
    pub checkpoint_tag: Option<String>,
    #[serde(default)]
    pub wireframe: Option<bool>,
    /// Altura objetivo opcional en studs de Roblox (`1 stud = 0.28m`) para `blender_to_roblox_pbr`.
    #[serde(default)]
    pub target_studs: Option<f64>,
    /// Si es `true`, convierte escala 1 BU = 1 stud multiplicando por `0.28m`.
    #[serde(default)]
    pub studs_to_meters: bool,
}

/// Tarjeta de estilo artístico 3D por proyecto (`.cockpit/art_style.json`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArtStyleCard {
    pub project_name: String,
    pub visual_style: String,
    #[serde(default)]
    pub palette: Vec<String>,
    #[serde(default = "default_max_tris")]
    pub max_tris_per_part: u32,
    #[serde(default = "default_mat_preset")]
    pub default_material_preset: String,
    #[serde(default)]
    pub reference_notes: String,
}

fn default_max_tris() -> u32 {
    8_000
}

fn default_mat_preset() -> String {
    "stylized_roblox".to_string()
}

fn default_bake_res() -> u32 {
    1024
}

/// Carga la tarjeta `.cockpit/art_style.json` del proyecto si existe.
pub fn load_art_style(project_root: &Path) -> Option<ArtStyleCard> {
    let path = project_root.join(".cockpit").join("art_style.json");
    std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
}

/// Guarda atómicamente la tarjeta `.cockpit/art_style.json` en el proyecto.
pub fn save_art_style(project_root: &Path, card: &ArtStyleCard) -> Result<PathBuf, String> {
    let path = project_root.join(".cockpit").join("art_style.json");
    let bytes = serde_json::to_vec_pretty(card)
        .map_err(|e| format!("Failed serializing art_style.json: {e}"))?;
    crate::workspace_state::atomic_write_bytes(&path, &bytes)?;
    Ok(path)
}

impl Default for BlenderAuditOptions {
    fn default() -> Self {
        Self {
            mode: "audit".to_string(),
            blend_file: None,
            import_mesh: None,
            export_path: None,
            render_dir: None,
            max_tris: 10_000,
            retopo_quads: false,
            target_faces: None,
            separate_parts: None,
            material_preset: None,
            bake_pbr_dir: None,
            bake_res: 1024,
            rig_r15: false,
            source_anim_path: None,
            contact_sheet_path: None,
            object_name: None,
            joint_type: None,
            joint_axis: None,
            hinge_edge: None,
            min_limit: None,
            max_limit: None,
            target_name: None,
            relation: None,
            margin: None,
            mesh_op_name: None,
            bevel_width: None,
            bevel_segments: None,
            kit_part: None,
            scale: None,
            checkpoint_tag: None,
            wireframe: None,
            target_studs: None,
            studs_to_meters: false,
        }
    }
}

/// Tipo de ruta elegida por el router híbrido 3D.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Route3DKind {
    HardSurfaceProcedural,
    OrganicNeuralThenPolish,
}

/// Plan estructurado de creación 3D con justificación, prompt 4-vistas y pasos recomendados.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Asset3DPlan {
    pub route: Route3DKind,
    pub rationale: String,
    pub turnaround_prompt: String,
    pub recommended_steps: Vec<String>,
}
