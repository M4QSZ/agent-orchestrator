# Playbook 3D para IAs — Cuándo usar Cloud Image-to-3D vs Desde 0 (Blender / Roblox Neon)

Regla de oro para **no desperdiciar tokens ni producir mallas malas** en proyectos Blender + Roblox.

---

## Matriz rápida de decisión (lee esto ANTES de modelar)

| Tipo de asset | Ruta obligatoria | Herramienta exacta | Por qué |
|---|---|---|---|
| **Orgánico / esculpido**: mascotas (pets), criaturas, animales, estatuas, personajes estilizados, peluches, árboles estilizados, rocas héroe, trofeos, mochilas/cascos orgánicos | **1. Cloud Image-to-3D (Base) → Polish Blender** | `uv run --with gradio_client python scripts/blender/cloud_image_to_3d.py <img.png> <out.glb> --min-tier A --render-dir <views>` | 1 llamada `$0` / `0` GPU local saca silueta + textura PBR (`Hunyuan3D-2.1` / `TRELLIS.2`). Modelar esto por código en Blender quema 20–40 turnos y queda peor. |
| **Orgánico con brillo `Neon`**: dragón con ojos neon, mascota cyber, estatua con gema/aura brillante, jefe con núcleo luminoso | **2. Híbrido (Base AI-3D + piezas `Neon` aparte)** | Base con `cloud_image_to_3d.py --min-tier A` + polish `<=10k` tris + **agregar encima** piezas `Enum.Material.Neon` separadas (ojos, gema, anillos, tiras) en Blender o Roblox Studio | En Roblox el bloom real exige `Part`/`MeshPart` con `Enum.Material.Neon` (una textura PBR no hace bloom). **NUNCA** cortes caras de una malla decimada AI para volverlas Neon; superpón piezas limpias aparte. |
| **Hard-surface / geométrico / mecánico / arquitectura**: edificios, faros, carreteras, puentes, muebles, cofres, vehículos (coches/karts), armas mecánicas, piezas con bisagras o ruedas móviles | **3. DESDE 0 en Blender paramétrico** | `cockpit_blender_audit` (`spawn_kit`, `mesh_op` bevel/boolean/mirror, `place_relative`, `articulate`, `polish` + `material_preset` / `bake_pbr_dir`) | Image-to-3D produce **1 sola sopa de triángulos fusionada (`quad_pct: 0%`)** con rectas ligeramente onduladas y sin pivotes separados. Desde 0 salen quads limpios, simetría exacta, 10× menos tris y pivotes listos para girar/abrir. |
| **Neon protagonista / obbies / bloques exactos en studs**: carteles neon, espadas/hojas láser, tubos y marcos luminosos, plataformas, UI 3D, paredes modulares | **4. DESDE 0 con Parts nativos de Roblox (`Enum.Material.Neon`)** (o Blender multi-parte separado por material) | `roblox-studio` MCP (`Part` / `WedgePart` / `Cylinder` + `Enum.Material.Neon`) o Blender con objetos hijos separados (`Body`, `NeonTrim`) | Bloom nativo instantáneo, 0 MB de descarga extra, medidas exactas en studs y edición inmediata sin re-exportar `.glb`. |

---

## Reglas estrictas para ahorrar tokens y evitar errores

1. **NUNCA uses Image-to-3D para edificios, autos, armas mecánicas, carteles Neon ni objetos con piezas móviles.**
2. **NUNCA intentes recortar/separar caras de un `.glb` de Image-to-3D para asignar `Neon` en Roblox.** Siempre coloca un `Part`/`MeshPart` separado encima (híbrido).
3. **Usa `--min-tier` según importancia del asset** (`scripts/blender/cloud_image_to_3d.py`):
   - `--min-tier A`: héroes, mascotas principales, personajes, estatuas centrales (`hunyuan21` / `trellis2` / `trellis` / `hunyuan2`). **Rechaza caer a Tier C/D borroso.**
   - `--min-tier B`: props secundarios (`triposg` / `sf3d`).
   - `--min-tier D`: solo relleno lejano, rocas de fondo o blockout (`triposr_cpu`, solo vertex colors, **NUNCA** como héroe).
4. **Limpia artefactos tras Image-to-3D:** si la imagen de entrada tenía fondo o brillos flotantes, elimina islas desconectadas diminutas en Blender antes de importar a Roblox (`all_pass: true`, `<=10,000` tris, pivote `Z=0`).
5. **Revisión visual barata:** usa `cockpit_blender_audit(mode:'contact_sheet')` (grilla 2×3 = 1 imagen) o los 4 `audit_*.jpg` generados por `--render-dir` en vez de tomar 6 capturas sueltas.
6. **CAD 2D + Visualización real en Blender 5.2 (`shapely` + `matplotlib` + `trimesh` + MCP `:9876`):**
   - **Calles, rotondas, aceras, esquinas y urbanismo:** construye primero el trazado 2D exacto con `shapely` (`buffer`, `unary_union`, `difference`, fillets reales y 0 solapes garantizados) y valida la geometría con `trimesh` antes de extruir a Blender.
   - **Plano 2D instantáneo (<0.3 s, 0 GPU):** exporta un PNG cenital etiquetado con `matplotlib` (ejes X/Z, radios de curva, aceras y zonas de exclusión en rojo) para que la IA verifique proporciones y conectividades antes de renderizar en 3D o subir a Open Cloud.
   - **Cámara a altura de peatón (`Y = 9 st`):** con `Blender MCP` (`localhost:9876`, `cockpit_blender_audit(mode:'ensure_mcp')` + `blender/look`) o en headless (`contact_sheet` / `quad_view`), inspecciona esquinas, fachadas y pasillos a escala real del jugador.
   - **Props urbanos y vegetación CC0:** prioriza assets CC0 listos (`Poly Haven` vía `pbr_fetch`, `Quaternius`, `Fab/Sketchfab CC0` en `assets-fuente/`) ajustados a escala Roblox (`<=10k` tris) en vez de modelar bancos/bicicletas/árboles desde cajas.
   - **Trazados/estadios reales (`Blosm` v2.8.1 ya habilitado en Blender 5.2):** usa `bpy.ops.blosm.import_data` (caché en `%APPDATA%\Blender Foundation\Blender\5.2\blosm_cache`) como plantilla puntual de proporciones reales (pueblos costeros, paseos marítimos, estadios) cuando necesites referencia real.
7. **Token HF ya configurado:** `cloud_image_to_3d.py` detecta automáticamente `HF_TOKEN` y `~/.cache/huggingface/token`, y encuentra `Blender` en Windows/Linux sin tocar `PATH`. Si se agota la cuota diaria ZeroGPU, usar fallback Google Colab (`scripts/colab/triposr_colab.ipynb`, 200u incluidos en Google AI Pro).
