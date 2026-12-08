//! Geometría determinista `$0`, planos ortográficos (`view_scene`) y extractor de estilo UI
//! (`ui_style`) para Roblox Studio.
//!
//! - `compute_layout`: calcula `CFrame` y `Size` exactos (sin solapes ni piezas flotantes) para
//!   paredes con puertas/ventanas, habitaciones, escaleras, arcos, anillos/columnas y techos.
//! - `render_view_scene_png`: rasterizador ortográfico 2x2 en Rust puro (`Top XZ`, `Front XY`,
//!   `Side ZY`, `Iso 3D`) + detector geométrico de partes flotantes o solapadas (`$0`).
//! - `extract_ui_style_from_luau`: extrae paleta `Color3`, fuentes, `UICorner` y `UIStroke` de
//!   scripts Luau en disco (complemento offline del extractor en vivo de `StarterGui`).

use std::collections::BTreeMap;
use std::path::Path;

use image::{Rgba, RgbaImage};
use serde::{Deserialize, Serialize};

/// Pieza 3D determinista en coordenadas de Roblox (`X` derecha, `Y` arriba, `Z` fondo; studs).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayoutPart {
    pub name: String,
    /// `"Part" | "WedgePart" | "Cylinder"`
    #[serde(default = "default_part_shape")]
    pub shape: String,
    /// Centro `[x, y, z]` en studs.
    pub pos: [f64; 3],
    /// Tamaño `[sx, sy, sz]` en studs.
    pub size: [f64; 3],
    /// Rotación Euler XYZ en grados `[rx, ry, rz]`.
    #[serde(default)]
    pub rot_deg: [f64; 3],
    /// Color RGB `0..=255`.
    #[serde(default = "default_part_color")]
    pub color: [u8; 3],
    /// Material Roblox (ej. `"SmoothPlastic"`, `"Concrete"`, `"WoodPlanks"`, `"Neon"`).
    #[serde(default = "default_part_material")]
    pub material: String,
}

fn default_part_shape() -> String {
    "Part".to_string()
}

fn default_part_color() -> [u8; 3] {
    [180, 186, 196]
}

fn default_part_material() -> String {
    "SmoothPlastic".to_string()
}

/// Parámetros para `compute_layout`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayoutRequest {
    /// `"wall_with_door" | "wall_with_window" | "room" | "stairs" | "arch" | "ring" | "roof_gable"`
    pub layout_type: String,
    #[serde(default)]
    pub origin: [f64; 3],
    #[serde(default = "default_width")]
    pub width: f64,
    #[serde(default = "default_height")]
    pub height: f64,
    #[serde(default = "default_depth")]
    pub depth: f64,
    #[serde(default = "default_thickness")]
    pub thickness: f64,
    #[serde(default = "default_opening_width")]
    pub opening_width: f64,
    #[serde(default = "default_opening_height")]
    pub opening_height: f64,
    #[serde(default = "default_sill_height")]
    pub sill_height: f64,
    #[serde(default = "default_count")]
    pub count: usize,
    #[serde(default = "default_radius")]
    pub radius: f64,
    #[serde(default = "default_model_name")]
    pub model_name: String,
    #[serde(default)]
    pub include_roof: bool,
}

fn default_width() -> f64 {
    24.0
}
fn default_height() -> f64 {
    12.0
}
fn default_depth() -> f64 {
    20.0
}
fn default_thickness() -> f64 {
    1.5
}
fn default_opening_width() -> f64 {
    6.0
}
fn default_opening_height() -> f64 {
    8.0
}
fn default_sill_height() -> f64 {
    3.5
}
fn default_count() -> usize {
    10
}
fn default_radius() -> f64 {
    12.0
}
fn default_model_name() -> String {
    "GeneratedLayout".to_string()
}

