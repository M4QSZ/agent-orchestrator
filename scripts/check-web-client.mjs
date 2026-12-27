// Run with node scripts/check-web-client.mjs, open each printed loopback URL,
// and read document.title or window.webCheck. No agents, accounts or browser
// permissions are used. The page script talks to an in-memory HTTP fixture.
import http from "node:http";
import { readWebClient } from "./web-client.mjs";
import { randomUUID } from "node:crypto";

const source = readWebClient();
const runs = new Map();

function setup() {
  // No persistence or native notifications, including on repeated test runs.
  const data = new Map();
  data.set("cockpit_web_theme_v1", matchMedia("(prefers-color-scheme:light)").matches
    ? "paper-light" : "cockpit-graphite");
  Object.defineProperty(window, "localStorage", {
    value: { getItem: key => data.get(key), setItem: (k,v) => data.set(k,v), removeItem: k => data.delete(k) },
  });
  Object.defineProperty(window, "Notification", { value: {
    permission: "default",
    requestPermission: async () => { window.webCheck.notificationRequests++; return "denied"; },
  } });
  Object.defineProperty(navigator, "vibrate", { value: () => false });
  window.webCheck = { status: "RUNNING", checks: [], announcements: [], notificationRequests: 0 };
  Object.defineProperty(document, "ariaNotify", {
    value: msg => window.webCheck.announcements.push(msg),
    configurable: true,
  });
}

