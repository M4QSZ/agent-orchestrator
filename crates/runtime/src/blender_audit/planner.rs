//! Router híbrido 3D, generador de prompts ortográficos 4-vistas y guía Cloud 3D/Colab.

use std::path::{Path, PathBuf};

use super::types::{Asset3DPlan, Route3DKind, load_art_style};

const CLOUD_3D_SCRIPT_REL_PATH: &str = "scripts/blender/cloud_image_to_3d.py";
const COLAB_NOTEBOOK_REL_PATH: &str = "scripts/colab/triposr_colab.ipynb";
const PLAYBOOK_3D_REL_PATH: &str = "scripts/blender/3D_PLAYBOOK.md";

/// Construye un prompt de referencia ortográfica de 4 vistas con luz plana y sin sombras horneadas.
pub fn build_four_view_turnaround_prompt(subject: &str, style: Option<&str>) -> String {
    let subj = subject.trim();
    let st = style
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("stylized Roblox game asset, clean silhouette, readable shapes");
    format!(
        "Orthographic 4-view 3D model turnaround reference sheet of {subj} ({st}): \
         front view, right side profile, back view, and 3/4 view neatly aligned on a solid neutral #808080 gray background. \
         Strict flat even studio lighting, ZERO harsh shadows, ZERO specular highlights, ZERO baked ambient occlusion, \
         consistent proportions and exact symmetry across all four angles, clean albedo colors, no text or labels."
    )
}

/// Planifica un activo 3D inyectando automáticamente la tarjeta `.cockpit/art_style.json` si existe.
pub fn plan_3d_asset_in(project_root: &Path, subject: &str, style: Option<&str>) -> Asset3DPlan {
    let card = load_art_style(project_root);
    let merged_style: Option<String> = match (style.filter(|s| !s.trim().is_empty()), card) {
        (Some(explicit), Some(c)) => Some(format!(
            "{explicit}; project style: {}; palette: [{}]; max_tris<={}",
            c.visual_style,
            c.palette.join(", "),
            c.max_tris_per_part
        )),
        (None, Some(c)) => Some(format!(
            "{}; palette: [{}]; max_tris<={}; {}",
            c.visual_style,
            c.palette.join(", "),
            c.max_tris_per_part,
            c.reference_notes
        )),
        (Some(explicit), None) => Some(explicit.to_string()),
        (None, None) => None,
    };
    plan_3d_asset(subject, merged_style.as_deref())
}