impl Default for LayoutRequest {
    fn default() -> Self {
        Self {
            layout_type: "room".into(),
            origin: [0.0, 0.0, 0.0],
            width: default_width(),
            height: default_height(),
            depth: default_depth(),
            thickness: default_thickness(),
            opening_width: default_opening_width(),
            opening_height: default_opening_height(),
            sill_height: default_sill_height(),
            count: default_count(),
            radius: default_radius(),
            model_name: default_model_name(),
            include_roof: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayoutResult {
    pub layout_type: String,
    pub model_name: String,
    pub part_count: usize,
    pub bounds_min: [f64; 3],
    pub bounds_max: [f64; 3],
    pub parts: Vec<LayoutPart>,
    pub luau_script: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SceneGeometryReport {
    pub part_count: usize,
    pub bounds_min: [f64; 3],
    pub bounds_max: [f64; 3],
    pub floating_parts: Vec<String>,
    pub overlapping_pairs: Vec<String>,
    pub out_png: Option<String>,
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn part(
    name: impl Into<String>,
    shape: &str,
    pos: [f64; 3],
    size: [f64; 3],
    rot_deg: [f64; 3],
    color: [u8; 3],
    material: &str,
) -> LayoutPart {
    LayoutPart {
        name: name.into(),
        shape: shape.to_string(),
        pos: [round3(pos[0]), round3(pos[1]), round3(pos[2])],
        size: [
            round3(size[0].max(0.05)),
            round3(size[1].max(0.05)),
            round3(size[2].max(0.05)),
        ],
        rot_deg: [round3(rot_deg[0]), round3(rot_deg[1]), round3(rot_deg[2])],
        color,
        material: material.to_string(),
    }
}

fn build_wall_with_door_parts(
    prefix: &str,
    ox: f64,
    oy: f64,
    oz: f64,
    w: f64,
    h: f64,
    t: f64,
    door_w: f64,
    door_h: f64,
    color: [u8; 3],
) -> Vec<LayoutPart> {
    let dw = door_w.clamp(2.0, (w - 1.0).max(2.0));
    let dh = door_h.clamp(4.0, (h - 0.5).max(4.0));
    let side_w = ((w - dw) * 0.5).max(0.5);
    let lintel_h = (h - dh).max(0.0);
    let mut out = Vec::new();
    // Left jamb
    out.push(part(
        format!("{prefix}_Left"),
        "Part",
        [ox - (dw * 0.5 + side_w * 0.5), oy + h * 0.5, oz],
        [side_w, h, t],
        [0.0, 0.0, 0.0],
        color,
        "Concrete",
    ));
    // Right jamb
    out.push(part(
        format!("{prefix}_Right"),
        "Part",
        [ox + (dw * 0.5 + side_w * 0.5), oy + h * 0.5, oz],
        [side_w, h, t],
        [0.0, 0.0, 0.0],
        color,
        "Concrete",
    ));
    // Lintel above door
    if lintel_h > 0.1 {
        out.push(part(
            format!("{prefix}_Lintel"),
            "Part",
            [ox, oy + dh + lintel_h * 0.5, oz],
            [dw, lintel_h, t],
            [0.0, 0.0, 0.0],
            color,
            "Concrete",
        ));
    }
    out
}

fn build_wall_with_window_parts(
    prefix: &str,
    ox: f64,
    oy: f64,
    oz: f64,
    w: f64,
    h: f64,
    t: f64,
    win_w: f64,
    win_h: f64,
    sill_h: f64,
    color: [u8; 3],
) -> Vec<LayoutPart> {
    let ww = win_w.clamp(2.0, (w - 1.0).max(2.0));
    let sh = sill_h.clamp(0.5, (h - 2.0).max(0.5));
    let wh = win_h.clamp(1.5, (h - sh - 0.5).max(1.5));
    let side_w = ((w - ww) * 0.5).max(0.5);
    let top_h = (h - sh - wh).max(0.0);
    let mut out = Vec::new();
    out.push(part(
        format!("{prefix}_Left"),
        "Part",
        [ox - (ww * 0.5 + side_w * 0.5), oy + h * 0.5, oz],
        [side_w, h, t],
        [0.0, 0.0, 0.0],
        color,
        "Concrete",
    ));
    out.push(part(
        format!("{prefix}_Right"),
        "Part",
        [ox + (ww * 0.5 + side_w * 0.5), oy + h * 0.5, oz],
        [side_w, h, t],
        [0.0, 0.0, 0.0],
        color,
        "Concrete",
    ));
    out.push(part(
        format!("{prefix}_Sill"),
        "Part",
        [ox, oy + sh * 0.5, oz],
        [ww, sh, t],
        [0.0, 0.0, 0.0],
        color,
        "Concrete",
    ));
    if top_h > 0.1 {
        out.push(part(
            format!("{prefix}_Header"),
            "Part",
            [ox, oy + sh + wh + top_h * 0.5, oz],
            [ww, top_h, t],
            [0.0, 0.0, 0.0],
            color,
            "Concrete",
        ));
    }
    // Glass pane centered cleanly inside cutout
    out.push(part(
        format!("{prefix}_Glass"),
        "Part",
        [ox, oy + sh + wh * 0.5, oz],
        [ww - 0.1, wh - 0.1, (t * 0.2).max(0.15)],
        [0.0, 0.0, 0.0],
        [140, 200, 240],
        "Glass",
    ));
    out
}

/// Calcula geometría determinista `$0` para estructuras Roblox y emite script Luau listo para ejecutar.
pub fn compute_layout(req: &LayoutRequest) -> Result<LayoutResult, String> {
    let [ox, oy, oz] = req.origin;
    let w = req.width.clamp(2.0, 512.0);
    let h = req.height.clamp(1.0, 256.0);
    let d = req.depth.clamp(2.0, 512.0);
    let t = req.thickness.clamp(0.2, 16.0);
    let kind = req.layout_type.trim().to_ascii_lowercase();

    let mut parts: Vec<LayoutPart> = Vec::new();
    match kind.as_str() {
        "wall_with_door" | "door_wall" => {
            parts.extend(build_wall_with_door_parts(
                "Wall",
                ox,
                oy,
                oz,
                w,
                h,
                t,
                req.opening_width,
                req.opening_height,
                [195, 198, 205],
            ));
        }
        "wall_with_window" | "window_wall" => {
            parts.extend(build_wall_with_window_parts(
                "Wall",
                ox,
                oy,
                oz,
                w,
                h,
                t,
                req.opening_width,
                req.opening_height,
                req.sill_height,
                [195, 198, 205],
            ));
        }
        "room" => {
            let floor_t = t.clamp(0.5, 2.0);
            // Floor sits with top surface at `oy`
            parts.push(part(
                "Floor",
                "Part",
                [ox, oy - floor_t * 0.5, oz],
                [w, floor_t, d],
                [0.0, 0.0, 0.0],
                [130, 122, 112],
                "WoodPlanks",
            ));
            // Front wall (Z = oz + d/2 - t/2) with door cutout
            parts.extend(build_wall_with_door_parts(
                "WallFront",
                ox,
                oy,
                oz + d * 0.5 - t * 0.5,
                w,
                h,
                t,
                req.opening_width,
                req.opening_height,
                [202, 206, 214],
            ));
            // Back wall (Z = oz - d/2 + t/2) with window cutout
            parts.extend(build_wall_with_window_parts(
                "WallBack",
                ox,
                oy,
                oz - d * 0.5 + t * 0.5,
                w,
                h,
                t,
                req.opening_width,
                (h * 0.4).clamp(2.5, 6.0),
                req.sill_height,
                [202, 206, 214],
            ));
            // Left & right solid walls trimmed between front and back walls (zero corner overlap!)
            let inner_d = (d - 2.0 * t).max(0.5);
            parts.push(part(
                "WallLeft",
                "Part",
                [ox - w * 0.5 + t * 0.5, oy + h * 0.5, oz],
                [t, h, inner_d],
                [0.0, 0.0, 0.0],
                [190, 195, 204],
                "Concrete",
            ));
            parts.push(part(
                "WallRight",
                "Part",
                [ox + w * 0.5 - t * 0.5, oy + h * 0.5, oz],
                [t, h, inner_d],
                [0.0, 0.0, 0.0],
                [190, 195, 204],
                "Concrete",
            ));
            if req.include_roof {
                parts.push(part(
                    "Roof",
                    "Part",
                    [ox, oy + h + floor_t * 0.5, oz],
                    [w + 0.8, floor_t, d + 0.8],
                    [0.0, 0.0, 0.0],
                    [104, 86, 76],
                    "Slate",
                ));
            }
        }
        "stairs" | "staircase" => {
            let steps = req.count.clamp(2, 64);
            let step_h = h / steps as f64;
            let step_d = d / steps as f64;
            for i in 0..steps {
                let y_top = oy + step_h * (i + 1) as f64;
                let z_center = oz - d * 0.5 + step_d * (i as f64 + 0.5);
                // Solid riser from floor or stepped block for zero floating gaps
                parts.push(part(
                    format!("Step_{:02}", i + 1),
                    "Part",
                    [ox, oy + (y_top - oy) * 0.5, z_center],
                    [w, y_top - oy, step_d],
                    [0.0, 0.0, 0.0],
                    [168, 174, 184],
                    "Concrete",
                ));
            }
        }
        "arch" => {
            let segs = req.count.clamp(5, 32);
            let r = (w * 0.5).max(2.0);
            let pillar_h = (h - r).max(1.0);
            let arch_t = t.clamp(0.5, 8.0);
            // Left & right supporting pillars
            parts.push(part(
                "Pillar_Left",
                "Part",
                [ox - r, oy + pillar_h * 0.5, oz],
                [arch_t, pillar_h, d.min(arch_t * 1.5)],
                [0.0, 0.0, 0.0],
                [192, 184, 170],
                "Limestone",
            ));
            parts.push(part(
                "Pillar_Right",
                "Part",
                [ox + r, oy + pillar_h * 0.5, oz],
                [arch_t, pillar_h, d.min(arch_t * 1.5)],
                [0.0, 0.0, 0.0],
                [192, 184, 170],
                "Limestone",
            ));
            let center_y = oy + pillar_h;
            let seg_arc_len = (std::f64::consts::PI * r / segs as f64) * 1.06;
            for i in 0..segs {
                let theta = std::f64::consts::PI * ((i as f64 + 0.5) / segs as f64);
                let px = ox - r * theta.cos();
                let py = center_y + r * theta.sin();
                let rot_z_deg = (theta.to_degrees()) - 90.0;
                parts.push(part(
                    format!("ArchSeg_{:02}", i + 1),
                    "Part",
                    [px, py, oz],
                    [seg_arc_len, arch_t, d.min(arch_t * 1.5)],
                    [0.0, 0.0, rot_z_deg],
                    [206, 198, 182],
                    "Limestone",
                ));
            }
        }
        "ring" | "columns" | "circle" => {
            let n = req.count.clamp(3, 64);
            let r = req.radius.clamp(2.0, 256.0);
            for i in 0..n {
                let angle = 2.0 * std::f64::consts::PI * (i as f64) / (n as f64);
                let px = ox + r * angle.cos();
                let pz = oz + r * angle.sin();
                let yaw_deg = -angle.to_degrees();
                parts.push(part(
                    format!("Column_{:02}", i + 1),
                    "Part",
                    [px, oy + h * 0.5, pz],
                    [t, h, t],
                    [0.0, yaw_deg, 0.0],
                    [210, 206, 198],
                    "Marble",
                ));
            }
        }
        "roof_gable" | "gable_roof" | "roof" => {
            let half_w = w * 0.5;
            // Left slope wedge (+X faces up-right when rotated Y=90)
            parts.push(part(
                "RoofSlope_Left",
                "WedgePart",
                [ox - half_w * 0.5, oy + h * 0.5, oz],
                [d, h, half_w],
                [0.0, -90.0, 0.0],
                [128, 72, 60],
                "Slate",
            ));
            // Right slope wedge
            parts.push(part(
                "RoofSlope_Right",
                "WedgePart",
                [ox + half_w * 0.5, oy + h * 0.5, oz],
                [d, h, half_w],
                [0.0, 90.0, 0.0],
                [128, 72, 60],
                "Slate",
            ));
        }
        other => {
            return Err(format!(
                "layout_type desconocido `{other}`. Usa: wall_with_door, wall_with_window, room, stairs, arch, ring, roof_gable."
            ));
        }
    }

    let (bmin, bmax) = compute_parts_bounds(&parts);
    let luau_script = emit_layout_luau(&req.model_name, &parts);
    Ok(LayoutResult {
        layout_type: kind,
        model_name: req.model_name.clone(),
        part_count: parts.len(),
        bounds_min: bmin,
        bounds_max: bmax,
        parts,
        luau_script,
    })
}

fn compute_parts_bounds(parts: &[LayoutPart]) -> ([f64; 3], [f64; 3]) {
    if parts.is_empty() {
        return ([0.0; 3], [0.0; 3]);
    }
    let mut bmin = [f64::INFINITY; 3];
    let mut bmax = [f64::NEG_INFINITY; 3];
    for p in parts {
        for axis in 0..3 {
            let half = p.size[axis] * 0.5;
            bmin[axis] = bmin[axis].min(p.pos[axis] - half);
            bmax[axis] = bmax[axis].max(p.pos[axis] + half);
        }
    }
    (
        [round3(bmin[0]), round3(bmin[1]), round3(bmin[2])],
        [round3(bmax[0]), round3(bmax[1]), round3(bmax[2])],
    )
}

/// Envuelve cualquier mutación Luau en una grabación atómica de `ChangeHistoryService`
/// para que `Ctrl+Z` en Roblox Studio deshaga todo el bloque en un solo paso.
pub fn wrap_luau_change_history(action_id: &str, display_name: &str, body_luau: &str) -> String {
    let safe_id = action_id.replace('"', "\\\"");
    let safe_disp = display_name.replace('"', "\\\"");
    format!(
        "--!strict\n\
         local _chs = game:GetService(\"ChangeHistoryService\")\n\
         local _rec = nil\n\
         pcall(function() _rec = _chs:TryBeginRecording(\"{safe_id}\", \"{safe_disp}\") end)\n\
         local _ok, _err = pcall(function()\n\
         {body_luau}\n\
         end)\n\
         if _rec then\n\
         \tpcall(function()\n\
         \t\t_chs:FinishRecording(_rec, _ok and Enum.FinishRecordingOperation.Commit or Enum.FinishRecordingOperation.Cancel)\n\
         \tend)\n\
         end\n\
         if not _ok then error(_err) end\n"
    )
}

fn emit_layout_luau(model_name: &str, parts: &[LayoutPart]) -> String {
    let safe_name = model_name.replace('"', "\\\"");
    let mut body = format!(
        "local model = workspace:FindFirstChild(\"{safe_name}\")\n\
         if model then model:Destroy() end\n\
         model = Instance.new(\"Model\")\n\
         model.Name = \"{safe_name}\"\n\
         model.Parent = workspace\n\
         local function mk(cls: string, name: string, pos: Vector3, size: Vector3, rot: Vector3, rgb: Color3, mat: Enum.Material)\n\
         \tlocal p = Instance.new(cls) :: BasePart\n\
         \tp.Name = name\n\
         \tp.Anchored = true\n\
         \tp.Size = size\n\
         \tp.CFrame = CFrame.new(pos) * CFrame.Angles(math.rad(rot.X), math.rad(rot.Y), math.rad(rot.Z))\n\
         \tp.Color = rgb\n\
         \tp.Material = mat\n\
         \tp.TopSurface = Enum.SurfaceType.Smooth\n\
         \tp.BottomSurface = Enum.SurfaceType.Smooth\n\
         \tp.Parent = model\n\
         \treturn p\n\
         end\n"
    );
    for p in parts {
        let cls = match p.shape.as_str() {
            "WedgePart" => "WedgePart",
            _ => "Part",
        };
        let nm = p.name.replace('"', "\\\"");
        let mat = if p.material.chars().all(|c| c.is_ascii_alphanumeric()) && !p.material.is_empty() {
            p.material.as_str()
        } else {
            "SmoothPlastic"
        };
        body.push_str(&format!(
            "mk(\"{cls}\", \"{nm}\", Vector3.new({}, {}, {}), Vector3.new({}, {}, {}), Vector3.new({}, {}, {}), Color3.fromRGB({}, {}, {}), Enum.Material.{mat})\n",
            p.pos[0], p.pos[1], p.pos[2],
            p.size[0], p.size[1], p.size[2],
            p.rot_deg[0], p.rot_deg[1], p.rot_deg[2],
            p.color[0], p.color[1], p.color[2],
        ));
    }
    body.push_str(
        "print(string.format(\"Created %s (%d parts)\", model.Name, #model:GetChildren()))",
    );
    wrap_luau_change_history(
        "CockpitComputeLayout",
        &format!("Cockpit Layout: {model_name}"),
        &body,
    )
}

/// Detecta partes flotantes y solapes AABB significativos (`>0.12` studs en los 3 ejes) a `$0`.
pub fn analyze_scene_geometry(parts: &[LayoutPart]) -> SceneGeometryReport {
    let (bmin, bmax) = compute_parts_bounds(parts);
    let mut floating = Vec::new();
    let mut overlaps = Vec::new();
    let eps = 0.12;

    for (i, a) in parts.iter().enumerate() {
        let a_min = [
            a.pos[0] - a.size[0] * 0.5,
            a.pos[1] - a.size[1] * 0.5,
            a.pos[2] - a.size[2] * 0.5,
        ];
        let a_max = [
            a.pos[0] + a.size[0] * 0.5,
            a.pos[1] + a.size[1] * 0.5,
            a.pos[2] + a.size[2] * 0.5,
        ];

        // Check if part has floor/ground support or touches another part below/around it
        let near_ground = (a_min[1] - bmin[1]).abs() <= 0.35;
        let mut supported = near_ground;
        for (j, b) in parts.iter().enumerate() {
            if i == j {
                continue;
            }
            let b_min = [
                b.pos[0] - b.size[0] * 0.5,
                b.pos[1] - b.size[1] * 0.5,
                b.pos[2] - b.size[2] * 0.5,
            ];
            let b_max = [
                b.pos[0] + b.size[0] * 0.5,
                b.pos[1] + b.size[1] * 0.5,
                b.pos[2] + b.size[2] * 0.5,
            ];
            let touch_x = a_max[0] >= b_min[0] - 0.25 && b_max[0] >= a_min[0] - 0.25;
            let touch_y = a_max[1] >= b_min[1] - 0.25 && b_max[1] >= a_min[1] - 0.25;
            let touch_z = a_max[2] >= b_min[2] - 0.25 && b_max[2] >= a_min[2] - 0.25;
            if touch_x && touch_y && touch_z {
                supported = true;
            }
            if j > i
                && a.rot_deg == [0.0, 0.0, 0.0]
                && b.rot_deg == [0.0, 0.0, 0.0]
                && overlaps.len() < 12
            {
                let ox = (a_max[0].min(b_max[0]) - a_min[0].max(b_min[0])).max(0.0);
                let oy = (a_max[1].min(b_max[1]) - a_min[1].max(b_min[1])).max(0.0);
                let oz = (a_max[2].min(b_max[2]) - a_min[2].max(b_min[2])).max(0.0);
                if ox > eps && oy > eps && oz > eps {
                    overlaps.push(format!(
                        "{} <-> {} (overlap {:.2}x{:.2}x{:.2})",
                        a.name, b.name, ox, oy, oz
                    ));
                }
            }
        }
        if !supported && floating.len() < 12 {
            floating.push(format!("{} (minY={:.2})", a.name, a_min[1]));
        }
    }

    SceneGeometryReport {
        part_count: parts.len(),
        bounds_min: bmin,
        bounds_max: bmax,
        floating_parts: floating,
        overlapping_pairs: overlaps,
        out_png: None,
    }
}

fn fill_rect(
    img: &mut RgbaImage,
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    fill: Rgba<u8>,
    border: Rgba<u8>,
) {
    let w = img.width() as i32;
    let h = img.height() as i32;
    let min_x = x0.min(x1).clamp(0, w - 1);
    let max_x = x0.max(x1).clamp(0, w - 1);
    let min_y = y0.min(y1).clamp(0, h - 1);
    let max_y = y0.max(y1).clamp(0, h - 1);
    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let is_edge = x == min_x || x == max_x || y == min_y || y == max_y;
            img.put_pixel(x as u32, y as u32, if is_edge { border } else { fill });
        }
    }
}

fn draw_line(img: &mut RgbaImage, mut x0: i32, mut y0: i32, x1: i32, y1: i32, col: Rgba<u8>) {
    let w = img.width() as i32;
    let h = img.height() as i32;
    let dx = (x1 - x0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let dy = -(y1 - y0).abs();
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut err = dx + dy;
    for _ in 0..4096 {
        if x0 >= 0 && x0 < w && y0 >= 0 && y0 < h {
            img.put_pixel(x0 as u32, y0 as u32, col);
        }
        if x0 == x1 && y0 == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x0 += sx;
        }
        if e2 <= dx {
            err += dx;
            y0 += sy;
        }
    }
}

/// Renderiza un plano ortográfico 2x2 (`Top XZ`, `Front XY`, `Side ZY`, `Iso 3D`) en PNG puro (`$0`).
pub fn render_view_scene_png(
    parts: &[LayoutPart],
    out_path: &Path,
) -> Result<SceneGeometryReport, String> {
    if parts.is_empty() {
        return Err("No hay partes para renderizar en `view_scene`.".into());
    }
    let mut report = analyze_scene_geometry(parts);
    let panel_w: u32 = 420;
    let panel_h: u32 = 420;
    let total_w = panel_w * 2;
    let total_h = panel_h * 2;
    let bg = Rgba([18, 22, 30, 255]);
    let grid = Rgba([34, 42, 56, 255]);
    let divider = Rgba([82, 96, 120, 255]);
    let mut img = RgbaImage::from_pixel(total_w, total_h, bg);

    // Subtle grid per panel
    for step in (30..panel_w).step_by(30) {
        draw_line(&mut img, step as i32, 0, step as i32, total_h as i32 - 1, grid);
        draw_line(
            &mut img,
            (panel_w + step) as i32,
            0,
            (panel_w + step) as i32,
            total_h as i32 - 1,
            grid,
        );
        draw_line(&mut img, 0, step as i32, total_w as i32 - 1, step as i32, grid);
        draw_line(
            &mut img,
            0,
            (panel_h + step) as i32,
            total_w as i32 - 1,
            (panel_h + step) as i32,
            grid,
        );
    }

    let bmin = report.bounds_min;
    let bmax = report.bounds_max;
    let span = [
        (bmax[0] - bmin[0]).max(1.0),
        (bmax[1] - bmin[1]).max(1.0),
        (bmax[2] - bmin[2]).max(1.0),
    ];
    let max_span = span[0].max(span[1]).max(span[2]);
    let pad = 36.0;
    let scale = (panel_w as f64 - 2.0 * pad) / max_span;
    let mid = [
        (bmin[0] + bmax[0]) * 0.5,
        (bmin[1] + bmax[1]) * 0.5,
        (bmin[2] + bmax[2]) * 0.5,
    ];

    // Panel 0 (Top-Left): TOP view (X right, Z down), sorted by Y ascending (painter's algo)
    let mut by_y: Vec<&LayoutPart> = parts.iter().collect();
    by_y.sort_by(|a, b| a.pos[1].total_cmp(&b.pos[1]));
    for p in by_y {
        let cx = panel_w as f64 * 0.5 + (p.pos[0] - mid[0]) * scale;
        let cy = panel_h as f64 * 0.5 + (p.pos[2] - mid[2]) * scale;
        let hw = (p.size[0] * 0.5 * scale).max(2.0);
        let hh = (p.size[2] * 0.5 * scale).max(2.0);
        let fill = Rgba([p.color[0], p.color[1], p.color[2], 235]);
        let edge = Rgba([240, 245, 255, 255]);
        fill_rect(
            &mut img,
            (cx - hw) as i32,
            (cy - hh) as i32,
            (cx + hw) as i32,
            (cy + hh) as i32,
            fill,
            edge,
        );
    }

    // Panel 1 (Top-Right): FRONT view (X right, Y up), sorted by Z ascending
    let mut by_z: Vec<&LayoutPart> = parts.iter().collect();
    by_z.sort_by(|a, b| a.pos[2].total_cmp(&b.pos[2]));
    for p in by_z {
        let cx = panel_w as f64 * 1.5 + (p.pos[0] - mid[0]) * scale;
        let cy = panel_h as f64 * 0.5 - (p.pos[1] - mid[1]) * scale;
        let hw = (p.size[0] * 0.5 * scale).max(2.0);
        let hh = (p.size[1] * 0.5 * scale).max(2.0);
        let fill = Rgba([
            (p.color[0] as u16 * 9 / 10) as u8,
            (p.color[1] as u16 * 9 / 10) as u8,
            (p.color[2] as u16 * 9 / 10) as u8,
            235,
        ]);
        fill_rect(
            &mut img,
            (cx - hw) as i32,
            (cy - hh) as i32,
            (cx + hw) as i32,
            (cy + hh) as i32,
            fill,
            Rgba([240, 245, 255, 255]),
        );
    }

    // Panel 2 (Bottom-Left): SIDE view (Z right, Y up), sorted by X ascending
    let mut by_x: Vec<&LayoutPart> = parts.iter().collect();
    by_x.sort_by(|a, b| a.pos[0].total_cmp(&b.pos[0]));
    for p in by_x {
        let cx = panel_w as f64 * 0.5 + (p.pos[2] - mid[2]) * scale;
        let cy = panel_h as f64 * 1.5 - (p.pos[1] - mid[1]) * scale;
        let hw = (p.size[2] * 0.5 * scale).max(2.0);
        let hh = (p.size[1] * 0.5 * scale).max(2.0);
        let fill = Rgba([
            (p.color[0] as u16 * 8 / 10) as u8,
            (p.color[1] as u16 * 8 / 10) as u8,
            (p.color[2] as u16 * 8 / 10) as u8,
            235,
        ]);
        fill_rect(
            &mut img,
            (cx - hw) as i32,
            (cy - hh) as i32,
            (cx + hw) as i32,
            (cy + hh) as i32,
            fill,
            Rgba([240, 245, 255, 255]),
        );
    }

    // Panel 3 (Bottom-Right): Isometric 3D wireframe + shaded center
    let iso_scale = scale * 0.62;
    let mut by_depth: Vec<&LayoutPart> = parts.iter().collect();
    by_depth.sort_by(|a, b| (a.pos[0] + a.pos[2]).total_cmp(&(b.pos[0] + b.pos[2])));
    let project_iso = |x: f64, y: f64, z: f64| -> (i32, i32) {
        let dx = x - mid[0];
        let dy = y - mid[1];
        let dz = z - mid[2];
        let sx = panel_w as f64 * 1.5 + (dx - dz) * 0.866 * iso_scale;
        let sy = panel_h as f64 * 1.5 + ((dx + dz) * 0.5 - dy) * iso_scale;
        (sx.round() as i32, sy.round() as i32)
    };
    const BOX_EDGES: [(usize, usize); 12] = [
        (0, 1), (1, 2), (2, 3), (3, 0),
        (4, 5), (5, 6), (6, 7), (7, 4),
        (0, 4), (1, 5), (2, 6), (3, 7),
    ];
    for p in by_depth {
        let hx = p.size[0] * 0.5;
        let hy = p.size[1] * 0.5;
        let hz = p.size[2] * 0.5;
        let corners = [
            project_iso(p.pos[0] - hx, p.pos[1] - hy, p.pos[2] - hz),
            project_iso(p.pos[0] + hx, p.pos[1] - hy, p.pos[2] - hz),
            project_iso(p.pos[0] + hx, p.pos[1] - hy, p.pos[2] + hz),
            project_iso(p.pos[0] - hx, p.pos[1] - hy, p.pos[2] + hz),
            project_iso(p.pos[0] - hx, p.pos[1] + hy, p.pos[2] - hz),
            project_iso(p.pos[0] + hx, p.pos[1] + hy, p.pos[2] - hz),
            project_iso(p.pos[0] + hx, p.pos[1] + hy, p.pos[2] + hz),
            project_iso(p.pos[0] - hx, p.pos[1] + hy, p.pos[2] + hz),
        ];
        let col = Rgba([
            p.color[0].saturating_add(30),
            p.color[1].saturating_add(30),
            p.color[2].saturating_add(30),
            255,
        ]);
        for (a, b) in BOX_EDGES {
            draw_line(&mut img, corners[a].0, corners[a].1, corners[b].0, corners[b].1, col);
        }
    }

    // Panel dividers + colored legend bar (Top=Cyan, Front=Green, Side=Amber, Iso=Violet)
    draw_line(&mut img, panel_w as i32, 0, panel_w as i32, total_h as i32 - 1, divider);
    draw_line(&mut img, 0, panel_h as i32, total_w as i32 - 1, panel_h as i32, divider);
    fill_rect(&mut img, 8, 8, 22, 16, Rgba([56, 189, 248, 255]), Rgba([255, 255, 255, 255]));
    fill_rect(&mut img, panel_w as i32 + 8, 8, panel_w as i32 + 22, 16, Rgba([74, 222, 128, 255]), Rgba([255, 255, 255, 255]));
    fill_rect(&mut img, 8, panel_h as i32 + 8, 22, panel_h as i32 + 16, Rgba([251, 191, 36, 255]), Rgba([255, 255, 255, 255]));
    fill_rect(&mut img, panel_w as i32 + 8, panel_h as i32 + 8, panel_w as i32 + 22, panel_h as i32 + 16, Rgba([167, 139, 250, 255]), Rgba([255, 255, 255, 255]));

    if let Some(parent) = out_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    img.save(out_path)
        .map_err(|e| format!("No se pudo guardar PNG `{}`: {e}", out_path.display()))?;
    report.out_png = Some(out_path.display().to_string());
    Ok(report)
}

/// Genera un script Luau `$0` que extrae paleta/fuentes/radios/trazos de `StarterGui`/`PlayerGui`
/// en Roblox Studio para clonar el estilo visual exacto del juego antes de crear nuevas UIs.
pub fn build_ui_style_extractor_luau(target_path: Option<&str>) -> String {
    let target_note = target_path
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|p| format!("game.{}", p.trim_start_matches("game.")))
        .unwrap_or_else(|| "game:GetService(\"StarterGui\")".to_string());
    format!(
        "--!strict\n\
         local HttpService = game:GetService(\"HttpService\")\n\
         local root = {target_note}\n\
         local colors: {{[string]: number}} = {{}}\n\
         local fonts: {{[string]: number}} = {{}}\n\
         local corners: {{[string]: number}} = {{}}\n\
         local strokes: {{[string]: number}} = {{}}\n\
         local textSizes: {{[string]: number}} = {{}}\n\
         local count = 0\n\
         local function bump(tbl: {{[string]: number}}, k: string)\n\
         \ttbl[k] = (tbl[k] or 0) + 1\n\
         end\n\
         local function hex(c: Color3): string\n\
         \treturn string.format(\"#%02X%02X%02X\", math.round(c.R*255), math.round(c.G*255), math.round(c.B*255))\n\
         end\n\
         for _, inst in ipairs(root:GetDescendants()) do\n\
         \tif inst:IsA(\"GuiObject\") then\n\
         \t\tcount += 1\n\
         \t\tif inst.BackgroundTransparency < 0.95 then bump(colors, hex(inst.BackgroundColor3)) end\n\
         \t\tif inst:IsA(\"TextLabel\") or inst:IsA(\"TextButton\") or inst:IsA(\"TextBox\") then\n\
         \t\t\tbump(fonts, inst.Font.Name)\n\
         \t\t\tbump(colors, \"text:\" .. hex(inst.TextColor3))\n\
         \t\t\tbump(textSizes, tostring(inst.TextSize))\n\
         \t\tend\n\
         \telseif inst:IsA(\"UICorner\") then\n\
         \t\tbump(corners, string.format(\"%.2fscale/%dpx\", inst.CornerRadius.Scale, inst.CornerRadius.Offset))\n\
         \telseif inst:IsA(\"UIStroke\") then\n\
         \t\tbump(strokes, string.format(\"%.1fpx %s\", inst.Thickness, hex(inst.Color)))\n\
         \tend\n\
         end\n\
         print(HttpService:JSONEncode({{ elements = count, colors = colors, fonts = fonts, corners = corners, strokes = strokes, textSizes = textSizes }}))\n"
    )
}

/// Genera un script Luau `$0` para capturar hasta `max_parts` BaseParts de `Workspace` en formato JSON
/// compatible directamente con `cockpit_roblox_audit(action:'view_scene', parts:[...])`.
pub fn build_scene_snapshot_luau(target_path: Option<&str>, max_parts: usize) -> String {
    let cap = max_parts.clamp(10, 500);
    let root_expr = target_path
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|p| format!("game.{}", p.trim_start_matches("game.")))
        .unwrap_or_else(|| "workspace".to_string());
    format!(
        "--!strict\n\
         local HttpService = game:GetService(\"HttpService\")\n\
         local root = {root_expr}\n\
         local out = {{}}\n\
         for _, inst in ipairs(root:GetDescendants()) do\n\
         \tif #out >= {cap} then break end\n\
         \tif inst:IsA(\"BasePart\") and inst.Transparency < 0.98 and inst.Name ~= \"Baseplate\" then\n\
         \t\tlocal rx, ry, rz = inst.CFrame:ToOrientation()\n\
         \t\tlocal c = inst.Color\n\
         \t\ttable.insert(out, {{\n\
         \t\t\tname = inst.Name,\n\
         \t\t\tshape = inst.ClassName,\n\
         \t\t\tpos = {{ inst.Position.X, inst.Position.Y, inst.Position.Z }},\n\
         \t\t\tsize = {{ inst.Size.X, inst.Size.Y, inst.Size.Z }},\n\
         \t\t\trot_deg = {{ math.deg(rx), math.deg(ry), math.deg(rz) }},\n\
         \t\t\tcolor = {{ math.round(c.R*255), math.round(c.G*255), math.round(c.B*255) }},\n\
         \t\t\tmaterial = inst.Material.Name,\n\
         \t\t}})\n\
         \tend\n\
         end\n\
         print(HttpService:JSONEncode(out))\n"
    )
}

/// Reporte offline de tokens de estilo UI extraídos de scripts `.luau`/`.lua` en disco (`$0`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiStyleTokens {
    pub files_scanned: usize,
    pub top_colors: Vec<(String, usize)>,
    pub top_fonts: Vec<(String, usize)>,
    pub corner_radii: Vec<(String, usize)>,
    pub stroke_thicknesses: Vec<(String, usize)>,
}