async function verify() {
  const result = window.webCheck;
  const lang = location.pathname.split("/")[1];
  const en = lang === "en";
  const el = id => document.getElementById(id);
  const label = id => el(id).getAttribute("aria-label");
  const shown = id => !el(id).classList.contains("hide");
  const say = result.announcements;
  const input = el("txt");
  const steps = () => el("feed").querySelector(".a-steps");
  const key = props => input.dispatchEvent(new KeyboardEvent("keydown",
    { key:"Enter", bubbles:true, cancelable:true, ...props }));
  function type(text) {
    input.value = text;
    input.dispatchEvent(new Event("input", { bubbles:true }));
  }
  function check(ok, name) {
    if (!ok) throw new Error(name);
    result.checks.push(name);
  }
  function checkRow(ids,name){
    const boxes=ids.map(id=>el(id).getBoundingClientRect());
    check(boxes.every((b,i)=>b.width>=44 && b.height>=44 && b.left>=0 && b.right<=innerWidth+.5 &&
      (i===0 || boxes[i-1].right<=b.left+.5)),name);
  }
  function checkEntrance(node,name){
    const css=getComputedStyle(node);
    const motion=matchMedia("(prefers-reduced-motion:no-preference)").matches;
    const ms=parseFloat(css.animationDuration)*1000;
    check(motion?css.animationName!=="none" && ms>0 && ms<300 && css.animationIterationCount==="1":
      css.animationName==="none",name);
  }
  async function waitFor(ready) {
    for (let i=0; i<120 && !ready(); i++) await new Promise(resolve => setTimeout(resolve, 20));
    if (!ready()) throw new Error("Timed out after " + (result.checks.at(-1)||"startup"));
  }
  try {
    check(document.documentElement.lang===lang, "document language");
    const light=matchMedia("(prefers-color-scheme:light)").matches;
    check(document.documentElement.style.colorScheme===(light?"light":"dark") &&
      getComputedStyle(document.documentElement).getPropertyValue("--bg").trim()===(light?"#f5f6fa":"#18181c"),
      "selected Cockpit palette is applied");
    check(label("otp")===(en?"Pairing code":"Código de emparejamiento") &&
      label("lbl")===(en?"Browser name":"Nombre del navegador"), "pairing fields");
    const otp=el("otp"), pair=el("goPair"), error=el("perr");
    check([otp,el("lbl"),pair].every(x=>x.offsetHeight>=44),"pairing touch targets");
    const realFetch=window.fetch;
    let attempts=0;
    try {
      window.fetch=async()=>{ attempts++; throw new Error("offline"); };
      for(const invalid of ["","123","12x45678","123456789"]){
        otp.value=invalid;
        await pair.onclick();
        check(!attempts && otp.getAttribute("aria-invalid")==="true" && document.activeElement===otp &&
          error.textContent===(en?"Enter an 8-digit code.":"Introduce un código de 8 dígitos."), "local validation "+(invalid||"empty"));
      }
      otp.value="0000 0000";
      otp.dispatchEvent(new Event("input"));
      check(!error.textContent && !otp.hasAttribute("aria-invalid"), "corrected pairing code");
      await pair.onclick();
      check(attempts===1 && error.textContent===(en?"Could not connect to your PC.":"No se pudo conectar con la PC."),
        "pairing offline");
      for(const [status,reason,translation] of [
        [403,"El código de 8 dígitos no coincide con el de tu PC.","Invalid pairing code"],
        [403,"No hay un código QR activo. Genera uno nuevo en Cockpit.","No active QR code"],
        [429,"El código QR caducó (120 s). Genera uno nuevo en tu PC.","The code expired"],
        [429,"IP bloqueada temporalmente (15 min) por demasiados intentos fallidos.","Try again in 15 minutes"],
        [429,"Límite de dispositivos emparejados alcanzado.","paired device limit"],
        [503,"No se pudo guardar el dispositivo emparejado.","Could not save the paired device"],
      ]){
        window.fetch=async()=>Response.json({error:reason},{status});
        await pair.onclick();
        check(!pair.disabled && !otp.readOnly && document.activeElement===otp &&
          (en?error.textContent.includes(translation):error.textContent===reason), "pairing "+status+" "+translation);
      }
    } finally {
      window.fetch=realFetch;
    }
    otp.value=en?"0000-0000":"0000 0000";
    otp.dispatchEvent(new KeyboardEvent("keydown",{key:"Enter",bubbles:true,cancelable:true}));
    check(pair.disabled && otp.readOnly && el("pairView").getAttribute("aria-busy")==="true", "pair via Enter");
    pair.click();
    await pair.onclick();
    await waitFor(steps);
    check((await fetch(location.pathname+"/counts").then(r=>r.json())).pair===1 && !pair.disabled && !otp.value,
      "formatted code and single pairing request");
    check(result.notificationRequests===0, "pairing does not request notifications");
    check(shown("dock") && document.activeElement===el("drawerOpen"), "pair and focus");
    check(label("txt")===(en?"Message":"Mensaje") && input.getAttribute("aria-describedby")==="composerHelp",
      "composer name and shortcut");
    check(el("feed").tabIndex===0 && el("feed").querySelector("article").getAttribute("aria-label")===
      (en?"Agent reply":"Respuesta del agente"), "keyboard-accessible history and speaker");
    check(!say.length, "silent history");
    checkRow(["drawerOpen","titleBtn","transportBtn"],"header touch targets");
    checkRow(["composerPlusBtn","txt","primaryInline"],"compact composer touch targets");
    input.focus();
    await waitFor(()=>getComputedStyle(el("aiPill")).visibility==="visible");
    checkRow(["aiPill","micBtn","primaryAction"],"composer touch targets");
    check(el("feed").clientHeight>=60 && el("txt").offsetHeight>=44 &&
      el("dock").getBoundingClientRect().bottom<=innerHeight+1,"composer and history fit");
    const toggle=el("drawerOpen"), menu=el("drawer"), list=el("drawerThreads");
    check(!list.children.length,"menu list built on demand");
    toggle.focus();
    toggle.click();
    check(menu.open && toggle.getAttribute("aria-expanded")==="true" && document.activeElement===el("drawerClose"),
      "drawer opens with keyboard focus");
    const slider=menu.querySelector(".Drawer-scroller");
    const motion=matchMedia("(prefers-reduced-motion:no-preference)").matches;
    check(getComputedStyle(slider).scrollBehavior===(motion?"smooth":"auto"),"drawer motion policy");
    await waitFor(()=>slider.scrollLeft===0);
    const selected=list.querySelector("[aria-current=true]");
    check(selected?.offsetHeight>=44 && el("drawerClose").offsetHeight>=44 && el("thm").offsetHeight>=44,"drawer touch targets");
    selected.focus();
    await poll(true);
    check(document.activeElement===selected && list.children.length===1,"drawer focus preserved on refresh");
    selected.click();
    await waitFor(()=>!menu.open && toggle.getAttribute("aria-expanded")==="false");
    check(document.activeElement===toggle,"drawer selection returns focus");
    const diff=el("diffDialog");
    el("transportBtn").focus();
    el("transportBtn").click();
    check(el("rightPanelDlg").open, "right panel opens");
    await Promise.all(el("rightPanelDlg").getAnimations().map(a=>a.finished));
    checkRow(["diffBtn"], "diff touch target in right panel");
    el("diffBtn").focus();
    el("diffBtn").click();
    const dialogStyle=getComputedStyle(diff);
    const duration=parseFloat(dialogStyle.transitionDuration)*1000;
    check(diff.open && dialogStyle.transitionProperty.includes("opacity") &&
      duration>0 && duration<300 && (motion || dialogStyle.transform==="none"),"diff motion policy");
    await waitFor(()=>el("diffBody").children.length);
    check(el("diffRefresh").offsetHeight>=44 && el("diffCloseBtn").offsetHeight>=44,
      "diff touch targets");
    el("diffCloseBtn").click();
    await waitFor(()=>!diff.open && !el("diffBody").children.length);
    check(document.activeElement===el("transportBtn"),"diff closed, focus restored and DOM released");
    const watch=new MutationObserver(()=>{});
    watch.observe(document.querySelector(".app"),{subtree:true,childList:true,characterData:true});
    render();
    check(watch.takeRecords().length===0,"unchanged snapshot reuses chat and toolbar nodes");
    watch.disconnect();
    el("micBtn").click();
    check(label("micBtn")===(en?"Where to use dictation":"Dónde usar el dictado") &&
      say.at(-1).includes(en?"Dictation":"dictado"), "dictation availability");
    el("primaryAction").click();
    check(label("primaryAction")===(en?"Where to use live voice":"Dónde usar la voz en vivo") &&
      say.at(-1).includes(en?"Live voice":"voz en vivo"), "live voice availability");
    checkEntrance(el("toastRegion").lastElementChild,"toast motion policy");
    const step=steps();
    check(step.offsetHeight>=44,"activity touch target");
    step.click();
    step.focus();
    const detail=el(step.getAttribute("aria-controls"));
    check(step.getAttribute("aria-expanded")==="true" && shown(detail.id) && detail.textContent==="fs_tree",
      "activity disclosure");
    await poll(true);
    check(steps()===step && document.activeElement===step && shown(detail.id), "focus survives polling");
    input.focus();
    type("QA");
    check(label("primaryAction")===(en?"Send":"Enviar"), "send control");
    check(key({shiftKey:true}) && key({isComposing:true}) && !key({repeat:true}) && input.value==="QA",
      "Shift, composition and repeat");
    check(!key({}) && el("dock").getAttribute("aria-busy")==="true", "Enter submits once");
    await waitFor(()=>el("dock").getAttribute("aria-busy")==="false");
    check(!input.value && document.activeElement===input && say.includes(en?"Message sent.":"Mensaje enviado."),
      "submission acknowledged");
    await poll(true);
    check(label("primaryAction")===(en?"Stop":"Detener") && say.at(-1)===(en?"Working. 1 queued.":"Trabajando. 1 en fila."),
      "running and queued");
    const n=say.length;
    await poll(true);
    check(say.length===n && steps()===step && shown(detail.id), "no duplicate announcement");
    type("QA 2");
    check(shown("steer") && label("steer")===(en?"Guide the agent":"Guiar al agente"), "guidance control");
    checkRow(["aiPill","micBtn","steer","primaryAction"],"running composer touch targets");
    el("steer").focus();
    await el("steer").onclick();
    check(!shown("steer") && document.activeElement===input, "guidance restores focus");
    await el("primaryAction").onclick();
    await poll(true);
    const completion=(en?"Chat complete":"Chat completado")+" · QA: OK";
    check(say.at(-1)===completion, "completion");
    await poll(true);
    check(say.filter(s => s===completion).length===1, "completion deduplication");
    const state=await fetch(location.pathname+"/counts").then(r=>r.json());
    check(state.prompt===1 && state.steer===1 && state.stop===1, "single HTTP delivery");
    // Synthetic rejection and fast replies between polls. No additional HTTP writes.
    const realApi=api;
    try {
      type("QA 3");
      api=async()=>({ok:false,status:429});
      el("primaryAction").click();
      await waitFor(()=>el("dock").getAttribute("aria-busy")==="false");
      check(input.value==="QA 3" && say.at(-1)===(en?"The queue is full.":"La cola está llena."), "draft retained on rejection");
      type("");
      const next=structuredClone((await realApi("/v1/state")).data);
      next.threads[0].turns.push({id:"fast",text:"QA 4",user:false});
      api=async()=>({ok:true,data:next});
      await poll(true);
      await poll(true);
      check(say.filter(s=>s===(en?"New reply.":"Nueva respuesta.")).length===1, "fast reply announced once");
      const saved=el("feedList").lastElementChild;
      const updated=structuredClone(next);
      const turns=updated.threads[0].turns;
      turns.at(-1).text="QA 5";
      turns.at(-1).modified_files=[{name:"example",path:"test/example"}];
      updated.threads[0].model="A model name that cannot fit on a compact screen";
      api=async()=>({ok:true,data:updated});
      await poll(true);
      check(el("feedList").lastElementChild!==saved && el("feedList").lastElementChild.textContent.includes("QA 5") &&
        el("feedList").lastElementChild.querySelector(".mod-name").textContent==="example","changed turn refreshed");
      checkRow(["aiPill","micBtn","primaryAction"],"long model name fits");
      const edited=structuredClone(updated);
      edited.threads[0].turns.at(-1).modified_files[0].name="renamed";
      edited.threads[0].turns.shift();
      api=async()=>({ok:true,data:edited});
      await poll(true);
      check(steps()===step && shown(detail.id) && el("feedList").children.length===turns.length-1 &&
        el("feedList").lastElementChild.querySelector(".mod-name").textContent==="renamed","rolling history retains expanded steps and updates metadata");
      Object.defineProperty(document, "ariaNotify", {value:undefined});
      el("micBtn").click();
      check(el("liveAnnounce").getAttribute("role")==="status" &&
        el("liveAnnounce").textContent.includes(en?"Dictation":"dictado"), "live region fallback");
    } finally {
      api=realApi;
    }
    check(result.notificationRequests===0, "Enter and Send do not request notifications");
    el("bellBtn").click();
    await Promise.resolve();
    check(result.notificationRequests===1, "only explicit notification button prompts");
    check(el("toastRegion").children.length<=(innerHeight<=540?1:3),"bounded toast stack");
    try {
      window.fetch=async()=>new Response(null,{status:401});
      await poll(true);
      check(shown("pairView") && !shown("dock") && !shown("feed") && document.activeElement===otp &&
        error.textContent===(en?"Session expired. Pair again with a new code.":"La sesión caducó. Empareja de nuevo con un código nuevo."),
        "expired session and focus");
      check(!el("toastRegion").children.length && !list.children.length,"session overlays released");
      check(!localStorage.getItem("cockpit_web_token_v1:"+location.pathname) && !el("feedList").children.length,
        "expired session cleared");
    } finally {
      window.fetch=realFetch;
    }
    result.status="PASS";
  } catch (error) {
    result.status="FAIL";
    result.error=String(error);
  }
  document.title=[result.status,lang,result.checks.length,result.error||""].join(" ").trim();
}

