/** Launch the real Windows UI with entirely synthetic state and an isolated profile. */
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

if (process.platform !== 'win32') throw new Error('This screenshot launcher targets Windows.');
const repo = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const demoRoot = path.join(repo, 'target/showcase/profile-capture');
const demoUser = path.join(demoRoot, 'user');
const localData = path.join(demoUser, 'AppData/Local');
const appData = path.join(localData, 'agent-orchestrator');
const executable = path.resolve(process.argv[2] || path.join(repo, 'target/showcase/CockpitShowcase.exe'));
if (!fs.existsSync(executable)) throw new Error(`Demo executable missing: ${executable}`);
const pidFile = path.join(repo, 'target/showcase/demo-capture.pid');
if (fs.existsSync(pidFile)) {
  const previousPid = Number(fs.readFileSync(pidFile, 'utf8'));
  let alive = false;
  if (Number.isInteger(previousPid) && previousPid > 0) {
    try { process.kill(previousPid, 0); alive = true; } catch {}
  }
  if (alive) throw new Error('The isolated demo is already running.');
}
const projects = ['Cockpit Demo', 'Estudio 3D', 'Laboratorio'].map(name => {
  const directory = path.join(demoRoot, 'projects', name);
  fs.mkdirSync(directory, {recursive: true});
  return directory;
});
fs.mkdirSync(appData, {recursive: true});
const examples = [
  ['Organizar proyectos y carpetas',
    'Quiero tener mis proyectos ordenados y cambiar de chat sin perder el contexto.',
    'Cada proyecto tiene su propia carpeta y sus conversaciones.\n\n- **Cockpit Demo**: interfaz y desarrollo.\n- **Estudio 3D**: escenas y materiales.\n- **Laboratorio**: ideas de matemáticas y música.\n\nPuedes abrir otro chat desde la barra lateral y continuar donde lo dejaste.\n\nEsta conversación es ficticia y se preparó para mostrar la aplicación.'],
  ['Preparar una escena de ejemplo',
    'Prepara un plan para una escena de estudio con luz suave.',
    'Empezaremos con una cámara, un fondo neutro y dos luces de área. Después revisaremos materiales y encuadre. Esta conversación es ficticia.'],
  ['Explorar una idea musical',
    'Dame una idea sencilla para un tema de piano.',
    'Podemos comenzar con cuatro compases en do mayor, una melodía breve y acompañamiento suave. Esta conversación es ficticia.'],
];
const threads = examples.map(([title, prompt, reply], i) => ({
  id: `00000000-0000-4000-8000-${String(i + 1).padStart(12, '0')}`,
  title, working_dir: projects[i], last_kind: 'CodexCli', last_model_label: 'Codex', queue_paused: true,
  turns: [prompt, reply].map((text, j) => ({
    id: i * 2 + j + 1, is_user: j === 0,
    user_text: j === 0 ? text : '', markdown_text: j === 0 ? '' : text,
    kind: 'CodexCli', model_label: 'Codex', working_dir: projects[i], was_active: false,
  })),
}));
fs.writeFileSync(path.join(appData, 'workspace_state.json'), JSON.stringify({
  open_projects: projects, active_working_dir: projects[0], active_thread_id: threads[0].id,
  auto_mode: true, simple_mode: false, threads,
}, null, 2));
fs.writeFileSync(path.join(appData, 'onboarding_done.json'), '{}');

// Modify only the child environment. Never copy real state, credentials, or histories.
const env = Object.fromEntries(Object.entries(process.env).filter(([key]) =>
  !/(API_KEY|TOKEN|SECRET|PASSWORD|CREDENTIAL|^COCKPIT_|^CODEX_|^CLAUDE_|^ANTHROPIC_|^OPENAI_|^AGY_)/i.test(key)));
Object.assign(env, {
  USERPROFILE: demoUser, HOME: demoUser, LOCALAPPDATA: localData,
  APPDATA: path.join(demoUser, 'AppData/Roaming'),
  XDG_CONFIG_HOME: path.join(demoUser, '.config'),
  XDG_DATA_HOME: path.join(demoUser, '.local/share'),
  XDG_STATE_HOME: path.join(demoUser, '.local/state'),
  CODEX_HOME: path.join(demoUser, '.codex'), CLAUDE_CONFIG_DIR: path.join(demoUser, '.claude'),
  COCKPIT_ALLOW_MULTI_INSTANCE: '1', COCKPIT_SHOWCASE: '1', RUST_LOG: 'error',
});
for (const key of Object.keys(env)) if (key.toUpperCase() === 'PATH') delete env[key];
env.PATH = path.join(process.env.SystemRoot || 'C:/Windows', 'System32');
const child = spawn(executable, [], {
  // The executable is a Windows GUI subsystem app, so showing its window creates no console.
  cwd: projects[0], env, windowsHide: false, detached: true, stdio: 'ignore',
});
child.on('error', error => { console.error(error.message); process.exitCode = 1; });
child.on('spawn', () => {
  fs.writeFileSync(pidFile, String(child.pid));
  console.log(`Isolated Cockpit demo started (PID ${child.pid}).`);
  child.unref();
});
