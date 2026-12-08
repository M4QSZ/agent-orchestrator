//! Referencia local verificada de **Blender 5.x (`bpy`)** a `$0` + snippet de introspección
//! RNA en vivo para eliminar alucinaciones de APIs deprecadas de Blender 3.x/4.x.

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct BpyDocEntry {
    pub id: &'static str,
    pub topic: &'static str,
    pub keywords: &'static [&'static str],
    pub deprecated_3x_4x: &'static str,
    pub blender_5x_api: &'static str,
    pub snippet: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct BpyDocsResult {
    pub query: String,
    pub matches: Vec<BpyDocEntry>,
    pub live_inspect_snippet: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct BpyLintIssue {
    pub line: usize,
    pub rule: &'static str,
    pub severity: &'static str,
    pub snippet: String,
    pub fix: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct BpyLintReport {
    pub passed: bool,
    pub error_count: usize,
    pub warning_count: usize,
    pub issues: Vec<BpyLintIssue>,
}

const BPY_5X_DOCS: &[BpyDocEntry] = &[
    BpyDocEntry {
        id: "principled_bsdf_5x",
        topic: "Principled BSDF sockets (Blender 4.x / 5.x)",
        keywords: &[
            "principled",
            "bsdf",
            "shader",
            "material",
            "specular",
            "emission",
            "coat",
            "subsurface",
            "transmission",
            "sheen",
            "roughness",
        ],
        deprecated_3x_4x: "inputs['Specular'], inputs['Emission'], inputs['Clearcoat'], inputs['Transmission'], inputs['Subsurface'], inputs['Sheen']",
        blender_5x_api: "inputs['Base Color'], inputs['Metallic'], inputs['Roughness'], inputs['IOR'], inputs['Alpha'], inputs['Specular IOR Level'], inputs['Coat Weight'], inputs['Coat Roughness'], inputs['Subsurface Weight'], inputs['Subsurface Scale'], inputs['Transmission Weight'], inputs['Sheen Weight'], inputs['Emission Color'], inputs['Emission Strength']",
        snippet: "mat = bpy.data.materials.new('Mat')\nmat.use_nodes = True\nbsdf = mat.node_tree.nodes.get('Principled BSDF')\nbsdf.inputs['Base Color'].default_value = (0.8, 0.2, 0.2, 1.0)\nbsdf.inputs['Roughness'].default_value = 0.35\nbsdf.inputs['Specular IOR Level'].default_value = 0.5\nbsdf.inputs['Emission Color'].default_value = (0.1, 0.8, 1.0, 1.0)\nbsdf.inputs['Emission Strength'].default_value = 2.0",
    },
    BpyDocEntry {
        id: "eevee_next_5x",
        topic: "EEVEE render engine & shadows (Blender 5.x)",
        keywords: &[
            "eevee",
            "eevee_next",
            "render",
            "engine",
            "bloom",
            "shadow",
            "ssr",
            "raytracing",
            "compositor",
            "blend_method",
        ],
        deprecated_3x_4x: "scene.render.engine = 'BLENDER_EEVEE_NEXT' (eliminado en Blender 5.0+), eevee.use_bloom, eevee.use_ssr, mat.blend_method = 'BLEND', mat.shadow_method",
        blender_5x_api: "En Blender 5.0+ el motor volvió a llamarse `scene.render.engine = 'BLENDER_EEVEE'` (o `'CYCLES'`; `'BLENDER_EEVEE_NEXT'` solo existió en 4.2–4.5). Bloom se hace con Compositor Glare (FOG_GLOW); transparencia usa mat.surface_render_method = 'DITHERED'|'BLENDED'; Raytracing via scene.eevee.use_raytracing = True",
        snippet: "scene = bpy.context.scene\nscene.render.engine = 'BLENDER_EEVEE'\nscene.eevee.taa_render_samples = 32\nscene.eevee.use_raytracing = True\n# Transparencia PBR:\nmat.surface_render_method = 'BLENDED'",
    },
    BpyDocEntry {
        id: "auto_smooth_normals_5x",
        topic: "Smooth shading & normals (Blender 4.1+ / 5.x)",
        keywords: &[
            "smooth",
            "auto_smooth",
            "normals",
            "calc_normals",
            "shade_smooth",
            "sharp",
            "weighted_normal",
        ],
        deprecated_3x_4x: "mesh.use_auto_smooth = True, mesh.auto_smooth_angle, mesh.calc_normals_split(), bpy.ops.object.shade_auto_smooth()",
        blender_5x_api: "Polígonos usan `mesh.polygons.foreach_set('use_smooth', ...)` o `bpy.ops.object.shade_smooth_by_angle(angle=math.radians(30))` / modificador Geometry Nodes 'Smooth by Angle'; normales split ya se calculan automáticamente vía `mesh.corner_normals`.",
        snippet: "import math\nbpy.context.view_layer.objects.active = obj\nobj.select_set(True)\nbpy.ops.object.shade_smooth_by_angle(angle=math.radians(35))",
    },
    BpyDocEntry {
        id: "geometry_nodes_interface_5x",
        topic: "Geometry Nodes & NodeGroup interface sockets (Blender 4.x / 5.x)",
        keywords: &[
            "geometry",
            "geonodes",
            "node_tree",
            "interface",
            "socket",
            "inputs",
            "outputs",
            "modifier",
            "realize",
        ],
        deprecated_3x_4x: "node_group.inputs.new(...), node_group.outputs.new(...)",
        blender_5x_api: "Usa `node_group.interface.new_socket(name='Geometry', in_out='INPUT'|'OUTPUT', socket_type='NodeSocketGeometry')`; para exportar instancias a GLB/Roblox añade `GeometryNodeRealizeInstances` antes del Group Output.",
        snippet: "ng = bpy.data.node_groups.new('GeoTree', 'GeometryNodeTree')\nng.interface.new_socket(name='Geometry', in_out='INPUT', socket_type='NodeSocketGeometry')\nng.interface.new_socket(name='Geometry', in_out='OUTPUT', socket_type='NodeSocketGeometry')\nin_n = ng.nodes.new('NodeGroupInput')\nout_n = ng.nodes.new('NodeGroupOutput')\nrealize = ng.nodes.new('GeometryNodeRealizeInstances')\nng.links.new(in_n.outputs[0], realize.inputs[0])\nng.links.new(realize.outputs[0], out_n.inputs[0])",
    },
    BpyDocEntry {
        id: "gltf_export_roblox_5x",
        topic: "Export GLB / glTF 2.0 compatible con Roblox Studio (Blender 5.x)",
        keywords: &[
            "gltf",
            "glb",
            "export",
            "roblox",
            "draco",
            "apply",
            "yup",
            "materials",
            "surfaceappearance",
        ],
        deprecated_3x_4x: "export_colors (renombrado/cambiado), olvidar export_apply=True o export_yup=True, activar Draco compression (Roblox no lo soporta)",
        blender_5x_api: "bpy.ops.export_scene.gltf(filepath=out, export_format='GLB', use_selection=True, export_apply=True, export_yup=True, export_materials='EXPORT', export_draco_mesh_compression_enable=False)",
        snippet: "bpy.ops.export_scene.gltf(\n    filepath=r'C:/out/asset.glb',\n    export_format='GLB',\n    use_selection=True,\n    export_apply=True,\n    export_yup=True,\n    export_materials='EXPORT',\n    export_draco_mesh_compression_enable=False,\n)",
    },
    BpyDocEntry {
        id: "bmesh_ops_bevel_boolean_5x",
        topic: "BMesh & safe modifiers (Bevel, Boolean, Mirror, Scale)",
        keywords: &[
            "bmesh",
            "bevel",
            "boolean",
            "mirror",
            "transform",
            "apply",
            "scale",
            "manifold",
            "mesh",
        ],
        deprecated_3x_4x: "bmesh.ops.bevel(..., segments=...) sin `affect='EDGES'`/`clamp_overlap=True`, olvidar `transform_apply(scale=True)` antes de bevel/UV/rig",
        blender_5x_api: "Aplica escala primero (`bpy.ops.object.transform_apply(location=False, rotation=False, scale=True)`); usa `bmesh.ops.bevel(bm, geom=edges, offset=0.02, segments=2, affect='EDGES', clamp_overlap=True)` y `solver='EXACT'` en Boolean.",
        snippet: "import bmesh\nbpy.ops.object.transform_apply(location=False, rotation=False, scale=True)\nbm = bmesh.new()\nbm.from_mesh(obj.data)\nbmesh.ops.bevel(bm, geom=list(bm.edges), offset=0.02, segments=2, affect='EDGES', clamp_overlap=True)\nbm.to_mesh(obj.data)\nbm.free()\nobj.data.update()",
    },
    BpyDocEntry {
        id: "armature_rig_bones_5x",
        topic: "Armature Bone Collections (Blender 4.x / 5.x)",
        keywords: &[
            "armature",
            "bone",
            "rig",
            "layers",
            "collections",
            "ik",
            "r15",
            "weight",
            "skin",
        ],
        deprecated_3x_4x: "armature.layers[0] = True, bone.layers[0] = True, pose_bone.bone_group",
        blender_5x_api: "Reemplazado por `armature.collections.new('Deform')` + `col.assign(bone)` y colores en `pose_bone.color.palette = 'THEME01'`.",
        snippet: "col = arm_data.collections.new('MainRig')\nfor b in arm_data.bones:\n    col.assign(b)",
    },
    BpyDocEntry {
        id: "slotted_actions_5x",
        topic: "Animation Slotted Actions & Layers (Blender 5.0+)",
        keywords: &[
            "action",
            "fcurves",
            "fcurve",
            "animation",
            "keyframe",
            "slotted",
            "channelbag",
            "layers",
            "strips",
        ],
        deprecated_3x_4x: "action.fcurves, action.fcurves.new(...), action.groups",
        blender_5x_api: "Blender 5.0+ eliminó `action.fcurves` directo. Usa `slot = action.slots.new(id_type='OBJECT', name='Obj')` y `bag = action.layers[0].strips[0].channelbag(slot, ensure=True)` -> `bag.fcurves`.",
        snippet: "action = bpy.data.actions.new('Walk')\nslot = action.slots.new(id_type='OBJECT', name=obj.name)\nlayer = action.layers.new('Base')\nstrip = layer.strips.new(type='KEYFRAME')\nbag = strip.channelbag(slot, ensure=True)\nfc = bag.fcurves.new(data_path='location', index=2)",
    },
    BpyDocEntry {
        id: "context_temp_override_5x",
        topic: "Context override en operadores bpy.ops (Blender 4.x / 5.x)",
        keywords: &[
            "context",
            "override",
            "temp_override",
            "ops",
            "poll",
            "headless",
            "area",
            "window",
        ],
        deprecated_3x_4x: "bpy.ops.object.join({'active_object': obj, 'selected_editable_objects': objs})",
        blender_5x_api: "Pasar dict directo a `bpy.ops.*` fue ELIMINADO. Usa siempre `with bpy.context.temp_override(active_object=obj, selected_editable_objects=objs): bpy.ops.object.join()`.",
        snippet: "with bpy.context.temp_override(active_object=target, selected_editable_objects=objs):\n    bpy.ops.object.join()",
    },
];

/// Busca guías y cambios breaking de Blender 5.x a `$0` + devuelve snippet de introspección RNA en vivo.
pub fn lookup_bpy_5x_docs(query: &str) -> BpyDocsResult {
    let q = query.trim();
    let q_low = q.to_ascii_lowercase();
    let terms: Vec<&str> = q_low
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .filter(|t| t.len() >= 2)
        .collect();

    let mut scored: Vec<(usize, &BpyDocEntry)> = BPY_5X_DOCS
        .iter()
        .map(|entry| {
            let mut score = 0usize;
            if terms.is_empty() {
                score = 1;
            } else {
                let hay_topic = entry.topic.to_ascii_lowercase();
                let hay_api = entry.blender_5x_api.to_ascii_lowercase();
                let hay_dep = entry.deprecated_3x_4x.to_ascii_lowercase();
                for t in &terms {
                    if entry.keywords.iter().any(|k| k.contains(t) || t.contains(k)) {
                        score += 5;
                    }
                    if hay_topic.contains(t) {
                        score += 3;
                    }
                    if hay_api.contains(t) || hay_dep.contains(t) {
                        score += 2;
                    }
                }
            }
            (score, entry)
        })
        .filter(|(s, _)| *s > 0)
        .collect();

    scored.sort_by(|a, b| b.0.cmp(&a.0));
    let matches: Vec<BpyDocEntry> = if scored.is_empty() {
        BPY_5X_DOCS.iter().take(4).cloned().collect()
    } else {
        scored.into_iter().take(4).map(|(_, e)| e.clone()).collect()
    };

    let safe_q = q.replace('\'', "\\'");
    let live_inspect_snippet = format!(
        "import bpy, json\n\
         q = '{safe_q}'.lower()\n\
         ver = '.'.join(map(str, bpy.app.version))\n\
         hits = []\n\
         for name in dir(bpy.types):\n\
             if q and q not in name.lower(): continue\n\
             cls = getattr(bpy.types, name, None)\n\
             rna = getattr(cls, 'bl_rna', None)\n\
             if rna:\n\
                 props = [p.identifier for p in list(rna.properties)[:16]]\n\
                 hits.append({{'type': name, 'props': props}})\n\
             if len(hits) >= 8: break\n\
         print(json.dumps({{'blender_version': ver, 'matches': hits}}, indent=2))"
    );

    BpyDocsResult {
        query: q.to_string(),
        matches,
        live_inspect_snippet,
    }
}

/// Validador estático pre-ejecución (`$0`) para scripts Python de Blender 5.x.
/// Bloquea APIs eliminadas de Blender 3.x/4.x antes de enviarlas a Blender.
pub fn lint_bpy_5x_script(source: &str) -> BpyLintReport {
    let mut issues = Vec::new();
    let old_bsdf_sockets = [
        ("inputs['Specular']", "inputs['Specular IOR Level']"),
        ("inputs[\"Specular\"]", "inputs[\"Specular IOR Level\"]"),
        ("inputs['Emission']", "inputs['Emission Color']"),
        ("inputs[\"Emission\"]", "inputs[\"Emission Color\"]"),
        ("inputs['Clearcoat']", "inputs['Coat Weight']"),
        ("inputs[\"Clearcoat\"]", "inputs[\"Coat Weight\"]"),
        ("inputs['Clearcoat Roughness']", "inputs['Coat Roughness']"),
        ("inputs[\"Clearcoat Roughness\"]", "inputs[\"Coat Roughness\"]"),
        ("inputs['Subsurface']", "inputs['Subsurface Weight']"),
        ("inputs[\"Subsurface\"]", "inputs[\"Subsurface Weight\"]"),
        ("inputs['Subsurface Color']", "inputs['Base Color'] + Subsurface Radius/Scale"),
        ("inputs[\"Subsurface Color\"]", "inputs[\"Base Color\"] + Subsurface Radius/Scale"),
        ("inputs['Transmission']", "inputs['Transmission Weight']"),
        ("inputs[\"Transmission\"]", "inputs[\"Transmission Weight\"]"),
        ("inputs['Sheen']", "inputs['Sheen Weight']"),
        ("inputs[\"Sheen\"]", "inputs[\"Sheen Weight\"]"),
    ];

    for (idx, raw_line) in source.lines().enumerate() {
        let line_no = idx + 1;
        let code = raw_line.split('#').next().unwrap_or("").trim();
        if code.is_empty() {
            continue;
        }
        let snippet: String = code.chars().take(120).collect();

        if code.contains(".fcurves") && !code.contains("channelbag") {
            let looks_like_action = code.contains("action.fcurves")
                || code.contains(".action.fcurves")
                || code.contains("actions[");
            if looks_like_action {
                issues.push(BpyLintIssue {
                    line: line_no,
                    rule: "BPY5_SLOTTED_ACTIONS",
                    severity: "ERROR",
                    snippet: snippet.clone(),
                    fix: "Blender 5.x eliminó `action.fcurves`; usa `action.layers[0].strips[0].channelbag(slot, ensure=True).fcurves`.",
                });
            }
        }

        for (bad, good) in old_bsdf_sockets {
            if code.contains(bad) {
                issues.push(BpyLintIssue {
                    line: line_no,
                    rule: "BPY5_PRINCIPLED_SOCKET",
                    severity: "ERROR",
                    snippet: snippet.clone(),
                    fix: match good {
                        "inputs['Specular IOR Level']" | "inputs[\"Specular IOR Level\"]" => {
                            "Reemplaza `inputs['Specular']` por `inputs['Specular IOR Level']`."
                        }
                        "inputs['Emission Color']" | "inputs[\"Emission Color\"]" => {
                            "Reemplaza `inputs['Emission']` por `inputs['Emission Color']` (+ `Emission Strength`)."
                        }
                        "inputs['Coat Weight']" | "inputs[\"Coat Weight\"]" => {
                            "Reemplaza `inputs['Clearcoat']` por `inputs['Coat Weight']`."
                        }
                        "inputs['Coat Roughness']" | "inputs[\"Coat Roughness\"]" => {
                            "Reemplaza `inputs['Clearcoat Roughness']` por `inputs['Coat Roughness']`."
                        }
                        "inputs['Subsurface Weight']" | "inputs[\"Subsurface Weight\"]" => {
                            "Reemplaza `inputs['Subsurface']` por `inputs['Subsurface Weight']`."
                        }
                        "inputs['Transmission Weight']" | "inputs[\"Transmission Weight\"]" => {
                            "Reemplaza `inputs['Transmission']` por `inputs['Transmission Weight']`."
                        }
                        "inputs['Sheen Weight']" | "inputs[\"Sheen Weight\"]" => {
                            "Reemplaza `inputs['Sheen']` por `inputs['Sheen Weight']`."
                        }
                        _ => "Socket Principled BSDF eliminado en Blender 4.x/5.x; consulta `bpy_docs`.",
                    },
                });
                break;
            }
        }

        if code.contains(".use_auto_smooth")
            || code.contains(".auto_smooth_angle")
            || code.contains(".calc_normals_split(")
            || code.contains("shade_auto_smooth(")
        {
            issues.push(BpyLintIssue {
                line: line_no,
                rule: "BPY5_AUTO_SMOOTH_REMOVED",
                severity: "ERROR",
                snippet: snippet.clone(),
                fix: "Eliminado en Blender 4.1+/5.x; usa `bpy.ops.object.shade_smooth_by_angle(angle=math.radians(35))` o `mesh.corner_normals`.",
            });
        }

        if code.contains("'BLENDER_EEVEE_NEXT'") || code.contains("\"BLENDER_EEVEE_NEXT\"") {
            issues.push(BpyLintIssue {
                line: line_no,
                rule: "BPY5_EEVEE_ENGINE",
                severity: "ERROR",
                snippet: snippet.clone(),
                fix: "En Blender 5.0+ se eliminó `'BLENDER_EEVEE_NEXT'` (solo existió en 4.2–4.5); usa `scene.render.engine = 'BLENDER_EEVEE'` (o `'CYCLES'`).",
            });
        }

        if code.contains(".use_bloom")
            || code.contains(".use_ssr")
            || code.contains(".blend_method")
            || code.contains(".shadow_method")
        {
            issues.push(BpyLintIssue {
                line: line_no,
                rule: "BPY5_EEVEE_LEGACY_PROP",
                severity: "ERROR",
                snippet: snippet.clone(),
                fix: "Propiedad EEVEE legacy eliminada; usa `mat.surface_render_method = 'BLENDED'|'DITHERED'` y Compositor Glare para bloom.",
            });
        }

        if code.contains(".inputs.new(") || code.contains(".outputs.new(") {
            if code.contains("node_group") || code.contains("node_tree") || code.contains("ng.") {
                issues.push(BpyLintIssue {
                    line: line_no,
                    rule: "BPY5_NODEGROUP_INTERFACE",
                    severity: "ERROR",
                    snippet: snippet.clone(),
                    fix: "Usa `node_group.interface.new_socket(name=..., in_out='INPUT'|'OUTPUT', socket_type=...)`.",
                });
            }
        }

        if code.contains("armature.layers[")
            || code.contains("bone.layers[")
            || code.contains(".bone_group")
        {
            issues.push(BpyLintIssue {
                line: line_no,
                rule: "BPY5_ARMATURE_COLLECTIONS",
                severity: "ERROR",
                snippet: snippet.clone(),
                fix: "Usa `armature.collections.new('Deform')` + `col.assign(bone)` en Blender 4.x/5.x.",
            });
        }

        if let Some(pos) = code.find("bpy.ops.") {
            let after = &code[pos..];
            if let Some(lparen) = after.find('(') {
                let first_arg = after[lparen + 1..].trim_start();
                if first_arg.starts_with('{') {
                    issues.push(BpyLintIssue {
                        line: line_no,
                        rule: "BPY5_CONTEXT_OVERRIDE",
                        severity: "ERROR",
                        snippet: snippet.clone(),
                        fix: "Dict override en `bpy.ops.*({...})` fue eliminado; usa `with bpy.context.temp_override(...):`.",
                    });
                }
            }
        }

        if code.contains("bl_console_utils") || code.contains("bl_rna_utils") {
            issues.push(BpyLintIssue {
                line: line_no,
                rule: "BPY5_PRIVATE_MODULE",
                severity: "ERROR",
                snippet: snippet.clone(),
                fix: "Módulos `bl_console_utils`/`bl_rna_utils` privatizados en Blender 5.0; evita importar internos.",
            });
        }

        if code.contains("export_draco_mesh_compression_enable") && code.contains("True") {
            issues.push(BpyLintIssue {
                line: line_no,
                rule: "ROBLOX_GLB_NO_DRACO",
                severity: "WARN",
                snippet: snippet.clone(),
                fix: "Roblox Studio rechaza GLB con compresión Draco; usa `export_draco_mesh_compression_enable=False`.",
            });
        }
    }

    let error_count = issues.iter().filter(|i| i.severity == "ERROR").count();
    let warning_count = issues.iter().filter(|i| i.severity != "ERROR").count();
    BpyLintReport {
        passed: error_count == 0,
        error_count,
        warning_count,
        issues,
    }
}

/// Resumen compacto de una línea por hallazgo para inyectar tras `fs_patch` en scripts `bpy`.
pub fn format_bpy_lint_inline(source: &str) -> Option<String> {
    if !source.contains("import bpy") && !source.contains("from bpy") {
        return None;
    }
    let report = lint_bpy_5x_script(source);
    if report.issues.is_empty() {
        return None;
    }
    let mut out = format!(
        "[Blender 5.x pre-flight lint: {} errors, {} warnings]",
        report.error_count, report.warning_count
    );
    for issue in report.issues.iter().take(6) {
        out.push_str(&format!(
            "\n- L{} [{} {}]: {}",
            issue.line, issue.severity, issue.rule, issue.fix
        ));
    }
    Some(out)
}