const server = http.createServer(async (req,res) => {
  const url = new URL(req.url, "http://127.0.0.1");
  const json = (value, code=200) => {
    res.writeHead(code,{"Content-Type":"application/json","Cache-Control":"no-store"});
    res.end(JSON.stringify(value));
  };
  if (req.headers.host!=="127.0.0.1:"+server.address().port) return json({},403);
  if (url.pathname==="/favicon.ico") return res.writeHead(204).end();
  const match=/^\/(en|es)\/([a-f0-9-]+)(\/.*)?$/.exec(url.pathname);
  if (!match) return json({},404);
  const [,lang,id,path]=match;
  if (!path && req.method==="GET") {
    if (runs.size>=12) runs.delete(runs.keys().next().value);
    runs.set(id,{
      counters:{pair:0,prompt:0,steer:0,stop:0},
      thread:{
        id:randomUUID(),title:"QA",running:false,queued:0,
        turns:[{id:"1",user:true,text:"QA 0"},{id:"2",user:false,steps:1,activity:["fs_tree"],text:"OK"}],
      },
    });
    res.writeHead(200,{"Content-Type":"text/html; charset=utf-8","Cache-Control":"no-store",
      "Content-Security-Policy":"default-src 'self'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; frame-ancestors 'none'"});
    return res.end(source.replace("<script>","<script>("+setup+")();</script><script>")
      .replace("</body>","<script>("+verify+")();</script></body>"));
  }
  const run=runs.get(id);
  if (!run) return json({},404);
  if (path==="/counts") return json(run.counters);
  let raw="";
  for await (const chunk of req) {
    raw+=chunk;
    if(raw.length>2048) return json({},413);
  }
  let body;
  try { body=JSON.parse(raw||"{}"); } catch { return json({},400); }
  if (path==="/v1/pair" && body.otp==="00000000") {
    run.counters.pair++;
    return json({token:"fixture-"+id});
  }
  if (req.headers.authorization!=="Bearer fixture-"+id) return json({},401);
  const thread=run.thread;
  if (path==="/v1/state" && req.method==="GET") return json({host:"QA",active:thread.id,threads:[thread]});
  if (path==="/v1/diff" && req.method==="GET") return json({branch:"qa",files:[],hunks:[]});
  if (req.method!=="POST" || body.thread!==thread.id) return json({},400);
  if (path==="/v1/prompt" && body.text==="QA" && body.id) {
    run.counters.prompt++;
    thread.running=true;
    thread.queued=1;
    thread.turns.push({id:"3",user:true,text:"QA"},{id:"4",user:false,text:""});
    return json({id:body.id},202);
  }
  if (path==="/v1/steer" && body.text==="QA 2") {
    run.counters.steer++;
    return json({ok:true},202);
  }
  if (path==="/v1/stop") {
    run.counters.stop++;
    thread.running=false;
    thread.queued=0;
    thread.turns.at(-1).text="OK";
    return json(null,202);
  }
  return json({},404);
});
server.listen(0,"127.0.0.1",()=>{
  for(const lang of ["es","en"]) console.log("http://127.0.0.1:"+server.address().port+"/"+lang+"/"+randomUUID()+"?lang="+lang);
});