/// Escanea archivos `.luau`/`.lua` bajo `root` y extrae tokens de diseño UI recurrentes (`$0`).
pub fn extract_ui_style_from_project(root: &Path, max_files: usize) -> UiStyleTokens {
    let mut colors: BTreeMap<String, usize> = BTreeMap::new();
    let mut fonts: BTreeMap<String, usize> = BTreeMap::new();
    let mut corners: BTreeMap<String, usize> = BTreeMap::new();
    let mut strokes: BTreeMap<String, usize> = BTreeMap::new();
    let mut scanned = 0usize;

    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        if scanned >= max_files {
            break;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || name == "node_modules" || name == "target" {
                continue;
            }
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if ext != "luau" && ext != "lua" {
                continue;
            }
            let Ok(src) = std::fs::read_to_string(&path) else {
                continue;
            };
            scanned += 1;
            extract_ui_tokens_from_source(&src, &mut colors, &mut fonts, &mut corners, &mut strokes);
            if scanned >= max_files {
                break;
            }
        }
    }

    let top_n = |map: BTreeMap<String, usize>, n: usize| -> Vec<(String, usize)> {
        let mut v: Vec<(String, usize)> = map.into_iter().collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        v.truncate(n);
        v
    };

    UiStyleTokens {
        files_scanned: scanned,
        top_colors: top_n(colors, 12),
        top_fonts: top_n(fonts, 8),
        corner_radii: top_n(corners, 8),
        stroke_thicknesses: top_n(strokes, 6),
    }
}

