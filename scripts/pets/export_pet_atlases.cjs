// Exporta las mascotas de `cockpit_pets_studio_v3.html` a atlas PNG 1x (48 px por frame).
// Uso: node scripts/pets/export_pet_atlases.cjs <ruta_html> <dir_salida>
// Cada atlas: filas = estados (orden STATES), columnas = frames (MAX_FRAMES = 10).
// Colores originales (kawaii); Cockpit aplica en Rust el estilo `cockpit` o `mono`.
'use strict';
const fs = require('fs');
const path = require('path');
const {png} = require('./png.cjs');

const [, , htmlPath, outDir] = process.argv;
if (!htmlPath || !outDir) {
  console.error('uso: node export_pet_atlases.cjs <html> <outDir>');
  process.exit(1);
}
const lines = fs.readFileSync(htmlPath, 'utf8').split(/\r?\n/);
const start = lines.findIndex((l) => /^\s*const STATES = \[/.test(l));
const end = lines.findIndex((l) => /^\s*function hexToRgb\(/.test(l));
if (start < 0 || end < 0) throw new Error('no se encontró el motor de sprites');
const src = lines.slice(start, end).join('\n');
const api = new Function(`${src}\nreturn { STATES, STATE_ANIM, CHARACTERS, renderCharacter48, MAX_FRAMES };`)();

function parseCol(c) {
  if (!c) return null;
  if (c[0] === '#') {
    const n = parseInt(c.slice(1, 7), 16);
    return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
  }
  const m = /rgba?\((\d+),\s*(\d+),\s*(\d+)/.exec(c);
  if (m) return [+m[1], +m[2], +m[3]];
  throw new Error('color desconocido ' + c);
}

fs.mkdirSync(outDir, { recursive: true });
const S = 48;
const cols = api.MAX_FRAMES;
const rows = api.STATES.length;
const meta = { frame: S, cols, states: [], pets: [] };
for (const st of api.STATES) {
  const a = api.STATE_ANIM[st.id];
  meta.states.push({ id: st.id, frames: a.frames, ms: a.ms, loopFrom: a.loopFrom });
}
for (const ch of api.CHARACTERS) {
  const W = cols * S, H = rows * S;
  const buf = Buffer.alloc(W * H * 4);
  api.STATES.forEach((st, r) => {
    const n = api.STATE_ANIM[st.id].frames;
    for (let f = 0; f < n; f++) {
      const g = api.renderCharacter48(ch, st.id, f);
      for (let y = 0; y < S; y++) for (let x = 0; x < S; x++) {
        const c = parseCol(g.data[y * S + x]);
        if (!c) continue;
        const o = ((r * S + y) * W + f * S + x) * 4;
        buf[o] = c[0]; buf[o + 1] = c[1]; buf[o + 2] = c[2]; buf[o + 3] = 255;
      }
    }
  });
  fs.writeFileSync(path.join(outDir, `${ch.id}.png`), png(W, H, buf));
  meta.pets.push({ id: ch.id, name: ch.name, subtitle: ch.subtitle, phrases: ch.phrases, motion: ch.motion });
}
fs.writeFileSync(path.join(outDir, 'pets.json'), JSON.stringify(meta, null, 2));
console.log(`ok: ${api.CHARACTERS.length} atlas -> ${outDir}`);

const originals = {};
for(const id of ['gato','zorro','robot']) originals[id]=fs.readFileSync(path.join(outDir,id+'.png'),'base64');
fs.writeFileSync(path.join(__dirname,'originals.js'),'const originals='+JSON.stringify(originals,null,2)+';\n');
