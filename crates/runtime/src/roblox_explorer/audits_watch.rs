//! Auditorías en vivo (`ui_audit`, `perf_check`) y Watchlist de variables en Play/Edit (`$0`).

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::direct_edit::{
    LuauScalarValue, build_resolve_instance_luau, escape_luau_string, execute_live_luau,
    execute_live_luau_timeout, luau_scalar_literal, parse_luau_scalar,
    resolve_studio_and_datamodel,
};
use super::parse_tree::extract_json_slice;

// ---------------------------------------------------------------------------
// 1. UI Layout / Overlap Audit ($0 tokens)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RobloxUiAuditIssue {
    pub severity: String,
    pub kind: String,
    pub path: String,
    #[serde(default)]
    pub other_path: Option<String>,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RobloxUiAuditReport {
    pub datamodel: String,
    pub viewport: [f64; 2],
    pub gui_inset: [f64; 2],
    pub screen_guis_scanned: u32,
    pub elements_scanned: u32,
    pub issues: Vec<RobloxUiAuditIssue>,
}

/// Genera un script Luau determinista (`$0`) para detectar solapes, fuera de pantalla, `TextFits` y tap targets.
pub fn build_ui_audit_luau(target_path: Option<&str>, min_tap_px: u32) -> Result<String, String> {
    let min_tap = min_tap_px.clamp(20, 96);
    let root_setup = if let Some(p) = target_path.map(str::trim).filter(|s| !s.is_empty()) {
        let resolve = build_resolve_instance_luau(p)?;
        let raw_lit = escape_luau_string(p);
        let stripped = p
            .strip_prefix("game.")
            .unwrap_or(p)
            .strip_prefix("Players.LocalPlayer.PlayerGui.")
            .or_else(|| p.strip_prefix("PlayerGui."))
            .or_else(|| p.strip_prefix("StarterGui."))
            .unwrap_or(p.strip_prefix("game.").unwrap_or(p));
        let rel_lit = escape_luau_string(stripped);
        format!(
            "local _roots = {{}}\n\
             local _targetNotFound = nil\n\
             local _okDirect, _directInst = pcall(function()\n{resolve}return inst\nend)\n\
             if _okDirect and _directInst then\n\
               table.insert(_roots, _directInst)\n\
             else\n\
               local function _walkFrom(base, relPath)\n\
                 if not base then return nil end\n\
                 local cur = base\n\
                 for seg in string.gmatch(relPath, \"[^%.]+\") do\n\
                   cur = cur and cur:FindFirstChild(seg)\n\
                 end\n\
                 return cur or base:FindFirstChild(relPath, true)\n\
               end\n\
               local _lp = Players.LocalPlayer\n\
               local _pg = _lp and _lp:FindFirstChildOfClass(\"PlayerGui\")\n\
               local _okSg, _sg = pcall(function() return game:GetService(\"StarterGui\") end)\n\
               local _found = _walkFrom(_pg, {rel_lit}) or _walkFrom(_okSg and _sg or nil, {rel_lit})\n\
               if _found then\n\
                 table.insert(_roots, _found)\n\
               else\n\
                 local _avail = {{}}\n\
                 local _scanRoot = _pg or (_okSg and _sg or nil)\n\
                 if _scanRoot then\n\
                   for _, ch in ipairs(_scanRoot:GetChildren()) do\n\
                     if ch:IsA(\"ScreenGui\") then table.insert(_avail, ch.Name) end\n\
                   end\n\
                 end\n\
                 _targetNotFound = string.format(\"No se encontró target_path '%s' en PlayerGui/StarterGui. Disponibles: %s\", {raw_lit}, (#_avail > 0 and table.concat(_avail, \", \") or \"(ninguno)\"))\n\
               end\n\
             end\n"
        )
    } else {
        "local _roots = {}\n\
         local _targetNotFound = nil\n\
         if RunService:IsRunning() and RunService:IsClient() then\n\
           local lp = Players.LocalPlayer\n\
           local pg = lp and lp:FindFirstChildOfClass(\"PlayerGui\")\n\
           if pg then table.insert(_roots, pg) end\n\
         end\n\
         if #_roots == 0 then\n\
           local okSg, sg = pcall(function() return game:GetService(\"StarterGui\") end)\n\
           if okSg and sg then table.insert(_roots, sg) end\n\
         end\n"
            .to_string()
    };

    Ok(format!(
        "local HttpService = game:GetService(\"HttpService\")\n\
         local GuiService = game:GetService(\"GuiService\")\n\
         local RunService = game:GetService(\"RunService\")\n\
         local Players = game:GetService(\"Players\")\n\
         local MIN_TAP = {min_tap}\n\
         local MAX_ISSUES = 80\n\
         local cam = workspace.CurrentCamera\n\
         local vp = (cam and cam.ViewportSize) or Vector2.new(1280, 720)\n\
         if vp.X <= 1 or vp.Y <= 1 then vp = Vector2.new(1280, 720) end\n\
         local insetTop, insetBot = Vector2.new(0, 0), Vector2.new(0, 0)\n\
         pcall(function() insetTop, insetBot = GuiService:GetGuiInset() end)\n\
         {root_setup}\
         local function relPath(inst)\n\
           local ok, full = pcall(function() return inst:GetFullName() end)\n\
           return ok and full or inst.Name\n\
         end\n\
         local function isVisibleChain(obj, stopAt)\n\
           local cur = obj\n\
           while cur and cur ~= game do\n\
             if cur:IsA(\"GuiObject\") and not cur.Visible then return false end\n\
             if cur:IsA(\"LayerCollector\") and not cur.Enabled then return false end\n\
             if cur == stopAt then break end\n\
             cur = cur.Parent\n\
           end\n\
           return true\n\
         end\n\
         local function isClippedDescendant(obj, stopAt)\n\
           local cur = obj.Parent\n\
           while cur and cur ~= stopAt and cur ~= game do\n\
             if cur:IsA(\"ScrollingFrame\") or (cur:IsA(\"GuiObject\") and cur.ClipsDescendants) then\n\
               return true\n\
             end\n\
             cur = cur.Parent\n\
           end\n\
           return false\n\
         end\n\
         local function hasResponsiveConstraint(obj, sg)\n\
           if obj:FindFirstChildOfClass(\"UIAspectRatioConstraint\")\n\
             or obj:FindFirstChildOfClass(\"UISizeConstraint\")\n\
             or obj:FindFirstChildOfClass(\"UIScale\") then\n\
             return true\n\
           end\n\
           if sg and sg:FindFirstChildOfClass(\"UIScale\") then return true end\n\
           local p = obj.Parent\n\
           if p and (p:FindFirstChildOfClass(\"UIListLayout\")\n\
             or p:FindFirstChildOfClass(\"UIGridLayout\")\n\
             or p:FindFirstChildOfClass(\"UITableLayout\")\n\
             or p:FindFirstChildOfClass(\"UIPageLayout\")) then\n\
             return true\n\
           end\n\
           return false\n\
         end\n\
         local issues = {{}}\n\
         local function pushIssue(sev, kind, path, otherPath, detail)\n\
           if #issues >= MAX_ISSUES then return end\n\
           table.insert(issues, {{ severity = sev, kind = kind, path = path, other_path = otherPath, detail = detail }})\n\
         end\n\
         if _targetNotFound then\n\
           pushIssue(\"warn\", \"target_not_found\", \"PlayerGui\", nil, _targetNotFound)\n\
         end\n\
         local screenGuis = {{}}\n\
         local seenSg = {{}}\n\
         local function addSg(sg)\n\
           if sg and sg:IsA(\"ScreenGui\") and sg.Enabled and not seenSg[sg] then\n\
             seenSg[sg] = true\n\
             table.insert(screenGuis, sg)\n\
           end\n\
         end\n\
         for _, r in ipairs(_roots) do\n\
           if r:IsA(\"ScreenGui\") then\n\
             addSg(r)\n\
           elseif r:IsA(\"GuiObject\") then\n\
             local anc = r:FindFirstAncestorOfClass(\"ScreenGui\")\n\
             if anc then addSg(anc) else table.insert(screenGuis, r) end\n\
           else\n\
             for _, d in ipairs(r:GetDescendants()) do\n\
               if d:IsA(\"ScreenGui\") then addSg(d) end\n\
             end\n\
           end\n\
         end\n\
         local elemsScanned = 0\n\
         local nonZeroElems = 0\n\
         for _, sg in ipairs(screenGuis) do\n\
           local ignoreInset = sg:IsA(\"ScreenGui\") and sg.IgnoreGuiInset or false\n\
           local minX, maxX = 0, vp.X\n\
           local minY = ignoreInset and -insetTop.Y or 0\n\
           local maxY = ignoreInset and (vp.Y - insetTop.Y) or (vp.Y - insetTop.Y - insetBot.Y)\n\
           local interactives = {{}}\n\
           local list = sg:GetDescendants()\n\
           if sg:IsA(\"GuiObject\") then table.insert(list, 1, sg) end\n\
           for _, obj in ipairs(list) do\n\
             if obj:IsA(\"GuiObject\") and isVisibleChain(obj, sg) then\n\
               elemsScanned += 1\n\
               local pos = obj.AbsolutePosition\n\
               local sz = obj.AbsoluteSize\n\
               local hasSize = (sz.X > 1 and sz.Y > 1)\n\
               if hasSize then nonZeroElems += 1 end\n\
               local pStr = relPath(obj)\n\
               if hasSize and not isClippedDescendant(obj, sg) then\n\
                 local x1, y1, x2, y2 = pos.X, pos.Y, pos.X + sz.X, pos.Y + sz.Y\n\
                 if x1 < minX - 2 or y1 < minY - 2 or x2 > maxX + 2 or y2 > maxY + 2 then\n\
                   pushIssue(\"error\", \"offscreen\", pStr, nil,\n\
                     string.format(\"Rect(%.0f,%.0f..%.0f,%.0f) fuera de viewport %.0fx%.0f\", x1, y1, x2, y2, vp.X, vp.Y))\n\
                 end\n\
               end\n\
               if hasSize and (obj:IsA(\"TextLabel\") or obj:IsA(\"TextButton\") or obj:IsA(\"TextBox\")) then\n\
                 if obj.Text ~= \"\" and not obj.TextScaled and not obj.TextFits then\n\
                   pushIssue(\"warn\", \"text_clipped\", pStr, nil,\n\
                     string.format(\"TextFits=false (TextScaled=false, %.0fx%.0f px)\", sz.X, sz.Y))\n\
                 end\n\
               end\n\
               if obj:IsA(\"GuiButton\") or obj:IsA(\"TextBox\") then\n\
                 if hasSize then\n\
                   if sz.X < MIN_TAP or sz.Y < MIN_TAP then\n\
                     pushIssue(\"warn\", \"small_tap_target\", pStr, nil,\n\
                       string.format(\"Botón pequeño %.0fx%.0f px (< %dpx móvil)\", sz.X, sz.Y, MIN_TAP))\n\
                   end\n\
                   if obj:IsA(\"GuiButton\") and not obj.Selectable then\n\
                     pushIssue(\"warn\", \"gamepad_not_selectable\", pStr, nil,\n\
                       \"Botón no navegable en consola/Gamepad (Selectable=false)\")\n\
                   end\n\
                   if ignoreInset and insetTop.Y > 0 and not isClippedDescendant(obj, sg) and pos.Y < insetTop.Y then\n\
                     pushIssue(\"warn\", \"top_bar_safe_zone\", pStr, nil,\n\
                       string.format(\"Interactivo en TopBar/safe-zone (Y=%.0f < inset %.0f con IgnoreGuiInset=true)\", pos.Y, insetTop.Y))\n\
                   end\n\
                   if not isClippedDescendant(obj, sg) then\n\
                     table.insert(interactives, {{ inst = obj, path = pStr, x1 = pos.X, y1 = pos.Y, x2 = pos.X + sz.X, y2 = pos.Y + sz.Y, w = sz.X, h = sz.Y }})\n\
                   end\n\
                 end\n\
               end\n\
               local s = obj.Size\n\
               if (s.X.Offset ~= 0 or s.Y.Offset ~= 0) and (s.X.Scale == 0 or s.Y.Scale == 0)\n\
                 and not hasResponsiveConstraint(obj, sg) and (not hasSize or sz.X >= 24 or sz.Y >= 24) then\n\
                 pushIssue(\"warn\", \"missing_aspect_or_scale\", pStr, nil,\n\
                   string.format(\"Size Offset fijo (%d,%d) sin UIAspectRatioConstraint/UIScale/Layout\", s.X.Offset, s.Y.Offset))\n\
               end\n\
             end\n\
           end\n\
           for i = 1, #interactives do\n\
             local a = interactives[i]\n\
             for j = i + 1, #interactives do\n\
               local b = interactives[j]\n\
               if not a.inst:IsDescendantOf(b.inst) and not b.inst:IsDescendantOf(a.inst) then\n\
                 local ox = math.min(a.x2, b.x2) - math.max(a.x1, b.x1)\n\
                 local oy = math.min(a.y2, b.y2) - math.max(a.y1, b.y1)\n\
                 if ox > 2 and oy > 2 then\n\
                   local minArea = math.min(a.w * a.h, b.w * b.h)\n\
                   local pct = minArea > 0 and (ox * oy / minArea * 100) or 0\n\
                   if pct >= 8 then\n\
                     pushIssue(pct >= 25 and \"error\" or \"warn\", \"overlap\", a.path, b.path,\n\
                       string.format(\"Solape %.0f%% (%.0fx%.0f px) con %s\", pct, ox, oy, b.path))\n\
                   end\n\
                 end\n\
               end\n\
             end\n\
           end\n\
         end\n\
         if elemsScanned > 0 and nonZeroElems == 0 then\n\
           pushIssue(\"warn\", \"zero_size_in_edit\", \"StarterGui\", nil,\n\
             \"AbsoluteSize=(0,0) en modo Edit: abre el ScreenGui en el viewport de Studio o audita en Client durante Play.\")\n\
         end\n\
         return HttpService:JSONEncode({{\n\
           viewport = {{ vp.X, vp.Y }},\n\
           gui_inset = {{ insetTop.Y, insetBot.Y }},\n\
           screen_guis_scanned = #screenGuis,\n\
           elements_scanned = elemsScanned,\n\
           issues = issues,\n\
         }})"
    ))
}

