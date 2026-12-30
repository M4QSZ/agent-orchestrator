let pollTimer=null, pollErrors=0, isPaired=false, pollAbort=null, pollGen=0;
function nextPollMs(){
  if(document.hidden) return 15000;
  if(pollErrors>0){
    const base=1500;
    return Math.min(15000,base*Math.pow(2,Math.min(pollErrors,3)));
  }
  return etag?40:250;
}
function abortActivePoll(){
  pollGen++;
  if(pollAbort){ try{ pollAbort.abort(); }catch{} pollAbort=null; }
}
function schedulePoll(){
  clearTimeout(pollTimer);
  if(!isPaired||!token||document.hidden) return;
  pollTimer=setTimeout(async()=>{ await poll(false); schedulePoll(); }, nextPollMs());
}
document.addEventListener("visibilitychange",()=>{
  if(document.hidden){ clearTimeout(pollTimer); abortActivePoll(); }
  else if(isPaired&&token){ clearTimeout(pollTimer); abortActivePoll(); poll(false).then(schedulePoll); }
});
function show(paired){
  isPaired=Boolean(paired);
  clearTimeout(pollTimer);
  if(!paired) abortActivePoll();
  if(paired) schedulePoll();
  $("pairView").classList.toggle("hide",paired);
  $("topChrome").classList.toggle("hide",!paired);
  $("feed").classList.toggle("hide",!paired);
  $("dock").classList.toggle("hide",!paired);
  if(!paired){
    $("runningStrip").classList.add("hide");
    $("attnBar").classList.add("hide");
    $("approvalBar").classList.add("hide");
    $("appShell").classList.remove("bars-hidden");
    $("liveAnnounce").textContent="";
    previousChat=null;
  } else {
    syncChromeMetrics();
  }
  syncBellState();
}

function syncBellState(){
  const b=$("bellBtn");
  if(!("Notification" in window)){ b.classList.add("hide"); return; }
  const granted=Notification.permission==="granted";
  b.querySelector("span").textContent=granted?tr("Notificaciones activas","Notifications on"):tr("Activar notificaciones","Enable notifications");
}

function revokeAllBlobs(){
  for(const entry of imageBlobCache.values()){
    if(entry.blobUrl) URL.revokeObjectURL(entry.blobUrl);
  }
  imageBlobCache.clear();
}

function resetPairing(message){
  abortActivePoll();
  token=""; etag=""; state=null; tid=""; busy=false;
  prevBusyByThread={}; prevAttnByThread={}; dismissedAttnKey=""; pendingToast=null;
  revokeAllBlobs();
  localStorage.removeItem(K);
  if(drawer.open) drawer.close();
  for(const d of modalDialogs){ if(d.open) d.close(); }
  $("feedList").textContent="";
  $("drawerRunning").textContent="";
  $("drawerRunningSec").classList.add("hide");
  $("drawerRunning").classList.add("hide");
  $("runningStrip").textContent="";
  $("runningStrip").classList.add("hide");
  $("drawerThreads").textContent="";
  for(const item of Array.from($("toastRegion").children)) item.dismissToast(false);
  $("transportBtn").classList.remove("off");
  show(false);
  $("otp").value="";
  $("otp").removeAttribute("aria-invalid");
  $("perr").textContent=message;
  $("otp").focus();
}

function announce(msg){
  if(typeof document.ariaNotify==="function"){ try{ document.ariaNotify(msg); return; }catch{} }
  $("liveAnnounce").textContent=msg;
}

function showToast(msg, tone){
  if(modalDialogs.some(d=>d.open)){ pendingToast={msg,tone}; return; }
  const region=$("toastRegion");
  const canPop=Object.hasOwn(HTMLElement.prototype,"popover");
  if(canPop && !region.hasAttribute("popover")) region.setAttribute("popover","manual");
  const t=document.createElement("div"); t.className="toast"+(tone?" "+tone:"");
  const span=document.createElement("span"); span.textContent=msg;
  const closeBtn=document.createElement("button"); closeBtn.type="button"; closeBtn.className="mini-btn"; closeBtn.textContent=tr("Cerrar","Close");
  let timer;
  const dismiss=(fromUser)=>{
    clearTimeout(timer);
    t.onfocusout=null;
    const wasFocused=fromUser && t.contains(document.activeElement);
    const next=t.nextElementSibling||t.previousElementSibling;
    t.remove();
    if(!region.children.length && canPop && region.matches(":popover-open")){ try{ region.hidePopover(); }catch{} }
    else if(wasFocused && next){ const btn=next.querySelector("button"); if(btn) btn.focus(); }
  };
  closeBtn.onclick=()=>dismiss(true);
  t.dismissToast=dismiss;
  const limit=window.innerHeight<=540?1:3;
  while(region.children.length>=limit){
    const oldest=Array.from(region.children).find(node=>!node.contains(document.activeElement));
    if(!oldest) break;
    oldest.dismissToast(false);
  }
  t.append(span,closeBtn); region.appendChild(t);
  if(canPop && !region.matches(":popover-open")){ try{ region.showPopover(); }catch{} }
  announce(msg);
  timer=setTimeout(()=>{ if(!t.contains(document.activeElement)) dismiss(false); },5500);
  t.addEventListener("focusin",()=>clearTimeout(timer));
  t.onfocusout=()=>{ timer=setTimeout(()=>dismiss(false),3000); };
}