pub fn extract_ui_tokens_from_source(
    src: &str,
    colors: &mut BTreeMap<String, usize>,
    fonts: &mut BTreeMap<String, usize>,
    corners: &mut BTreeMap<String, usize>,
    strokes: &mut BTreeMap<String, usize>,
) {
    for line in src.lines() {
        let mut rest = line;
        while let Some(ix) = rest.find("Color3.fromRGB(") {
            let after = &rest[ix + "Color3.fromRGB(".len()..];
            if let Some(end) = after.find(')') {
                let inner = after[..end].trim();
                let nums: Vec<u8> = inner
                    .split(',')
                    .filter_map(|p| p.trim().parse::<u8>().ok())
                    .collect();
                if nums.len() == 3 {
                    let hex = format!("#{:02X}{:02X}{:02X}", nums[0], nums[1], nums[2]);
                    *colors.entry(hex).or_default() += 1;
                }
                rest = &after[end + 1..];
            } else {
                break;
            }
        }
        let mut rest_hex = line;
        while let Some(ix) = rest_hex.find("Color3.fromHex(") {
            let after = &rest_hex[ix + "Color3.fromHex(".len()..];
            if let Some(end) = after.find(')') {
                let inner = after[..end].trim().trim_matches(['"', '\'']);
                if !inner.is_empty() {
                    let norm = if inner.starts_with('#') {
                        inner.to_ascii_uppercase()
                    } else {
                        format!("#{}", inner.to_ascii_uppercase())
                    };
                    *colors.entry(norm).or_default() += 1;
                }
                rest_hex = &after[end + 1..];
            } else {
                break;
            }
        }
        let mut rest_font = line;
        while let Some(ix) = rest_font.find("Enum.Font.") {
            let after = &rest_font[ix + "Enum.Font.".len()..];
            let token: String = after
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            if !token.is_empty() {
                *fonts.entry(token).or_default() += 1;
            }
            rest_font = after;
        }
        if line.contains("CornerRadius")
            && let Some(ix) = line.find("UDim.new(")
        {
            let after = &line[ix + "UDim.new(".len()..];
            if let Some(end) = after.find(')') {
                let key = after[..end].trim().to_string();
                if !key.is_empty() {
                    *corners.entry(key).or_default() += 1;
                }
            }
        }
        if line.contains("Thickness")
            && let Some((_, rhs)) = line.split_once('=')
        {
            let num: String = rhs
                .trim()
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.')
                .collect();
            if !num.is_empty() {
                *strokes.entry(format!("{num}px")).or_default() += 1;
            }
        }
    }
}