pub fn parse_ui_audit_output(raw: &str, datamodel: &str) -> Result<RobloxUiAuditReport, String> {
    let slice = extract_json_slice(raw, false).unwrap_or(raw.trim());
    let doc: Value = serde_json::from_str(slice)
        .map_err(|e| format!("JSON inválido en ui_audit: {e}"))?;
    let vp_arr = doc.get("viewport").and_then(Value::as_array);
    let viewport = [
        vp_arr.and_then(|a| a.first()).and_then(Value::as_f64).unwrap_or(0.0),
        vp_arr.and_then(|a| a.get(1)).and_then(Value::as_f64).unwrap_or(0.0),
    ];
    let inset_arr = doc.get("gui_inset").and_then(Value::as_array);
    let gui_inset = [
        inset_arr.and_then(|a| a.first()).and_then(Value::as_f64).unwrap_or(0.0),
        inset_arr.and_then(|a| a.get(1)).and_then(Value::as_f64).unwrap_or(0.0),
    ];
    let screen_guis_scanned = doc
        .get("screen_guis_scanned")
        .and_then(Value::as_u64)
        .unwrap_or(0) as u32;
    let elements_scanned = doc
        .get("elements_scanned")
        .and_then(Value::as_u64)
        .unwrap_or(0) as u32;
    let mut issues = Vec::new();
    if let Some(arr) = doc.get("issues").and_then(Value::as_array) {
        for item in arr {
            issues.push(RobloxUiAuditIssue {
                severity: item
                    .get("severity")
                    .and_then(Value::as_str)
                    .unwrap_or("warn")
                    .to_string(),
                kind: item
                    .get("kind")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown")
                    .to_string(),
                path: item
                    .get("path")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                other_path: item
                    .get("other_path")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                detail: item
                    .get("detail")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
            });
        }
    }
    Ok(RobloxUiAuditReport {
        datamodel: datamodel.to_string(),
        viewport,
        gui_inset,
        screen_guis_scanned,
        elements_scanned,
        issues,
    })
}