/// Decide entre modelado procedural desde 0 (hard-surface/neon) o Cloud Image-to-3D + polish (orgánico).
pub fn plan_3d_asset(subject: &str, style: Option<&str>) -> Asset3DPlan {
    let low = subject.to_ascii_lowercase();
    let style_low = style.unwrap_or("").to_ascii_lowercase();
    let combined = format!("{low} {style_low}");

    let organic_signals = [
        "personaje", "character", "avatar", "monstruo", "monster", "criatura", "creature",
        "animal", "mascota", "pet", "peluche", "plush", "pingüino", "pinguino", "penguin",
        "dragón", "dragon", "perro", "gato", "boss", "enemigo", "npc", "estatua", "statue",
        "busto", "trofeo", "trophy", "roca", "rock", "árbol", "arbol", "tree", "planta",
        "cabello", "hair",
    ];
    let hard_surface_override = [
        "edificio", "building", "casa", "house", "faro", "lighthouse", "puente", "bridge",
        "carretera", "road", "coche", "carro", "auto", "vehículo", "vehiculo", "car", "kart",
        "rueda", "wheel", "puerta", "door", "bisagra", "hinge", "rampa", "ramp", "obby",
        "cartel", "letrero", "sign", "espada", "sword", "arma", "gun", "pistola", "rifle",
        "torreta", "turret", "cofre", "chest", "mueble", "mesa", "silla", "pedestal",
        "pasillo", "corridor", "plataforma", "platform",
    ];
    let has_neon = [
        "neon", "neón", "glow", "brill", "emisiv", "emissive", "láser", "laser", "hologram",
    ]
    .iter()
    .any(|k| combined.contains(k));
    let is_organic = organic_signals.iter().any(|k| low.contains(k))
        && !hard_surface_override.iter().any(|k| low.contains(k));
    let turnaround = build_four_view_turnaround_prompt(subject, style);

    if is_organic {
        let mut steps = vec![
            "1. Generar 1 vista 3/4 frontal limpia (fondo #808080, luz plana, sin texto ni sombras duras) usando `image-generator` o prompt adjunto.".into(),
            "2. ($0 GPU automático) Ejecutar `uv run --with gradio_client python scripts/blender/cloud_image_to_3d.py <in.png> <out_roblox.glb> --min-tier A --render-dir <views/>` (Hunyuan3D-2.1/TRELLIS.2 primero; nunca bajar a Tier D para héroes; fallback Colab: `scripts/colab/triposr_colab.ipynb`).".into(),
            "3. Revisar los 4 renders `audit_*.jpg` (`all_pass == true`, `<=10000` tris, `Z=0`, limpiar islas flotantes diminutas). Si es humanoide, correr `cockpit_blender_audit(mode:'polish', import_mesh:'<out_roblox.glb>', rig_r15:true, export_path:'<rigged.glb>', run_headless:true)`.".into(),
        ];
        if has_neon {
            steps.push(
                "4. [HÍBRIDO NEON] NO recortes caras de la malla triangulada AI para volverlas Neon; añade piezas `Enum.Material.Neon` separadas encima (ojos, núcleo, gemas, aura, tiras) en Blender o Roblox Studio para bloom limpio.".into(),
            );
            steps.push("5. Importar `.glb` a Roblox Studio (`Import 3D`), soldar/agrupar las piezas `Neon` hijas y posicionar con `roblox-studio` MCP.".into());
        } else {
            steps.push("4. Importar `.glb` a Roblox Studio (`Import 3D`) y posicionar/clonar con `roblox-studio` MCP.".into());
        }
        Asset3DPlan {
            route: Route3DKind::OrganicNeuralThenPolish,
            rationale: if has_neon {
                "Ruta HÍBRIDA (Orgánico + Neon): base orgánica $0 vía `scripts/blender/cloud_image_to_3d.py --min-tier A` (Hunyuan3D-2.1/TRELLIS.2 -> ahorra ~85% tokens) + piezas `Enum.Material.Neon` separadas encima (NUNCA cortar la malla AI). Ver `scripts/blender/3D_PLAYBOOK.md`.".into()
            } else {
                "Ruta ORGÁNICA (Cloud Image-to-3D -> Polish): 1 imagen 3/4 -> `scripts/blender/cloud_image_to_3d.py --min-tier A` (Hunyuan3D-2.1/TRELLIS.2 ZeroGPU + polish Blender <=10k tris; ahorra ~85% tokens vs modelar a mano). Ver `scripts/blender/3D_PLAYBOOK.md`.".into()
            },
            turnaround_prompt: turnaround,
            recommended_steps: steps,
        }
    } else {
        let mut steps = vec![
            "1. NO usar Image-to-3D (genera 1 sopa de triángulos fusionada con líneas rectas onduladas y sin piezas separadas).".into(),
            "2. Construir desde 0 con piezas separadas en Blender (`spawn_kit` / `mesh_op` bevel+mirror+boolean / `blender::execute_blender_code` en metros, quads limpios) o Parts nativos de Roblox si son bloques/carteles simples.".into(),
        ];
        if has_neon {
            steps.push(
                "3. [NEON PROTAGONISTA] Mantener toda zona emisiva como objeto/Part separado (`Neon_*`) y asignar `Enum.Material.Neon` en Roblox Studio (el PBR no hace bloom real); usar `SmoothPlastic`/`Metal` para el cuerpo.".into(),
            );
            steps.push("4. Ejecutar `cockpit_blender_audit(mode:'polish', separate_parts:'loose', render_dir:'...')` si viene de Blender, verificar `all_pass == true` + 4 vistas y exportar `.glb`.".into());
        } else {
            steps.push("3. Ejecutar `cockpit_blender_audit(mode:'polish', separate_parts:'loose', material_preset:'metal'|'wood'|'stone'|'stylized_roblox', bake_pbr_dir:'...', render_dir:'...')` (y `articulate` si tiene bisagras/ruedas/slides).".into());
            steps.push("4. Verificar `all_pass == true` en `scene_graph` + 4 vistas y exportar `.glb`/`.fbx`.".into());
        }
        Asset3DPlan {
            route: Route3DKind::HardSurfaceProcedural,
            rationale: if has_neon {
                "Ruta DESDE 0 (Hard-Surface + Neon): NO usar Image-to-3D. Construir piezas separadas en Blender limpio (`spawn_kit`/`mesh_op`) o Parts nativos de Roblox Studio con `Enum.Material.Neon` para líneas rectas perfectas, bloom real y 10× menos tris. Ver `scripts/blender/3D_PLAYBOOK.md`.".into()
            } else {
                "Ruta DESDE 0 (Hard-Surface / Arquitectura / Mecánico): NO usar Image-to-3D. Modelar directo con Blender Python (`spawn_kit`/`mesh_op`/quads) para simetría exacta, líneas rectas, piezas móviles separadas y bajo conteo de tris. Ver `scripts/blender/3D_PLAYBOOK.md`.".into()
            },
            turnaround_prompt: turnaround,
            recommended_steps: steps,
        }
    }
}