/// Elemento rectangular de un `ScreenGui` para renderizado `view_gui` sin lanzar Play (`$0`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GuiRectNode {
    pub name: String,
    #[serde(default = "default_gui_class")]
    pub class_name: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    #[serde(default = "default_gui_bg")]
    pub bg_rgb: [u8; 3],
    #[serde(default = "default_gui_alpha")]
    pub bg_alpha: f64,
    #[serde(default)]
    pub z_index: i32,
    #[serde(default)]
    pub interactive: bool,
}

fn default_gui_class() -> String {
    "Frame".to_string()
}
fn default_gui_bg() -> [u8; 3] {
    [42, 48, 64]
}
fn default_gui_alpha() -> f64 {
    0.9
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GuiPreviewReport {
    pub viewport: [u32; 2],
    pub element_count: usize,
    pub out_of_bounds_elements: Vec<String>,
    pub overlapping_interactives: Vec<String>,
    pub out_png: Option<String>,
}

/// Genera un script Luau `$0` que serializa la jerarquía de `StarterGui` (incluso en modo `Edit`
/// sin arrancar Play, resolviendo `UDim2` + `AnchorPoint` contra un viewport virtual).
pub fn build_gui_snapshot_luau(
    target_path: Option<&str>,
    viewport_w: u32,
    viewport_h: u32,
) -> String {
    let vw = viewport_w.clamp(320, 3840);
    let vh = viewport_h.clamp(240, 2160);
    let root_expr = target_path
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|p| format!("game.{}", p.trim_start_matches("game.")))
        .unwrap_or_else(|| "game:GetService(\"StarterGui\")".to_string());
    format!(
        "--!strict\n\
         local HttpService = game:GetService(\"HttpService\")\n\
         local root = {root_expr}\n\
         local VW, VH = {vw}, {vh}\n\
         local out = {{}}\n\
         local function walk(inst: Instance, px: number, py: number, pw: number, ph: number)\n\
         \tif #out >= 220 then return end\n\
         \tif inst:IsA(\"GuiObject\") then\n\
         \t\tif not inst.Visible then return end\n\
         \t\tlocal ap, asz = inst.AbsolutePosition, inst.AbsoluteSize\n\
         \t\tlocal x, y, w, h\n\
         \t\tif asz.X > 1 and asz.Y > 1 then\n\
         \t\t\tx, y, w, h = ap.X, ap.Y, asz.X, asz.Y\n\
         \t\telse\n\
         \t\t\tw = inst.Size.X.Scale * pw + inst.Size.X.Offset\n\
         \t\t\th = inst.Size.Y.Scale * ph + inst.Size.Y.Offset\n\
         \t\t\tx = px + inst.Position.X.Scale * pw + inst.Position.X.Offset - inst.AnchorPoint.X * w\n\
         \t\t\ty = py + inst.Position.Y.Scale * ph + inst.Position.Y.Offset - inst.AnchorPoint.Y * h\n\
         \t\tend\n\
         \t\tlocal c = inst.BackgroundColor3\n\
         \t\tlocal interactive = inst:IsA(\"GuiButton\") or inst:IsA(\"TextBox\")\n\
         \t\ttable.insert(out, {{\n\
         \t\t\tname = inst:GetFullName(),\n\
         \t\t\tclass_name = inst.ClassName,\n\
         \t\t\tx = math.round(x * 10) / 10,\n\
         \t\t\ty = math.round(y * 10) / 10,\n\
         \t\t\tw = math.round(w * 10) / 10,\n\
         \t\t\th = math.round(h * 10) / 10,\n\
         \t\t\tbg_rgb = {{ math.round(c.R*255), math.round(c.G*255), math.round(c.B*255) }},\n\
         \t\t\tbg_alpha = math.clamp(1 - inst.BackgroundTransparency, 0, 1),\n\
         \t\t\tz_index = inst.ZIndex,\n\
         \t\t\tinteractive = interactive,\n\
         \t\t}})\n\
         \t\tfor _, ch in ipairs(inst:GetChildren()) do walk(ch, x, y, math.max(w, 1), math.max(h, 1)) end\n\
         \telse\n\
         \t\tfor _, ch in ipairs(inst:GetChildren()) do walk(ch, px, py, pw, ph) end\n\
         \tend\n\
         end\n\
         walk(root, 0, 0, VW, VH)\n\
         print(HttpService:JSONEncode(out))\n"
    )
}