pub fn format_ui_audit_report(rep: &RobloxUiAuditReport) -> String {
    let errors = rep.issues.iter().filter(|i| i.severity == "error").count();
    let warns = rep.issues.len().saturating_sub(errors);
    let mut out = format!(
        "# Roblox UI Layout / Overlap Audit ($0 · DataModel={})\n\
         Viewport: {:.0}x{:.0} (GuiInset top={:.0}, bot={:.0}) · {} ScreenGui(s) · {} GuiObjects · {} error(s), {} warning(s)\n",
        rep.datamodel,
        rep.viewport[0],
        rep.viewport[1],
        rep.gui_inset[0],
        rep.gui_inset[1],
        rep.screen_guis_scanned,
        rep.elements_scanned,
        errors,
        warns
    );
    if rep.issues.is_empty() {
        out.push_str("- OK: sin botones solapados, elementos fuera de pantalla, texto cortado ni offset fijo riesgoso.\n");
    } else {
        for issue in &rep.issues {
            out.push_str(&format!(
                "- [{}][{}] `game.{}` — {}\n",
                issue.severity.to_uppercase(),
                issue.kind,
                issue.path.strip_prefix("game.").unwrap_or(&issue.path),
                issue.detail
            ));
        }
    }
    out
}

/// Ejecuta UI Layout / Overlap Audit contra Roblox Studio en vivo (`$0`).
pub fn run_live_ui_audit(
    studio_id: Option<&str>,
    datamodel_type: Option<&str>,
    target_path: Option<&str>,
    min_tap_px: u32,
) -> Result<RobloxUiAuditReport, String> {
    let (sid, dm) = resolve_studio_and_datamodel(studio_id, datamodel_type)?;
    let code = build_ui_audit_luau(target_path, min_tap_px)?;
    let raw = execute_live_luau(&sid, &dm, &code)?;
    parse_ui_audit_output(&raw, &dm)
}