let cockpitAudioCtx=null;
function unlockCockpitAudio(){
  try{
    const Ctx=window.AudioContext||window.webkitAudioContext;
    if(!Ctx) return;
    if(!cockpitAudioCtx) cockpitAudioCtx=new Ctx();
    if(cockpitAudioCtx.state==="suspended"||cockpitAudioCtx.state==="interrupted"){
      cockpitAudioCtx.resume().catch(()=>{});
    }
  }catch{}
}
["pointerdown","touchstart","keydown"].forEach(ev=>{
  window.addEventListener(ev,unlockCockpitAudio,{once:true,passive:true});
});
function playCockpitChime(tone){
  try{
    if(!cockpitAudioCtx) return;
    const emit=()=>{
      if(!cockpitAudioCtx||cockpitAudioCtx.state!=="running") return;
      const now=cockpitAudioCtx.currentTime;
      const notes=tone==="err"?[329.63,261.63]:tone==="warn"?[392.0,523.25]:[523.25,783.99];
      notes.forEach((freq,i)=>{
        const osc=cockpitAudioCtx.createOscillator();
        const gain=cockpitAudioCtx.createGain();
        osc.type="sine";
        osc.frequency.setValueAtTime(freq,now+i*0.075);
        gain.gain.setValueAtTime(0.0001,now+i*0.075);
        gain.gain.linearRampToValueAtTime(0.08,now+i*0.075+0.008);
        gain.gain.exponentialRampToValueAtTime(0.0001,now+i*0.075+0.20);
        osc.connect(gain); gain.connect(cockpitAudioCtx.destination);
        osc.start(now+i*0.075); osc.stop(now+i*0.075+0.22);
      });
    };
    if(cockpitAudioCtx.state==="running"){
      emit();
    }else if(cockpitAudioCtx.state==="suspended"||cockpitAudioCtx.state==="interrupted"){
      cockpitAudioCtx.resume().then(emit).catch(()=>{});
    }
  }catch{}
}

function triggerAlert(title, body, tone, threadId){
  showToast(title+(body?": "+body:""), tone);
  playCockpitChime(tone);
  if(navigator.vibrate){ try{ navigator.vibrate(tone==="err"?[180,80,180]:[120,60,120]); }catch{} }
  const shouldOsNotify = document.hidden || (threadId && threadId !== tid);
  if("Notification" in window && Notification.permission==="granted" && shouldOsNotify){
    try{
      const n=new Notification(title,{body:body||"Cockpit",tag:"cockpit-turn-"+(threadId||"any")});
      n.onclick=()=>{
        try{ window.focus(); }catch{}
        if(threadId && state?.threads?.some(t=>t.id===threadId)){ tid=threadId; render(); }
        n.close();
      };
    }catch{}
  }
}

async function api(path, body, useEtag=false, signal=undefined){
  const h={"Content-Type":"application/json"};
  const session=token;
  if(session) h["Authorization"]="Bearer "+session;
  if(!body && useEtag && etag) h["If-None-Match"]=etag;
  const r=await fetch(BASE+path,{method:body?"POST":"GET",headers:h,body:body?JSON.stringify(body):undefined,signal});
  if(session!==token) return null;
  if(r.status===304) return {notModified:true};
  if(r.status===401 && session){
    resetPairing(tr("La sesión caducó. Empareja de nuevo con un código nuevo.","Session expired. Pair again with a new code."));
    return null;
  }
  const txt=await r.text();
  if(session!==token) return null;
  let data=null; try{data=txt?JSON.parse(txt):null}catch{}
  if(useEtag && r.headers.get("etag")) etag=r.headers.get("etag");
  return {ok:r.ok,status:r.status,data};
}

function currentThread(){
  if(!state || pendingNewChat) return null;
  const threads=state.threads||[];
  return threads.find(t=>t.id===tid)||threads[0]||null;
}

function startNewChat(){
  stopPetWalk();
  pendingNewChat=true;
  tid=genUuid();
  closeDrawer();
  setBarsHidden(false);
  render();
  setComposerExpanded(true);
  $("txt").focus({preventScroll:true});
}