/// Resuelve la ruta local del notebook de fallback Google Colab (`triposr_colab.ipynb`).
pub fn resolve_colab_notebook_path(repo_root: &Path) -> Option<PathBuf> {
    let direct = repo_root.join(COLAB_NOTEBOOK_REL_PATH);
    if direct.is_file() {
        return Some(direct);
    }
    crate::bridges::detect_cockpit_repo_root()
        .map(|r| r.join(COLAB_NOTEBOOK_REL_PATH))
        .filter(|p| p.is_file())
}

/// Devuelve la guía estructurada (0 tokens) para Cloud Image-to-3D + ranking S→D + Colab fallback.
pub fn colab_3d_playbook(repo_root: &Path) -> serde_json::Value {
    let nb = resolve_colab_notebook_path(repo_root)
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|| COLAB_NOTEBOOK_REL_PATH.to_string());
    let cloud_script = repo_root
        .join(CLOUD_3D_SCRIPT_REL_PATH)
        .to_string_lossy()
        .replace('\\', "/");
    serde_json::json!({
        "auto_command_hero": format!("uv run --with gradio_client python3 \"{cloud_script}\" <input.png> <output_roblox.glb> --min-tier A --render-dir <views_dir>"),
        "auto_command_any": format!("uv run --with gradio_client python3 \"{cloud_script}\" <input.png> <output_roblox.glb> --min-tier D --render-dir <views_dir>"),
        "batch_command": format!("uv run --with gradio_client python3 \"{cloud_script}\" --batch-dir <png_folder> <out_glb_folder> --min-tier B"),
        "ranked_tiers_best_to_worst": [
            { "rank": 1, "tier": "S", "id": "hunyuan21",   "space": "tencent/Hunyuan3D-2.1",     "use_for": "Hero props/creatures/statues", "ai_action": "Keep PBR; decimate <=10k + Z=0." },
            { "rank": 2, "tier": "S", "id": "trellis2",    "space": "microsoft/TRELLIS.2",       "use_for": "Hero props/stylized chars",     "ai_action": "Keep PBR; decimate <=10k + Z=0." },
            { "rank": 3, "tier": "A", "id": "trellis",     "space": "trellis-community/TRELLIS", "use_for": "Primary/secondary PBR props",   "ai_action": "Keep PBR; decimate <=10k + inspect 4 views." },
            { "rank": 4, "tier": "A", "id": "hunyuan2",    "space": "tencent/Hunyuan3D-2",       "use_for": "Clean organic mesh + PBR",      "ai_action": "If shape-only, apply Blender material_preset + bake PBR." },
            { "rank": 5, "tier": "B", "id": "triposg",     "space": "VAST-AI/TripoSG",           "use_for": "Secondary sculptures/props",    "ai_action": "Decimate <=10k; apply Blender PBR if texture skipped." },
            { "rank": 6, "tier": "B", "id": "sf3d",        "space": "stabilityai/stable-fast-3d","use_for": "Fast (~1s) mid/bg props",       "ai_action": "Decimate <=10k + verify audit_back.jpg." },
            { "rank": 7, "tier": "C", "id": "instantmesh", "space": "TencentARC/InstantMesh",    "use_for": "Mid/bg props (softer tex)",     "ai_action": "Auto retopo_quads + Blender material_preset if blurry." },
            { "rank": 8, "tier": "D", "id": "triposr_cpu", "space": "AleenDG/3DGenTripoSR",      "use_for": "LAST RESORT ONLY (no ZeroGPU quota): distant bg/rocks/blockout", "ai_action": "NEVER ship raw as hero; auto retopo_quads + Blender PBR or retry S/A with HF_TOKEN/Colab." }
        ],
        "tier_selection_rules": {
            "hero_assets": "Use `--min-tier A` (refuses to silently drop to blurry Tier C/D).",
            "normal_props": "Use `--min-tier B`.",
            "bg_or_blockout": "Use `--min-tier D` (allows dead-last Tier D `triposr_cpu` when ZeroGPU quota is 0; NEVER ship raw as hero).",
            "when_to_use_cloud_3d": "YES for organic/sculpted props, pets, creatures, statues, stylized characters, foliage (~85% token savings).",
            "hybrid_organic_plus_neon": "Generate organic body via `--min-tier A`, clean floating islands, then overlay SEPARATE `Enum.Material.Neon` parts (eyes, core, aura, strips) — NEVER cut faces out of the decimated AI mesh.",
            "do_not_use_cloud_3d_for": "NO for buildings, architecture, roads, vehicles, mechanical weapons, moving/hinged parts, obbies, or Neon-first signs/blades -> build from scratch in Blender (`spawn_kit`/`mesh_op` clean quads) or native Roblox Parts + `Enum.Material.Neon`."
        },
        "playbook_path": PLAYBOOK_3D_REL_PATH,
        "included_with_google_ai_pro_antigravity": {
            "google_colab": "200 Colab Compute Units/month included (priority L4/A100 GPUs + free T4)",
            "google_ai_studio": "Expanded model limits + Gemini Web free image generation",
            "google_cloud_credits": "$10/month Google Developer Program credits"
        },
        "other_free_fallbacks": [
            "Free Hugging Face token (`HF_TOKEN` env var) unlocks higher daily ZeroGPU quota for Tier S/A",
            "Google Colab notebook (TripoSR batch on 200u L4/A100): scripts/colab/triposr_colab.ipynb",
            "Kaggle Notebooks (~30h/week free P100 / 2x T4)",
            "Lightning AI (free monthly T4/L4 GPU hours)",
            "Free web 3D tiers (-> export .glb -> local import_mesh polish): Hyper3D Rodin (Tier S), Tripo3D (Tier A), Meshy (Tier A), Hunyuan3D web (Tier S), Roblox Studio Cube 3D (Tier C)"
        ],
        "model": "Ranked S->D 8-provider cascade (Hunyuan3D-2.1/TRELLIS.2/TRELLIS/Hunyuan3D-2/TripoSG/SF3D/InstantMesh/TripoSR-CPU) + Colab TripoSR",
        "cloud_script_path": cloud_script,
        "notebook_path": nb,
        "colab_url": "https://colab.research.google.com/",
        "image_prompt_template": "Single isolated 3D game asset of <OBJECT>, <STYLE>, 3/4 front view, centered with margin, solid flat #808080 gray background, flat even studio lighting, no harsh shadows, no ground plane, no text, clean silhouette.",
        "best_for": "Organic props, creatures, statues, characters, foliage from 1 reference image (use Blender Python/spawn_kit for hard-surface/architecture)."
    })
}