// ---------------------------------------------------------------------------
// 2. Perf / Memory Check ($0 — Stats + LuaHeap + Heartbeat + @rbx/LibMP)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RobloxPerfReport {
    pub datamodel: String,
    pub sample_secs: f64,
    pub total_mb_start: f64,
    pub total_mb_end: f64,
    pub delta_total_mb: f64,
    pub lua_heap_mb_start: Option<f64>,
    pub lua_heap_mb_end: Option<f64>,
    pub delta_lua_heap_mb: Option<f64>,
    pub libmp_used: bool,
    pub libmp_luau_heap_mb: Option<f64>,
    pub instances_start: u64,
    pub instances_end: u64,
    pub delta_instances: i64,
    pub frames: u64,
    pub avg_ms: f64,
    pub p95_ms: f64,
    pub max_ms: f64,
    pub spikes_33ms: u64,
    pub spikes_50ms: u64,
    pub warnings: Vec<String>,
}

pub fn build_perf_memory_check_luau(sample_secs: f32) -> String {
    let secs = sample_secs.clamp(0.5, 4.0);
    format!(
        "local Stats = game:GetService(\"Stats\")\n\
         local RunService = game:GetService(\"RunService\")\n\
         local HttpService = game:GetService(\"HttpService\")\n\
         local SAMPLE_SECS = {secs:.2}\n\
         local function readLuaHeap()\n\
           if not Stats.MemoryTrackingEnabled then return nil end\n\
           local ok, mb = pcall(function() return Stats:GetMemoryUsageMbForTag(Enum.DeveloperMemoryTag.LuaHeap) end)\n\
           return ok and mb or nil\n\
         end\n\
         local libmpUsed = false\n\
         local libmpHeapMb = nil\n\
         local okMp, LibMP = pcall(function() return require(\"@rbx/LibMP\") end)\n\
         if okMp and LibMP and LibMP.Control and LibMP.Session then\n\
           pcall(function()\n\
             if LibMP.Control.SetMemTargetMB then LibMP.Control:SetMemTargetMB(16) end\n\
             LibMP.Control:EnableProfiler(true)\n\
             LibMP.Control:EnableCapture(true)\n\
             libmpUsed = true\n\
           end)\n\
         end\n\
         local totalStart = Stats:GetTotalMemoryUsageMb()\n\
         local luaStart = readLuaHeap()\n\
         local instStart = Stats.InstanceCount\n\
         local dts = {{}}\n\
         local spikes33, spikes50 = 0, 0\n\
         local conn = RunService.Heartbeat:Connect(function(dt)\n\
           local ms = dt * 1000\n\
           table.insert(dts, ms)\n\
           if ms > 33.33 then spikes33 += 1 end\n\
           if ms > 50.0 then spikes50 += 1 end\n\
         end)\n\
         task.wait(SAMPLE_SECS)\n\
         conn:Disconnect()\n\
         local totalEnd = Stats:GetTotalMemoryUsageMb()\n\
         local luaEnd = readLuaHeap()\n\
         local instEnd = Stats.InstanceCount\n\
         if libmpUsed then\n\
           local sess = nil\n\
           pcall(function()\n\
             sess = LibMP.Session.OpenFromLiveData()\n\
             if sess then\n\
               local cid = sess:FindCounterId(\"**/Luau/heap\")\n\
               if cid then\n\
                 local s = sess:FetchLastCounterSample(cid)\n\
                 if s and s.Value then libmpHeapMb = s.Value / (1024 * 1024) end\n\
               end\n\
             end\n\
           end)\n\
           pcall(function() if sess then sess:Dispose() end end)\n\
           pcall(function() LibMP.Control:EnableCapture(false) end)\n\
         end\n\
         table.sort(dts)\n\
         local n = #dts\n\
         local sum, p95, maxMs = 0, 0, 0\n\
         for _, v in ipairs(dts) do sum += v end\n\
         if n > 0 then\n\
           p95 = dts[math.max(1, math.ceil(n * 0.95))]\n\
           maxMs = dts[n]\n\
         end\n\
         local avgMs = n > 0 and (sum / n) or 0\n\
         local dTotal = totalEnd - totalStart\n\
         local dLua = (luaStart and luaEnd) and (luaEnd - luaStart) or nil\n\
         local dInst = instEnd - instStart\n\
         local warnings = {{}}\n\
         if maxMs > 50 then table.insert(warnings, string.format(\"HIGH_LAG_SPIKE: max_ms=%.1f (>50ms)\", maxMs)) end\n\
         if p95 > 33.33 then table.insert(warnings, string.format(\"FPS_DIP: p95_ms=%.1f (<30 FPS)\", p95)) end\n\
         if dLua and dLua > 4.0 then table.insert(warnings, string.format(\"LUA_HEAP_GROWTH: +%.2f MB en %.1fs\", dLua, SAMPLE_SECS)) end\n\
         if dInst > 250 then table.insert(warnings, string.format(\"INSTANCE_LEAK_RISK: +%d instancias en %.1fs\", dInst, SAMPLE_SECS)) end\n\
         return HttpService:JSONEncode({{\n\
           sample_secs = SAMPLE_SECS,\n\
           total_mb_start = totalStart,\n\
           total_mb_end = totalEnd,\n\
           delta_total_mb = dTotal,\n\
           lua_heap_mb_start = luaStart,\n\
           lua_heap_mb_end = luaEnd,\n\
           delta_lua_heap_mb = dLua,\n\
           libmp_used = libmpUsed,\n\
           libmp_luau_heap_mb = libmpHeapMb,\n\
           instances_start = instStart,\n\
           instances_end = instEnd,\n\
           delta_instances = dInst,\n\
           frames = n,\n\
           avg_ms = avgMs,\n\
           p95_ms = p95,\n\
           max_ms = maxMs,\n\
           spikes_33ms = spikes33,\n\
           spikes_50ms = spikes50,\n\
           warnings = warnings,\n\
         }})"
    )
}