fn blend_px(img: &mut RgbaImage, x: i32, y: i32, rgb: [u8; 3], alpha: f64) {
    if x < 0 || y < 0 || x >= img.width() as i32 || y >= img.height() as i32 {
        return;
    }
    let a = alpha.clamp(0.0, 1.0);
    let dst = img.get_pixel(x as u32, y as u32);
    let inv = 1.0 - a;
    let r = (f64::from(rgb[0]) * a + f64::from(dst[0]) * inv).round() as u8;
    let g = (f64::from(rgb[1]) * a + f64::from(dst[1]) * inv).round() as u8;
    let b = (f64::from(rgb[2]) * a + f64::from(dst[2]) * inv).round() as u8;
    img.put_pixel(x as u32, y as u32, Rgba([r, g, b, 255]));
}

fn draw_gui_box(
    img: &mut RgbaImage,
    x0: i32,
    y0: i32,
    w: i32,
    h: i32,
    fill_rgb: [u8; 3],
    fill_alpha: f64,
    border_rgb: [u8; 3],
) {
    if w <= 0 || h <= 0 {
        return;
    }
    let x1 = x0 + w;
    let y1 = y0 + h;
    let cx0 = x0.max(0);
    let cy0 = y0.max(0);
    let cx1 = x1.min(img.width() as i32);
    let cy1 = y1.min(img.height() as i32);
    if fill_alpha > 0.02 {
        for py in cy0..cy1 {
            for px in cx0..cx1 {
                blend_px(img, px, py, fill_rgb, fill_alpha);
            }
        }
    }
    for px in cx0..cx1 {
        blend_px(img, px, y0, border_rgb, 0.95);
        blend_px(img, px, y1 - 1, border_rgb, 0.95);
    }
    for py in cy0..cy1 {
        blend_px(img, x0, py, border_rgb, 0.95);
        blend_px(img, x1 - 1, py, border_rgb, 0.95);
    }
}

