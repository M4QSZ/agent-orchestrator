//! Auditorías en vivo (`$0`) para cerrar el ciclo **Blender `.glb`/`.fbx` → Roblox Studio → Validación UGC/Avatar**:
//! - `import_verify`: verifica escala vs R15, límites `.glb` (`<=175` MeshParts, `<=2048` studs),
//!   integridad PBR (`SurfaceAppearance`/`TextureID`), `Anchored`, grounding al suelo y scripts ocultos
//!   (con `auto_fix` atómico vía `ChangeHistoryService` en modo `Edit`).
//! - `ugc_audit`: valida requisitos Roblox Marketplace UGC / Layered Clothing / Avatar R15 (`Handle`,
//!   `Attachment`, `WrapLayer`/`WrapTarget`, rig R15 completo, `FaceControls` FACS y cero scripts)
//!   y recomienda `roblox-studio::auto_setup_avatar` cuando falta rig/skinning/caging.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::direct_edit::{
    build_resolve_instance_luau, escape_luau_string, execute_live_luau_timeout,
    resolve_studio_and_datamodel,
};
use super::parse_tree::extract_json_slice;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RobloxImportIssue {
    pub severity: String,
    pub kind: String,
    pub path: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RobloxImportVerifyReport {
    pub datamodel: String,
    pub target_path: String,
    pub class_name: String,
    pub mesh_parts: u32,
    pub base_parts: u32,
    pub surface_appearances: u32,
    pub scripts_found: u32,
    pub has_humanoid: bool,
    pub bounds_size: [f64; 3],
    pub min_y: f64,
    pub floor_y: Option<f64>,
    pub auto_fixes_applied: Vec<String>,
    pub issues: Vec<RobloxImportIssue>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RobloxUgcAuditReport {
    pub datamodel: String,
    pub target_path: String,
    pub detected_type: String,
    pub bounds_size: [f64; 3],
    pub mesh_parts: u32,
    pub has_handle: bool,
    pub has_attachment: bool,
    pub wrap_layers: u32,
    pub wrap_targets: u32,
    pub r15_parts_present: u32,
    pub motor6d_count: u32,
    pub has_face_controls: bool,
    pub scripts_found: u32,
    pub recommend_auto_setup_avatar: bool,
    pub issues: Vec<RobloxImportIssue>,
}

fn build_target_resolver_luau(target_path: Option<&str>) -> Result<String, String> {
    if let Some(p) = target_path.map(str::trim).filter(|s| !s.is_empty()) {
        let resolve = build_resolve_instance_luau(p)?;
        let raw_lit = escape_luau_string(p);
        let stripped = p
            .strip_prefix("game.")
            .unwrap_or(p)
            .strip_prefix("Workspace.")
            .or_else(|| p.strip_prefix("workspace."))
            .unwrap_or(p.strip_prefix("game.").unwrap_or(p));
        let rel_lit = escape_luau_string(stripped);
        Ok(format!(
            "local _target = nil\n\
             local _okDirect, _directInst = pcall(function()\n{resolve}return inst\nend)\n\
             if _okDirect and _directInst then\n\
               _target = _directInst\n\
             else\n\
               local _ws = game:GetService(\"Workspace\")\n\
               _target = _ws:FindFirstChild({rel_lit}, true)\n\
             end\n\
             if not _target then\n\
               error(\"No se encontró target_path '\" .. {raw_lit} .. \"' en Studio.\")\n\
             end\n"
        ))
    } else {
        Ok(
            "local _target = nil\n\
             local _okSel, _sel = pcall(function() return game:GetService(\"Selection\"):Get() end)\n\
             if _okSel and _sel and #_sel > 0 then\n\
               _target = _sel[1]\n\
             end\n\
             if not _target then\n\
               local _ws = game:GetService(\"Workspace\")\n\
               local _ch = _ws:GetChildren()\n\
               for i = #_ch, 1, -1 do\n\
                 local c = _ch[i]\n\
                 if (c:IsA(\"Model\") or c:IsA(\"Accessory\") or c:IsA(\"MeshPart\")) and c.Name ~= \"Terrain\" and c.Name ~= \"Camera\" then\n\
                   _target = c\n\
                   break\n\
                 end\n\
               end\n\
             end\n\
             if not _target then\n\
               error(\"No se encontró ningún Model/MeshPart/Accessory seleccionado o reciente en Workspace. Pasa target_path explícito.\")\n\
             end\n"
                .to_string(),
        )
    }
}

/// Genera script Luau (`$0`) para auditar un asset recién importado desde Blender/Creator Store en Studio.
pub fn build_import_verify_luau(
    target_path: Option<&str>,
    expected_height_studs: Option<f64>,
    auto_fix: bool,
) -> Result<String, String> {
    let resolver = build_target_resolver_luau(target_path)?;
    let exp_h = expected_height_studs
        .filter(|v| v.is_finite() && *v > 0.0)
        .map(|v| format!("{v:.3}"))
        .unwrap_or_else(|| "nil".to_string());
    let fix_lit = if auto_fix { "true" } else { "false" };
    Ok(format!(
        "local HttpService = game:GetService(\"HttpService\")\n\
         local RunService = game:GetService(\"RunService\")\n\
         local Workspace = game:GetService(\"Workspace\")\n\
         {resolver}\
         local _expectedH = {exp_h}\n\
         local _autoFix = {fix_lit}\n\
         local _issues = {{}}\n\
         local _fixes = {{}}\n\
         local function addIssue(sev, kind, inst, detail)\n\
           if #_issues < 80 then\n\
             table.insert(_issues, {{ severity = sev, kind = kind, path = inst and inst:GetFullName() or _target:GetFullName(), detail = detail }})\n\
           end\n\
         end\n\
         local _hasHumanoid = _target:FindFirstChildOfClass(\"Humanoid\") ~= nil\n\
         local _parts = {{}}\n\
         if _target:IsA(\"BasePart\") then table.insert(_parts, _target) end\n\
         local _meshCount = 0\n\
         local _saCount = 0\n\
         local _scriptsFound = 0\n\
         local _unanchored = {{}}\n\
         local _suspiciousScripts = {{}}\n\
         for _, d in ipairs(_target:GetDescendants()) do\n\
           if d:IsA(\"BasePart\") then table.insert(_parts, d) end\n\
           if d:IsA(\"LuaSourceContainer\") then\n\
             _scriptsFound += 1\n\
             local src = \"\"\n\
             pcall(function() src = d.Source or \"\" end)\n\
             local low = string.lower(src)\n\
             if string.find(low, \"getfenv\", 1, true) or string.find(low, \"loadstring\", 1, true) or string.match(low, \"require%s*%(%s*%d+\") then\n\
               table.insert(_suspiciousScripts, d)\n\
               addIssue(\"error\", \"backdoor_script\", d, \"Script sospechoso (require(id)/getfenv/loadstring) dentro del asset importado.\")\n\
             else\n\
               addIssue(\"warn\", \"embedded_script\", d, \"Script incrustado dentro del modelo importado (revisar antes de usar).\")\n\
             end\n\
           end\n\
         end\n\
         for _, p in ipairs(_parts) do\n\
           if p:IsA(\"MeshPart\") then\n\
             _meshCount += 1\n\
             if not p.MeshId or p.MeshId == \"\" then\n\
               addIssue(\"error\", \"empty_mesh_id\", p, \"MeshPart sin MeshId cargado.\")\n\
             end\n\
             local sa = p:FindFirstChildOfClass(\"SurfaceAppearance\")\n\
             if sa then\n\
               _saCount += 1\n\
               if (not sa.ColorMap or sa.ColorMap == \"\") and (not p.TextureID or p.TextureID == \"\") then\n\
                 addIssue(\"warn\", \"empty_pbr_albedo\", sa, \"SurfaceAppearance sin ColorMap (puede verse gris/plástico).\")\n\
               end\n\
             elseif not p.TextureID or p.TextureID == \"\" then\n\
               addIssue(\"warn\", \"missing_pbr_texture\", p, \"MeshPart sin SurfaceAppearance ni TextureID.\")\n\
             end\n\
           end\n\
           if not _hasHumanoid and not p.Anchored then\n\
             table.insert(_unanchored, p)\n\
           end\n\
         end\n\
         if _meshCount > 175 then\n\
           addIssue(\"error\", \"meshpart_limit_exceeded\", _target, string.format(\"%d MeshParts superan el límite recomendado de 175 por .glb.\", _meshCount))\n\
         elseif _meshCount > 120 then\n\
           addIssue(\"warn\", \"meshpart_count_high\", _target, string.format(\"%d MeshParts (cerca del tope de 175; considera combinar mallas).\", _meshCount))\n\
         end\n\
         if #_unanchored > 0 then\n\
           addIssue(\"warn\", \"unanchored_parts\", _target, string.format(\"%d/%d BaseParts estáticas sin Anchored=true (caerán en Play).\", #_unanchored, #_parts))\n\
         end\n\
         local _cf, _size\n\
         if _target:IsA(\"Model\") then\n\
           _cf, _size = _target:GetBoundingBox()\n\
         elseif _target:IsA(\"BasePart\") then\n\
           _cf, _size = _target.CFrame, _target.Size\n\
         else\n\
           _cf, _size = CFrame.new(), Vector3.new(0, 0, 0)\n\
         end\n\
         local _maxDim = math.max(_size.X, _size.Y, _size.Z)\n\
         if _maxDim > 2048 then\n\
           addIssue(\"error\", \"bounds_exceed_2048\", _target, string.format(\"Dimensión %.1f studs supera el límite de 2048 studs de Roblox.\", _maxDim))\n\
         elseif _maxDim < 0.1 and #_parts > 0 then\n\
           addIssue(\"warn\", \"scale_too_small\", _target, string.format(\"Modelo diminuto (%.3f studs) — revisa escala 1 stud = 0.28 m en Blender.\", _maxDim))\n\
         elseif _maxDim > 400 then\n\
           addIssue(\"warn\", \"scale_very_large\", _target, string.format(\"Modelo enorme (%.1f studs) — confirma escala contra avatar R15 (5.5 studs).\", _maxDim))\n\
         end\n\
         if _expectedH and _size.Y > 0.001 then\n\
           local ratio = math.abs(_size.Y - _expectedH) / _expectedH\n\
           if ratio > 0.25 then\n\
             addIssue(\"warn\", \"height_mismatch\", _target, string.format(\"Altura real %.2f studs vs esperada %.2f studs (desvío %.0f%%).\", _size.Y, _expectedH, ratio * 100))\n\
           end\n\
         end\n\
         local _minY = _cf.Position.Y - (_size.Y * 0.5)\n\
         local _floorY = nil\n\
         if #_parts > 0 then\n\
           local params = RaycastParams.new()\n\
           params.FilterType = Enum.RaycastFilterType.Exclude\n\
           params.FilterDescendantsInstances = {{ _target }}\n\
           local origin = Vector3.new(_cf.Position.X, _minY + 1.0, _cf.Position.Z)\n\
           local hit = Workspace:Raycast(origin, Vector3.new(0, -120, 0), params)\n\
           if hit then _floorY = hit.Position.Y else _floorY = 0 end\n\
           local gap = _minY - _floorY\n\
           if gap > 0.35 then\n\
             addIssue(\"warn\", \"floating_asset\", _target, string.format(\"Base flotando %.2f studs sobre el suelo (minY=%.2f, floorY=%.2f).\", gap, _minY, _floorY))\n\
           elseif gap < -1.5 then\n\
             addIssue(\"warn\", \"sunk_asset\", _target, string.format(\"Base hundida %.2f studs bajo el suelo (minY=%.2f, floorY=%.2f).\", -gap, _minY, _floorY))\n\
           end\n\
         end\n\
         if _autoFix and not RunService:IsRunning() then\n\
           local chs = game:GetService(\"ChangeHistoryService\")\n\
           local rec = nil\n\
           pcall(function() rec = chs:TryBeginRecording(\"CockpitImportAutoFix\", \"Cockpit Import Auto-Fix\") end)\n\
           if #_unanchored > 0 then\n\
             for _, p in ipairs(_unanchored) do p.Anchored = true end\n\
             table.insert(_fixes, string.format(\"Anchored=true aplicado a %d BaseParts\", #_unanchored))\n\
           end\n\
           if _floorY ~= nil and #_parts > 0 then\n\
             local gap = _minY - _floorY\n\
             if gap > 0.35 or gap < -1.5 then\n\
               local dy = _floorY - _minY\n\
               if _target:IsA(\"Model\") then\n\
                 _target:PivotTo(_target:GetPivot() + Vector3.new(0, dy, 0))\n\
               elseif _target:IsA(\"BasePart\") then\n\
                 _target.CFrame = _target.CFrame + Vector3.new(0, dy, 0)\n\
               end\n\
               _minY = _floorY\n\
               table.insert(_fixes, string.format(\"Grounding ajustado dy=%.2f studs hacia floorY=%.2f\", dy, _floorY))\n\
             end\n\
           end\n\
           if rec then pcall(function() chs:FinishRecording(rec, Enum.FinishRecordingOperation.Commit) end) end\n\
         end\n\
         local payload = {{\n\
           target_path = _target:GetFullName(),\n\
           class_name = _target.ClassName,\n\
           mesh_parts = _meshCount,\n\
           base_parts = #_parts,\n\
           surface_appearances = _saCount,\n\
           scripts_found = _scriptsFound,\n\
           has_humanoid = _hasHumanoid,\n\
           bounds_size = {{ math.floor(_size.X * 100 + 0.5) / 100, math.floor(_size.Y * 100 + 0.5) / 100, math.floor(_size.Z * 100 + 0.5) / 100 }},\n\
           min_y = math.floor(_minY * 100 + 0.5) / 100,\n\
           floor_y = _floorY and (math.floor(_floorY * 100 + 0.5) / 100) or nil,\n\
           auto_fixes_applied = _fixes,\n\
           issues = _issues,\n\
         }}\n\
         return HttpService:JSONEncode(payload)\n"
    ))
}

pub fn parse_import_verify_output(
    raw: &str,
    datamodel: &str,
) -> Result<RobloxImportVerifyReport, String> {
    let json_slice = extract_json_slice(raw, false)
        .ok_or_else(|| format!("Studio no devolvió JSON de import_verify: {}", raw.trim()))?;
    let val: serde_json::Value = serde_json::from_str(json_slice)
        .map_err(|e| format!("JSON inválido en import_verify: {e}"))?;
    let b = val.get("bounds_size").and_then(|v| v.as_array());
    let bounds_size = [
        b.and_then(|a| a.first()).and_then(|v| v.as_f64()).unwrap_or(0.0),
        b.and_then(|a| a.get(1)).and_then(|v| v.as_f64()).unwrap_or(0.0),
        b.and_then(|a| a.get(2)).and_then(|v| v.as_f64()).unwrap_or(0.0),
    ];
    let issues: Vec<RobloxImportIssue> = val
        .get("issues")
        .cloned()
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default();
    let auto_fixes_applied: Vec<String> = val
        .get("auto_fixes_applied")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    Ok(RobloxImportVerifyReport {
        datamodel: datamodel.to_string(),
        target_path: val
            .get("target_path")
            .and_then(|v| v.as_str())
            .unwrap_or("Workspace")
            .to_string(),
        class_name: val
            .get("class_name")
            .and_then(|v| v.as_str())
            .unwrap_or("Model")
            .to_string(),
        mesh_parts: val.get("mesh_parts").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
        base_parts: val.get("base_parts").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
        surface_appearances: val
            .get("surface_appearances")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as u32,
        scripts_found: val.get("scripts_found").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
        has_humanoid: val.get("has_humanoid").and_then(|v| v.as_bool()).unwrap_or(false),
        bounds_size,
        min_y: val.get("min_y").and_then(|v| v.as_f64()).unwrap_or(0.0),
        floor_y: val.get("floor_y").and_then(|v| v.as_f64()),
        auto_fixes_applied,
        issues,
    })
}

pub fn format_import_verify_report(rep: &RobloxImportVerifyReport) -> String {
    let errors = rep
        .issues
        .iter()
        .filter(|i| i.severity.eq_ignore_ascii_case("error"))
        .count();
    let warns = rep.issues.len().saturating_sub(errors);
    let verdict = if errors == 0 && warns == 0 {
        "PASS"
    } else if errors == 0 {
        "WARN"
    } else {
        "FAIL"
    };
    let mut out = format!(
        "# Roblox Post-Import Asset Audit ($0 · DataModel={}) — VERDICT: {verdict}\n\
         - Target: `game.{}` (`{}`)\n\
         - Parts: {} MeshParts (<=175) · {} BaseParts · {} SurfaceAppearance · {} Scripts\n\
         - Bounds (studs): {:.2} × {:.2} × {:.2} (R15 ≈ 5.5 st) · minY={:.2}{}\n",
        rep.datamodel,
        rep.target_path.trim_start_matches("game."),
        rep.class_name,
        rep.mesh_parts,
        rep.base_parts,
        rep.surface_appearances,
        rep.scripts_found,
        rep.bounds_size[0],
        rep.bounds_size[1],
        rep.bounds_size[2],
        rep.min_y,
        rep.floor_y
            .map(|fy| format!(" · floorY={fy:.2}"))
            .unwrap_or_default(),
    );
    if !rep.auto_fixes_applied.is_empty() {
        out.push_str(&format!(
            "- Auto-fixes applied (ChangeHistoryService): {}\n",
            rep.auto_fixes_applied.join("; ")
        ));
    }
    if rep.issues.is_empty() {
        out.push_str("- Issues: 0 — asset listo en Studio.\n");
    } else {
        out.push_str(&format!("\n## Issues ({errors} errors, {warns} warnings)\n"));
        for issue in &rep.issues {
            out.push_str(&format!(
                "- [{}][{}] `game.{}` — {}\n",
                issue.severity.to_ascii_uppercase(),
                issue.kind,
                issue.path.trim_start_matches("game."),
                issue.detail
            ));
        }
    }
    out
}

pub fn run_live_import_verify(
    studio_id: Option<&str>,
    datamodel: Option<&str>,
    target_path: Option<&str>,
    expected_height_studs: Option<f64>,
    auto_fix: bool,
) -> Result<RobloxImportVerifyReport, String> {
    let (sid, dm) = resolve_studio_and_datamodel(studio_id, datamodel)?;
    let code = build_import_verify_luau(target_path, expected_height_studs, auto_fix)?;
    let raw = execute_live_luau_timeout(&sid, &dm, &code, Duration::from_secs(12))?;
    parse_import_verify_output(&raw, &dm)
}

/// Genera script Luau (`$0`) para validar compatibilidad Roblox Marketplace UGC / Layered Clothing / Avatar R15.
pub fn build_ugc_audit_luau(target_path: Option<&str>, ugc_type: &str) -> Result<String, String> {
    let resolver = build_target_resolver_luau(target_path)?;
    let requested = match ugc_type.trim().to_ascii_lowercase().as_str() {
        "accessory" | "clothing" | "avatar" => ugc_type.trim().to_ascii_lowercase(),
        _ => "auto".to_string(),
    };
    let req_lit = escape_luau_string(&requested);
    Ok(format!(
        "local HttpService = game:GetService(\"HttpService\")\n\
         {resolver}\
         local _reqType = {req_lit}\n\
         local _issues = {{}}\n\
         local function addIssue(sev, kind, inst, detail)\n\
           if #_issues < 80 then\n\
             table.insert(_issues, {{ severity = sev, kind = kind, path = inst and inst:GetFullName() or _target:GetFullName(), detail = detail }})\n\
           end\n\
         end\n\
         local _r15Set = {{\n\
           Head=true, UpperTorso=true, LowerTorso=true,\n\
           LeftUpperArm=true, LeftLowerArm=true, LeftHand=true,\n\
           RightUpperArm=true, RightLowerArm=true, RightHand=true,\n\
           LeftUpperLeg=true, LeftLowerLeg=true, LeftFoot=true,\n\
           RightUpperLeg=true, RightLowerLeg=true, RightFoot=true,\n\
         }}\n\
         local _meshCount = 0\n\
         local _wrapLayers = 0\n\
         local _wrapTargets = 0\n\
         local _motor6d = 0\n\
         local _scriptsFound = 0\n\
         local _hasFaceControls = false\n\
         local _r15Found = {{}}\n\
         local _handle = _target:FindFirstChild(\"Handle\")\n\
         if not _handle and _target:IsA(\"BasePart\") then _handle = _target end\n\
         local _hasAttachment = _handle ~= nil and _handle:FindFirstChildOfClass(\"Attachment\") ~= nil\n\
         local _hasHumanoid = _target:FindFirstChildOfClass(\"Humanoid\") ~= nil\n\
         local _all = _target:GetDescendants()\n\
         table.insert(_all, _target)\n\
         for _, d in ipairs(_all) do\n\
           if d:IsA(\"MeshPart\") then\n\
             _meshCount += 1\n\
             if not d.MeshId or d.MeshId == \"\" then\n\
               addIssue(\"error\", \"ugc_empty_mesh\", d, \"MeshPart sin MeshId válido.\")\n\
             end\n\
             local sa = d:FindFirstChildOfClass(\"SurfaceAppearance\")\n\
             if (not sa or not sa.ColorMap or sa.ColorMap == \"\") and (not d.TextureID or d.TextureID == \"\") then\n\
               addIssue(\"warn\", \"ugc_missing_texture\", d, \"MeshPart UGC sin SurfaceAppearance.ColorMap ni TextureID.\")\n\
             end\n\
           elseif d:IsA(\"WrapLayer\") then\n\
             _wrapLayers += 1\n\
             if not d.CageMeshId or d.CageMeshId == \"\" or not d.ReferenceMeshId or d.ReferenceMeshId == \"\" then\n\
               addIssue(\"error\", \"ugc_incomplete_wrap_layer\", d, \"WrapLayer requiere CageMeshId y ReferenceMeshId válidos.\")\n\
             end\n\
           elseif d:IsA(\"WrapTarget\") then\n\
             _wrapTargets += 1\n\
           elseif d:IsA(\"Motor6D\") then\n\
             _motor6d += 1\n\
           elseif d:IsA(\"FaceControls\") then\n\
             _hasFaceControls = true\n\
           elseif d:IsA(\"LuaSourceContainer\") then\n\
             _scriptsFound += 1\n\
             addIssue(\"error\", \"ugc_forbidden_script\", d, \"Roblox Marketplace rechaza cualquier Script/LocalScript/ModuleScript dentro de un artículo UGC.\")\n\
           end\n\
           if d:IsA(\"BasePart\") and _r15Set[d.Name] then _r15Found[d.Name] = true end\n\
         end\n\
         local _r15Count = 0\n\
         for _ in pairs(_r15Found) do _r15Count += 1 end\n\
         local _detected = _reqType\n\
         if _detected == \"auto\" then\n\
           if _hasHumanoid or _r15Count >= 6 then\n\
             _detected = \"avatar\"\n\
           elseif _wrapLayers > 0 then\n\
             _detected = \"clothing\"\n\
           elseif _target:IsA(\"Accessory\") then\n\
             _detected = \"accessory\"\n\
           else\n\
             _detected = \"accessory\"\n\
           end\n\
         end\n\
         local _size = Vector3.new(0, 0, 0)\n\
         if _target:IsA(\"Model\") then\n\
           local _, s = _target:GetBoundingBox()\n\
           _size = s\n\
         elseif _handle and _handle:IsA(\"BasePart\") then\n\
           _size = _handle.Size\n\
         end\n\
         local _recAutoSetup = false\n\
         if _detected == \"accessory\" then\n\
           if not _target:IsA(\"Accessory\") then\n\
             addIssue(\"error\", \"ugc_not_accessory\", _target, \"Para publicar accesorio UGC el nodo raíz debe ser `Accessory`.\")\n\
           end\n\
           if not _handle then\n\
             addIssue(\"error\", \"ugc_missing_handle\", _target, \"Falta hijo `Handle` (`MeshPart`/`Part`) obligatorio en `Accessory`.\")\n\
           elseif not _hasAttachment then\n\
             addIssue(\"error\", \"ugc_missing_attachment\", _handle, \"Falta `Attachment` (ej. HatAttachment/BackAttachment) dentro de `Handle`.\")\n\
           end\n\
           if _size.X > 10 or _size.Y > 10 or _size.Z > 10 then\n\
             addIssue(\"error\", \"ugc_bounds_exceeded\", _target, string.format(\"Accesorio %.2f×%.2f×%.2f studs excede el máximo general UGC (10×10×10 studs; sombreros/cara <=4 studs).\", _size.X, _size.Y, _size.Z))\n\
           end\n\
         elseif _detected == \"clothing\" then\n\
           if not _target:IsA(\"Accessory\") then\n\
             addIssue(\"error\", \"ugc_clothing_not_accessory\", _target, \"Layered Clothing requiere raíz `Accessory` con `Handle` + `WrapLayer`.\")\n\
           end\n\
           if not _handle then\n\
             addIssue(\"error\", \"ugc_missing_handle\", _target, \"Falta `Handle` (`MeshPart`) para Layered Clothing.\")\n\
           end\n\
           if _wrapLayers == 0 then\n\
             addIssue(\"error\", \"ugc_missing_wrap_layer\", _target, \"Falta `WrapLayer` con cage inner/outer para Layered Clothing.\")\n\
           end\n\
         elseif _detected == \"avatar\" then\n\
           if not _hasHumanoid then\n\
             _recAutoSetup = true\n\
             addIssue(\"error\", \"avatar_missing_humanoid\", _target, \"Falta `Humanoid` en el avatar R15.\")\n\
           end\n\
           if _r15Count < 15 then\n\
             _recAutoSetup = true\n\
             addIssue(\"error\", \"avatar_incomplete_r15\", _target, string.format(\"Rig R15 incompleto (%d/15 partes estándar). Usa `roblox-studio::auto_setup_avatar` para auto-rig/skin/caging/FACS.\", _r15Count))\n\
           end\n\
           if _motor6d < 14 then\n\
             _recAutoSetup = true\n\
             addIssue(\"warn\", \"avatar_missing_motor6d\", _target, string.format(\"Solo %d Motor6D encontrados (R15 estándar usa >=14).\", _motor6d))\n\
           end\n\
           if _wrapTargets == 0 then\n\
             _recAutoSetup = true\n\
             addIssue(\"warn\", \"avatar_missing_wrap_targets\", _target, \"Sin `WrapTarget` cages (ropa Layered Clothing no ajustará; ejecuta `auto_setup_avatar`).\")\n\
           end\n\
           if not _hasFaceControls then\n\
             _recAutoSetup = true\n\
             addIssue(\"warn\", \"avatar_missing_face_controls\", _target, \"Sin `FaceControls` (cabeza dinámica FACS recomendada para Marketplace).\")\n\
           end\n\
         end\n\
         local payload = {{\n\
           target_path = _target:GetFullName(),\n\
           detected_type = _detected,\n\
           bounds_size = {{ math.floor(_size.X * 100 + 0.5) / 100, math.floor(_size.Y * 100 + 0.5) / 100, math.floor(_size.Z * 100 + 0.5) / 100 }},\n\
           mesh_parts = _meshCount,\n\
           has_handle = _handle ~= nil,\n\
           has_attachment = _hasAttachment,\n\
           wrap_layers = _wrapLayers,\n\
           wrap_targets = _wrapTargets,\n\
           r15_parts_present = _r15Count,\n\
           motor6d_count = _motor6d,\n\
           has_face_controls = _hasFaceControls,\n\
           scripts_found = _scriptsFound,\n\
           recommend_auto_setup_avatar = _recAutoSetup,\n\
           issues = _issues,\n\
         }}\n\
         return HttpService:JSONEncode(payload)\n"
    ))
}

pub fn parse_ugc_audit_output(raw: &str, datamodel: &str) -> Result<RobloxUgcAuditReport, String> {
    let json_slice = extract_json_slice(raw, false)
        .ok_or_else(|| format!("Studio no devolvió JSON de ugc_audit: {}", raw.trim()))?;
    let val: serde_json::Value = serde_json::from_str(json_slice)
        .map_err(|e| format!("JSON inválido en ugc_audit: {e}"))?;
    let b = val.get("bounds_size").and_then(|v| v.as_array());
    let bounds_size = [
        b.and_then(|a| a.first()).and_then(|v| v.as_f64()).unwrap_or(0.0),
        b.and_then(|a| a.get(1)).and_then(|v| v.as_f64()).unwrap_or(0.0),
        b.and_then(|a| a.get(2)).and_then(|v| v.as_f64()).unwrap_or(0.0),
    ];
    let issues: Vec<RobloxImportIssue> = val
        .get("issues")
        .cloned()
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default();
    Ok(RobloxUgcAuditReport {
        datamodel: datamodel.to_string(),
        target_path: val
            .get("target_path")
            .and_then(|v| v.as_str())
            .unwrap_or("Workspace")
            .to_string(),
        detected_type: val
            .get("detected_type")
            .and_then(|v| v.as_str())
            .unwrap_or("accessory")
            .to_string(),
        bounds_size,
        mesh_parts: val.get("mesh_parts").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
        has_handle: val.get("has_handle").and_then(|v| v.as_bool()).unwrap_or(false),
        has_attachment: val
            .get("has_attachment")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        wrap_layers: val.get("wrap_layers").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
        wrap_targets: val.get("wrap_targets").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
        r15_parts_present: val
            .get("r15_parts_present")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as u32,
        motor6d_count: val.get("motor6d_count").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
        has_face_controls: val
            .get("has_face_controls")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        scripts_found: val.get("scripts_found").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
        recommend_auto_setup_avatar: val
            .get("recommend_auto_setup_avatar")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        issues,
    })
}

pub fn format_ugc_audit_report(rep: &RobloxUgcAuditReport) -> String {
    let errors = rep
        .issues
        .iter()
        .filter(|i| i.severity.eq_ignore_ascii_case("error"))
        .count();
    let warns = rep.issues.len().saturating_sub(errors);
    let verdict = if errors == 0 && warns == 0 {
        "PASS"
    } else if errors == 0 {
        "WARN"
    } else {
        "FAIL"
    };
    let mut out = format!(
        "# Roblox UGC / Avatar Validation ($0 · DataModel={} · type={}) — VERDICT: {verdict}\n\
         - Target: `game.{}` · Bounds: {:.2} × {:.2} × {:.2} studs · {} MeshParts · {} Scripts\n\
         - Structure: Handle={} · Attachment={} · WrapLayer={} · WrapTarget={} · R15={}/15 · Motor6D={} · FaceControls={}\n",
        rep.datamodel,
        rep.detected_type,
        rep.target_path.trim_start_matches("game."),
        rep.bounds_size[0],
        rep.bounds_size[1],
        rep.bounds_size[2],
        rep.mesh_parts,
        rep.scripts_found,
        rep.has_handle,
        rep.has_attachment,
        rep.wrap_layers,
        rep.wrap_targets,
        rep.r15_parts_present,
        rep.motor6d_count,
        rep.has_face_controls,
    );
    if rep.recommend_auto_setup_avatar {
        out.push_str(
            "- Recommendation: Ejecuta `roblox-studio::auto_setup_avatar` para generar rig R15, skinning, WrapTarget cages y FaceControls FACS automáticamente.\n",
        );
    }
    if rep.issues.is_empty() {
        out.push_str("- Issues: 0 — cumple pre-chequeos UGC/Avatar.\n");
    } else {
        out.push_str(&format!("\n## Issues ({errors} errors, {warns} warnings)\n"));
        for issue in &rep.issues {
            out.push_str(&format!(
                "- [{}][{}] `game.{}` — {}\n",
                issue.severity.to_ascii_uppercase(),
                issue.kind,
                issue.path.trim_start_matches("game."),
                issue.detail
            ));
        }
    }
    out
}

pub fn run_live_ugc_audit(
    studio_id: Option<&str>,
    datamodel: Option<&str>,
    target_path: Option<&str>,
    ugc_type: &str,
) -> Result<RobloxUgcAuditReport, String> {
    let (sid, dm) = resolve_studio_and_datamodel(studio_id, datamodel)?;
    let code = build_ugc_audit_luau(target_path, ugc_type)?;
    let raw = execute_live_luau_timeout(&sid, &dm, &code, Duration::from_secs(12))?;
    parse_ugc_audit_output(&raw, &dm)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_and_parses_import_verify_and_ugc_audit() {
        let code = build_import_verify_luau(Some("Workspace.SportsCar"), Some(6.5), true).unwrap();
        assert!(code.contains("SportsCar") && code.contains("CockpitImportAutoFix"));
        assert!(code.contains("SurfaceAppearance") && code.contains("Raycast"));

        let raw_imp = r#"Result: {"target_path":"Workspace.SportsCar","class_name":"Model","mesh_parts":18,"base_parts":20,"surface_appearances":12,"scripts_found":0,"has_humanoid":false,"bounds_size":[12.4,6.4,24.0],"min_y":0.0,"floor_y":0.0,"auto_fixes_applied":["Anchored=true aplicado a 20 BaseParts"],"issues":[{"severity":"warn","kind":"unanchored_parts","path":"Workspace.SportsCar","detail":"20/20 BaseParts estáticas sin Anchored=true"}]}"#;
        let rep = parse_import_verify_output(raw_imp, "Edit").unwrap();
        assert_eq!(rep.mesh_parts, 18);
        assert_eq!(rep.auto_fixes_applied.len(), 1);
        let md = format_import_verify_report(&rep);
        assert!(md.contains("VERDICT: WARN") && md.contains("Anchored=true aplicado"));

        let ugc_code = build_ugc_audit_luau(Some("Workspace.HeroAvatar"), "avatar").unwrap();
        assert!(ugc_code.contains("FaceControls") && ugc_code.contains("auto_setup_avatar"));

        let raw_ugc = r#"{"target_path":"Workspace.HeroAvatar","detected_type":"avatar","bounds_size":[4.2,5.6,2.1],"mesh_parts":15,"has_handle":false,"has_attachment":false,"wrap_layers":0,"wrap_targets":0,"r15_parts_present":10,"motor6d_count":8,"has_face_controls":false,"scripts_found":0,"recommend_auto_setup_avatar":true,"issues":[{"severity":"error","kind":"avatar_incomplete_r15","path":"Workspace.HeroAvatar","detail":"Rig R15 incompleto (10/15)"}]}"#;
        let ugc = parse_ugc_audit_output(raw_ugc, "Edit").unwrap();
        assert!(ugc.recommend_auto_setup_avatar);
        assert_eq!(ugc.r15_parts_present, 10);
        let ugc_md = format_ugc_audit_report(&ugc);
        assert!(ugc_md.contains("VERDICT: FAIL") && ugc_md.contains("auto_setup_avatar"));
    }
}