pub fn parse_perf_output(raw: &str, datamodel: &str) -> Result<RobloxPerfReport, String> {
    let slice = extract_json_slice(raw, false).unwrap_or(raw.trim());
    let doc: Value = serde_json::from_str(slice)
        .map_err(|e| format!("JSON inválido en perf_check: {e}"))?;
    let f = |k: &str| doc.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    let f_opt = |k: &str| doc.get(k).and_then(Value::as_f64);
    let u = |k: &str| doc.get(k).and_then(Value::as_u64).unwrap_or(0);
    let warnings = doc
        .get("warnings")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
        .unwrap_or_default();
    Ok(RobloxPerfReport {
        datamodel: datamodel.to_string(),
        sample_secs: f("sample_secs"),
        total_mb_start: f("total_mb_start"),
        total_mb_end: f("total_mb_end"),
        delta_total_mb: f("delta_total_mb"),
        lua_heap_mb_start: f_opt("lua_heap_mb_start"),
        lua_heap_mb_end: f_opt("lua_heap_mb_end"),
        delta_lua_heap_mb: f_opt("delta_lua_heap_mb"),
        libmp_used: doc.get("libmp_used").and_then(Value::as_bool).unwrap_or(false),
        libmp_luau_heap_mb: f_opt("libmp_luau_heap_mb"),
        instances_start: u("instances_start"),
        instances_end: u("instances_end"),
        delta_instances: doc.get("delta_instances").and_then(Value::as_i64).unwrap_or(0),
        frames: u("frames"),
        avg_ms: f("avg_ms"),
        p95_ms: f("p95_ms"),
        max_ms: f("max_ms"),
        spikes_33ms: u("spikes_33ms"),
        spikes_50ms: u("spikes_50ms"),
        warnings,
    })
}

pub fn format_perf_report(rep: &RobloxPerfReport) -> String {
    let lua_str = match (rep.lua_heap_mb_start, rep.lua_heap_mb_end, rep.delta_lua_heap_mb) {
        (Some(a), Some(b), Some(d)) => format!("{a:.2} -> {b:.2} MB ({d:+.2} MB)"),
        _ => "n/a (MemoryTrackingEnabled=false)".to_string(),
    };
    let mp_str = if rep.libmp_used {
        match rep.libmp_luau_heap_mb {
            Some(mb) => format!("activo (**/Luau/heap={mb:.2} MB)"),
            None => "activo".to_string(),
        }
    } else {
        "fallback nativo Stats+Heartbeat".to_string()
    };
    let mut out = format!(
        "# Roblox Perf / Memory Check ($0 · DataModel={} · {:.1}s)\n\
         - Total RAM: {:.1} -> {:.1} MB ({:+.2} MB)\n\
         - LuaHeap: {lua_str}\n\
         - Instances: {} -> {} ({:+})\n\
         - Heartbeat ({} frames): avg={:.1}ms · p95={:.1}ms · max={:.1}ms · spikes>33ms={} · spikes>50ms={}\n\
         - @rbx/LibMP: {mp_str}\n",
        rep.datamodel,
        rep.sample_secs,
        rep.total_mb_start,
        rep.total_mb_end,
        rep.delta_total_mb,
        rep.instances_start,
        rep.instances_end,
        rep.delta_instances,
        rep.frames,
        rep.avg_ms,
        rep.p95_ms,
        rep.max_ms,
        rep.spikes_33ms,
        rep.spikes_50ms,
    );
    if rep.warnings.is_empty() {
        out.push_str("- Estado: OK (sin picos >50ms, sin fuga rápida de LuaHeap ni explosión de instancias).\n");
    } else {
        for w in &rep.warnings {
            out.push_str(&format!("- [WARN] {w}\n"));
        }
    }
    out
}

/// Ejecuta Perf / Memory Check contra Roblox Studio en vivo (`Client`, `Server` o `Edit`, `$0`).
pub fn run_live_perf_check(
    studio_id: Option<&str>,
    datamodel_type: Option<&str>,
    sample_secs: f32,
) -> Result<RobloxPerfReport, String> {
    let (sid, dm) = resolve_studio_and_datamodel(studio_id, datamodel_type)?;
    let secs = sample_secs.clamp(0.5, 4.0);
    let code = build_perf_memory_check_luau(secs);
    let timeout = Duration::from_secs((secs.ceil() as u64) + 10);
    let raw = execute_live_luau_timeout(&sid, &dm, &code, timeout)?;
    parse_perf_output(&raw, &dm)
}

// ---------------------------------------------------------------------------
// 3. Test Variables / Watchlist in Explorer ($0 — live Edit / Client / Server)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum WatchKind {
    Attribute(String),
    ValueBase,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WatchItem {
    pub path: String,
    pub kind: WatchKind,
    pub datamodel: String,
    pub last_value: Option<String>,
    pub value_type: Option<String>,
    pub error: Option<String>,
}