/// Renderiza en Rust puro un PNG preview de `ScreenGui` sin arrancar Play (`$0`),
/// marcando la zona TopBar (58px), elementos fuera de pantalla y botones solapados.
pub fn render_view_gui_png(
    viewport: [u32; 2],
    nodes: &[GuiRectNode],
    out_png: &Path,
) -> Result<GuiPreviewReport, String> {
    let vw = viewport[0].clamp(320, 3840);
    let vh = viewport[1].clamp(240, 2160);
    let canvas_w = 960u32;
    let canvas_h = ((u64::from(canvas_w) * u64::from(vh)) / u64::from(vw)).clamp(240, 960) as u32;
    let sx = f64::from(canvas_w) / f64::from(vw);
    let sy = f64::from(canvas_h) / f64::from(vh);

    let mut img = RgbaImage::from_pixel(canvas_w, canvas_h, Rgba([18, 22, 30, 255]));
    // Cuadrícula sutil y guía de safe-zone TopBar Roblox (58px)
    let topbar_y = (58.0 * sy).round() as i32;
    for y in (0..canvas_h as i32).step_by(64) {
        for x in 0..canvas_w as i32 {
            blend_px(&mut img, x, y, [38, 46, 62], 0.35);
        }
    }
    for x in (0..canvas_w as i32).step_by(64) {
        for y in 0..canvas_h as i32 {
            blend_px(&mut img, x, y, [38, 46, 62], 0.35);
        }
    }
    draw_gui_box(
        &mut img,
        0,
        0,
        canvas_w as i32,
        topbar_y.max(2),
        [245, 158, 11],
        0.10,
        [245, 158, 11],
    );

    let mut ordered: Vec<&GuiRectNode> = nodes.iter().collect();
    ordered.sort_by_key(|n| n.z_index);

    let mut out_of_bounds = Vec::new();
    let mut interactives: Vec<&GuiRectNode> = Vec::new();
    for n in &ordered {
        let oob = n.x < -1.0
            || n.y < -1.0
            || n.x + n.w > f64::from(vw) + 1.0
            || n.y + n.h > f64::from(vh) + 1.0;
        if oob {
            out_of_bounds.push(n.name.clone());
        }
        if n.interactive && n.w > 1.0 && n.h > 1.0 {
            interactives.push(n);
        }
        let border = if oob {
            [239, 68, 68]
        } else if n.interactive {
            [56, 189, 248]
        } else {
            [148, 163, 184]
        };
        draw_gui_box(
            &mut img,
            (n.x * sx).round() as i32,
            (n.y * sy).round() as i32,
            (n.w * sx).round().max(2.0) as i32,
            (n.h * sy).round().max(2.0) as i32,
            n.bg_rgb,
            n.bg_alpha.max(0.18),
            border,
        );
    }

    let mut overlaps = Vec::new();
    for (i, a) in interactives.iter().enumerate() {
        for b in interactives.iter().skip(i + 1) {
            let ox = (a.x + a.w).min(b.x + b.w) - a.x.max(b.x);
            let oy = (a.y + a.h).min(b.y + b.h) - a.y.max(b.y);
            if ox > 2.0 && oy > 2.0 {
                let min_area = (a.w * a.h).min(b.w * b.h).max(1.0);
                let pct = (ox * oy / min_area) * 100.0;
                if pct >= 8.0 {
                    overlaps.push(format!("{} <-> {} ({pct:.0}%)", a.name, b.name));
                    draw_gui_box(
                        &mut img,
                        (a.x.max(b.x) * sx).round() as i32,
                        (a.y.max(b.y) * sy).round() as i32,
                        (ox * sx).round().max(2.0) as i32,
                        (oy * sy).round().max(2.0) as i32,
                        [239, 68, 68],
                        0.45,
                        [254, 202, 202],
                    );
                }
            }
        }
    }

    if let Some(parent) = out_png.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    img.save(out_png)
        .map_err(|e| format!("No se pudo guardar view_gui PNG: {e}"))?;

    Ok(GuiPreviewReport {
        viewport: [vw, vh],
        element_count: nodes.len(),
        out_of_bounds_elements: out_of_bounds,
        overlapping_interactives: overlaps,
        out_png: Some(out_png.display().to_string()),
    })
}