impl WatchItem {
    pub fn short_label(&self) -> String {
        let leaf = self.path.rsplit('.').next().unwrap_or(&self.path);
        match &self.kind {
            WatchKind::Attribute(k) => format!("{leaf}.@{k}"),
            WatchKind::ValueBase => format!("{leaf}.Value"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WatchReadResult {
    pub ok: bool,
    pub value: Option<String>,
    pub value_type: Option<String>,
    pub error: Option<String>,
}

fn path_to_luau_seg_array(path: &str) -> Result<String, String> {
    let clean = path.trim().strip_prefix("game.").unwrap_or(path.trim());
    let segs: Vec<String> = clean
        .split('.')
        .filter(|s| !s.is_empty())
        .map(escape_luau_string)
        .collect();
    if segs.is_empty() {
        return Err("Ruta de instancia vacía.".into());
    }
    Ok(format!("{{{}}}", segs.join(",")))
}

pub fn build_watchlist_read_luau(items: &[(String, WatchKind)]) -> Result<String, String> {
    if items.is_empty() {
        return Ok("return \"[]\"".into());
    }
    let mut specs = Vec::with_capacity(items.len());
    for (path, kind) in items {
        let segs = path_to_luau_seg_array(path)?;
        let entry = match kind {
            WatchKind::Attribute(k) => {
                let clean = k.trim();
                if clean.is_empty() || clean.len() > 100 {
                    return Err("Nombre de atributo vacío o demasiado largo.".into());
                }
                format!("{{ segs = {segs}, kind = \"attr\", key = {} }}", escape_luau_string(clean))
            }
            WatchKind::ValueBase => format!("{{ segs = {segs}, kind = \"value\" }}"),
        };
        specs.push(entry);
    }
    Ok(format!(
        "local HttpService = game:GetService(\"HttpService\")\n\
         local function resolvePath(segs)\n\
           local okSvc, inst = pcall(function() return game:GetService(segs[1]) end)\n\
           if not okSvc or not inst then inst = game:FindFirstChild(segs[1]) end\n\
           if not inst then return nil, \"Not found: \" .. tostring(segs[1]) end\n\
           for i = 2, #segs do\n\
             inst = inst:FindFirstChild(segs[i])\n\
             if not inst then return nil, \"Missing: \" .. tostring(segs[i]) end\n\
           end\n\
           return inst, nil\n\
         end\n\
         local specs = {{\n  {}\n}}\n\
         local out = {{}}\n\
         for _, sp in ipairs(specs) do\n\
           local inst, err = resolvePath(sp.segs)\n\
           if not inst then\n\
             table.insert(out, {{ ok = false, err = err }})\n\
           elseif sp.kind == \"attr\" then\n\
             local v = inst:GetAttribute(sp.key)\n\
             table.insert(out, {{ ok = true, val = v == nil and \"nil\" or tostring(v), typ = typeof(v) }})\n\
           else\n\
             local okV, v = pcall(function() return inst.Value end)\n\
             if okV then\n\
               table.insert(out, {{ ok = true, val = tostring(v), typ = typeof(v) }})\n\
             else\n\
               table.insert(out, {{ ok = false, err = \"No es ValueBase / sin .Value\" }})\n\
             end\n\
           end\n\
         end\n\
         return HttpService:JSONEncode(out)",
        specs.join(",\n  ")
    ))
}

pub fn parse_watchlist_read_output(raw: &str) -> Result<Vec<WatchReadResult>, String> {
    let Some(slice) = extract_json_slice(raw, true) else {
        return Err("Respuesta inesperada del Watchlist en Studio.".into());
    };
    let arr: Vec<Value> = serde_json::from_str(slice)
        .map_err(|e| format!("JSON inválido en Watchlist: {e}"))?;
    Ok(arr
        .into_iter()
        .map(|item| WatchReadResult {
            ok: item.get("ok").and_then(Value::as_bool).unwrap_or(false),
            value: item.get("val").and_then(Value::as_str).map(str::to_string),
            value_type: item.get("typ").and_then(Value::as_str).map(str::to_string),
            error: item.get("err").and_then(Value::as_str).map(str::to_string),
        })
        .collect())
}

pub fn build_watchlist_write_luau(
    path: &str,
    kind: &WatchKind,
    value_raw: &str,
    datamodel_type: &str,
) -> Result<String, String> {
    let resolve = build_resolve_instance_luau(path)?;
    let trimmed = value_raw.trim();
    let (write_body, read_back) = match kind {
        WatchKind::Attribute(key) => {
            let clean_key = key.trim();
            if clean_key.is_empty() || clean_key.len() > 100 {
                return Err("Nombre de atributo vacío o demasiado largo.".into());
            }
            let key_lit = escape_luau_string(clean_key);
            let expr = if trimmed.eq_ignore_ascii_case("nil") {
                "nil".to_string()
            } else {
                luau_scalar_literal(&parse_luau_scalar(trimmed))
            };
            (
                format!("{resolve}inst:SetAttribute({key_lit}, {expr})"),
                format!(
                    "local _v = inst:GetAttribute({key_lit})\n\
                     return game:GetService(\"HttpService\"):JSONEncode({{ ok = true, val = _v == nil and \"nil\" or tostring(_v), typ = typeof(_v) }})"
                ),
            )
        }
        WatchKind::ValueBase => {
            let str_lit = escape_luau_string(trimmed);
            let scalar = parse_luau_scalar(trimmed);
            let num_opt = match &scalar {
                LuauScalarValue::Number(n) => format!("{n}"),
                _ => "nil".to_string(),
            };
            let bool_opt = match &scalar {
                LuauScalarValue::Bool(b) => {
                    if *b { "true" } else { "false" }
                }
                _ => "nil",
            };
            (
                format!(
                    "{resolve}local _t = typeof(inst.Value)\n\
                     if _t == \"boolean\" then\n\
                       local _b = {bool_opt}\n\
                       if _b == nil then error(\"Value booleano requiere true/false\") end\n\
                       inst.Value = _b\n\
                     elseif _t == \"number\" then\n\
                       local _n = {num_opt}\n\
                       if _n == nil then error(\"Value numérico requiere un número válido\") end\n\
                       inst.Value = _n\n\
                     elseif _t == \"string\" then\n\
                       inst.Value = {str_lit}\n\
                     else\n\
                       error(\"Tipo de Value no soportado: \" .. _t)\n\
                     end"
                ),
                "local _v = inst.Value\n\
                 return game:GetService(\"HttpService\"):JSONEncode({ ok = true, val = tostring(_v), typ = typeof(_v) })"
                    .to_string(),
            )
        }
    };

    if datamodel_type.eq_ignore_ascii_case("Edit") {
        let lbl = escape_luau_string("Watchlist Edit");
        Ok(format!(
            "local _chs = game:GetService(\"ChangeHistoryService\")\n\
             local _rec = nil\n\
             pcall(function() _rec = _chs:TryBeginRecording(\"CockpitWatchEdit\", {lbl}) end)\n\
             local _ok, _res = pcall(function()\n{write_body}\n{read_back}\nend)\n\
             if _rec then pcall(function() _chs:FinishRecording(_rec, _ok and Enum.FinishRecordingOperation.Commit or Enum.FinishRecordingOperation.Cancel) end) end\n\
             if not _ok then error(_res) end\n\
             return _res"
        ))
    } else {
        Ok(format!("{write_body}\n{read_back}"))
    }
}

pub fn refresh_watchlist_batch(
    studio_id: &str,
    datamodel_type: &str,
    items: &[(String, WatchKind)],
) -> Result<Vec<WatchReadResult>, String> {
    if items.is_empty() {
        return Ok(Vec::new());
    }
    let code = build_watchlist_read_luau(items)?;
    let raw = execute_live_luau(studio_id, datamodel_type, &code)?;
    parse_watchlist_read_output(&raw)
}

pub fn write_watchlist_item(
    studio_id: &str,
    datamodel_type: &str,
    path: &str,
    kind: &WatchKind,
    value_raw: &str,
) -> Result<WatchReadResult, String> {
    let code = build_watchlist_write_luau(path, kind, value_raw, datamodel_type)?;
    let raw = execute_live_luau(studio_id, datamodel_type, &code)?;
    let slice = extract_json_slice(&raw, false).unwrap_or(raw.trim());
    let doc: Value = serde_json::from_str(slice)
        .map_err(|e| format!("JSON inválido al escribir Watchlist: {e}"))?;
    Ok(WatchReadResult {
        ok: doc.get("ok").and_then(Value::as_bool).unwrap_or(true),
        value: doc.get("val").and_then(Value::as_str).map(str::to_string),
        value_type: doc.get("typ").and_then(Value::as_str).map(str::to_string),
        error: doc.get("err").and_then(Value::as_str).map(str::to_string),
    })
}

pub fn format_watchlist_prompt_snippet(items: &[WatchItem]) -> String {
    if items.is_empty() {
        return String::new();
    }
    let mut lines = vec!["[Studio Watchlist ($0):]".to_string()];
    for item in items {
        let clean = item.path.strip_prefix("game.").unwrap_or(&item.path);
        let field = match &item.kind {
            WatchKind::Attribute(k) => format!("@{k}"),
            WatchKind::ValueBase => ".Value".to_string(),
        };
        let state = if let Some(err) = item.error.as_deref() {
            format!("ERR({err})")
        } else {
            item.last_value.as_deref().unwrap_or("?").to_string()
        };
        lines.push(format!("  [{}] game.{clean} {field} = {state}", item.datamodel));
    }
    lines.join("\n")
}

/// Captura BaseParts en vivo desde Roblox Studio (`$0`) para `view_scene`.
pub fn run_live_scene_snapshot(
    studio_id: Option<&str>,
    datamodel: Option<&str>,
    target_path: Option<&str>,
    max_parts: usize,
) -> Result<Vec<crate::roblox_loop::LayoutPart>, String> {
    let (sid, dm) = resolve_studio_and_datamodel(studio_id, datamodel)?;
    let code = crate::roblox_loop::build_scene_snapshot_luau(target_path, max_parts);
    let raw = execute_live_luau_timeout(&sid, &dm, &code, Duration::from_secs(12))?;
    let json_slice = extract_json_slice(&raw, true)
        .ok_or_else(|| format!("Studio no devolvió JSON de escena: {}", raw.trim()))?;
    serde_json::from_str::<Vec<crate::roblox_loop::LayoutPart>>(json_slice)
        .map_err(|e| format!("JSON inválido en scene_snapshot: {e}"))
}

/// Extrae tokens de estilo UI en vivo desde `StarterGui`/`PlayerGui` en Roblox Studio (`$0`).
pub fn run_live_ui_style(
    studio_id: Option<&str>,
    datamodel: Option<&str>,
    target_path: Option<&str>,
) -> Result<Value, String> {
    let (sid, dm) = resolve_studio_and_datamodel(studio_id, datamodel)?;
    let code = crate::roblox_loop::build_ui_style_extractor_luau(target_path);
    let raw = execute_live_luau_timeout(&sid, &dm, &code, Duration::from_secs(10))?;
    let json_slice = extract_json_slice(&raw, false)
        .ok_or_else(|| format!("Studio no devolvió JSON de estilo UI: {}", raw.trim()))?;
    serde_json::from_str::<Value>(json_slice)
        .map_err(|e| format!("JSON inválido en ui_style: {e}"))
}

/// Captura la geometría de `StarterGui` en vivo (incluso en modo `Edit` sin lanzar Play) para `view_gui`.
pub fn run_live_gui_snapshot(
    studio_id: Option<&str>,
    datamodel: Option<&str>,
    target_path: Option<&str>,
    viewport_w: u32,
    viewport_h: u32,
) -> Result<Vec<crate::roblox_loop::GuiRectNode>, String> {
    let (sid, dm) = resolve_studio_and_datamodel(studio_id, datamodel)?;
    let code = crate::roblox_loop::build_gui_snapshot_luau(target_path, viewport_w, viewport_h);
    let raw = execute_live_luau_timeout(&sid, &dm, &code, Duration::from_secs(12))?;
    let json_slice = extract_json_slice(&raw, true)
        .ok_or_else(|| format!("Studio no devolvió JSON de GUI: {}", raw.trim()))?;
    serde_json::from_str::<Vec<crate::roblox_loop::GuiRectNode>>(json_slice)
        .map_err(|e| format!("JSON inválido en gui_snapshot: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_and_parses_ui_audit_perf_check_and_watchlist() {
        let ui_code = build_ui_audit_luau(Some("StarterGui.MainHUD"), 44).unwrap();
        assert!(ui_code.contains("FindFirstChild(\"MainHUD\")"));
        assert!(ui_code.contains("AbsolutePosition") && ui_code.contains("AbsoluteSize"));
        assert!(ui_code.contains("UIAspectRatioConstraint") && ui_code.contains("TextFits"));
        let bare_ui = build_ui_audit_luau(Some("Pantalla"), 44).unwrap();
        assert!(bare_ui.contains("pcall(function()") && bare_ui.contains("_walkFrom(_pg") && bare_ui.contains("target_not_found"));
        let ui_json = r#"Result: {"viewport":[1280,720],"gui_inset":[58,0],"screen_guis_scanned":1,"elements_scanned":14,"issues":[{"severity":"error","kind":"overlap","path":"StarterGui.MainHUD.PlayBtn","other_path":"StarterGui.MainHUD.ShopBtn","detail":"Solape 42% (50x24 px) con StarterGui.MainHUD.ShopBtn"},{"severity":"warn","kind":"missing_aspect_or_scale","path":"StarterGui.MainHUD.Banner","detail":"Size Offset fijo (320,80) sin UIAspectRatioConstraint/UIScale/Layout"}]}"#;
        let ui_rep = parse_ui_audit_output(ui_json, "Client").unwrap();
        assert_eq!(ui_rep.datamodel, "Client");
        assert_eq!(ui_rep.issues.len(), 2);
        let ui_md = format_ui_audit_report(&ui_rep);
        assert!(ui_md.contains("[ERROR][overlap]") && ui_md.contains("game.StarterGui.MainHUD.PlayBtn"));

        let perf_code = build_perf_memory_check_luau(2.0);
        assert!(perf_code.contains("Stats:GetTotalMemoryUsageMb()"));
        assert!(perf_code.contains("Stats.InstanceCount"));
        assert!(perf_code.contains("require(\"@rbx/LibMP\")"));
        assert!(perf_code.contains("sess:Dispose()") && perf_code.contains("EnableCapture(false)"));
        let perf_json = r#"{"sample_secs":2.0,"total_mb_start":420.5,"total_mb_end":428.0,"delta_total_mb":7.5,"lua_heap_mb_start":18.0,"lua_heap_mb_end":24.5,"delta_lua_heap_mb":6.5,"libmp_used":true,"libmp_luau_heap_mb":24.4,"instances_start":1200,"instances_end":1210,"delta_instances":10,"frames":120,"avg_ms":16.6,"p95_ms":22.1,"max_ms":61.4,"spikes_33ms":2,"spikes_50ms":1,"warnings":["HIGH_LAG_SPIKE: max_ms=61.4 (>50ms)","LUA_HEAP_GROWTH: +6.50 MB en 2.0s"]}"#;
        let perf_rep = parse_perf_output(perf_json, "Client").unwrap();
        assert!(perf_rep.libmp_used);
        assert_eq!(perf_rep.warnings.len(), 2);
        let perf_md = format_perf_report(&perf_rep);
        assert!(perf_md.contains("LuaHeap: 18.00 -> 24.50 MB (+6.50 MB)") && perf_md.contains("HIGH_LAG_SPIKE"));

        let batch_items = vec![
            ("Workspace.Config".to_string(), WatchKind::Attribute("WalkSpeed".into())),
            ("ReplicatedStorage.State.Coins".to_string(), WatchKind::ValueBase),
        ];
        let read_code = build_watchlist_read_luau(&batch_items).unwrap();
        assert!(read_code.contains("GetAttribute(sp.key)") && read_code.contains("\"WalkSpeed\""));
        let parsed_read = parse_watchlist_read_output(
            r#"[{"ok":true,"val":"24","typ":"number"},{"ok":true,"val":"500","typ":"number"}]"#,
        )
        .unwrap();
        assert_eq!(parsed_read.len(), 2);
        assert_eq!(parsed_read[0].value.as_deref(), Some("24"));

        let edit_w = build_watchlist_write_luau(
            "Workspace.Config",
            &WatchKind::Attribute("WalkSpeed".into()),
            "32",
            "Edit",
        )
        .unwrap();
        assert!(edit_w.contains("ChangeHistoryService") && edit_w.contains("SetAttribute(\"WalkSpeed\", 32)"));

        let play_w = build_watchlist_write_luau(
            "ReplicatedStorage.State.Coins",
            &WatchKind::ValueBase,
            "999",
            "Server",
        )
        .unwrap();
        assert!(!play_w.contains("ChangeHistoryService") && play_w.contains("inst.Value = _n"));

        let snippet = format_watchlist_prompt_snippet(&[WatchItem {
            path: "Workspace.Config".into(),
            kind: WatchKind::Attribute("WalkSpeed".into()),
            datamodel: "Client".into(),
            last_value: Some("32".into()),
            value_type: Some("number".into()),
            error: None,
        }]);
        assert!(snippet.contains("[Client] game.Workspace.Config @WalkSpeed = 32"));
    }
}
