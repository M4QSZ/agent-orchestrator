function pairingError(r){
  const reason=String(r?.data?.error||"");
  if(!r) return tr("No se pudo conectar con la PC.","Could not connect to your PC.");
  if(!english && reason) return reason;
  switch(r.status){
    case 400: return tr("Revisa el código de 8 dígitos.","Check the 8-digit code.");
    case 401:
    case 403:
      return tr("Código no válido. Genera uno nuevo en Cockpit.",reason.includes("QR activo")?
        "No active QR code. Generate a new one in Cockpit.":"Invalid pairing code. Check the code on your PC.");
    case 429:
      if(reason.includes("caducó")) return "The code expired. Generate a new one in Cockpit.";
      if(reason.includes("15 min")) return "Too many attempts. Try again in 15 minutes.";
      if(reason.includes("dispositivos")) return "The paired device limit has been reached.";
      return tr("Demasiados intentos. Genera un código nuevo.","Too many attempts. Generate a new code.");
    case 503: return tr("No se pudo guardar el dispositivo.","Could not save the paired device.");
    default: return tr("No se pudo emparejar.","Could not pair.");
  }
}

$("otp").addEventListener("input",()=>{ $("otp").removeAttribute("aria-invalid"); $("perr").textContent=""; });
for(const field of [$("otp"),$("lbl")]){
  field.addEventListener("keydown",e=>{
    if(e.key!=="Enter"||e.isComposing||e.keyCode===229||e.defaultPrevented) return;
    e.preventDefault();
    if(!e.repeat) $("goPair").click();
  });
}
$("goPair").onclick=async()=>{
  const btn=$("goPair"), field=$("otp");
  if(btn.disabled||token) return;
  const otp=field.value.replace(/[\s-]/g,""), label=$("lbl").value.trim()||tr("Navegador Web","Web browser");
  if(!/^\d{8}$/.test(otp)){
    field.setAttribute("aria-invalid","true");
    $("perr").textContent=tr("Introduce un código de 8 dígitos.","Enter an 8-digit code.");
    field.focus(); return;
  }
  field.removeAttribute("aria-invalid"); $("perr").textContent="";
  btn.disabled=true; field.readOnly=true; $("pairView").setAttribute("aria-busy","true");
  const r=await api("/v1/pair",{otp,label}).catch(()=>null);
  btn.disabled=false; field.readOnly=false; $("pairView").setAttribute("aria-busy","false");
  if(r?.ok && r.data?.token){
    field.value=""; token=r.data.token; localStorage.setItem(K,token);
    show(true); $("drawerOpen").focus(); poll(true);
  } else {
    if(r?.status===400||r?.status===403) field.setAttribute("aria-invalid","true");
    $("perr").textContent=pairingError(r); field.focus();
  }
};
$("out").onclick=async()=>{
  closeDrawer();
  const prevToken=token;
  if(prevToken){
    try{
      await fetch(BASE+"/v1/logout",{
        method:"POST",
        headers:{"Content-Type":"application/json","Authorization":"Bearer "+prevToken},
        body:"{}"
      });
    }catch{}
  }
  if(token===prevToken) resetPairing("");
};
$("steer").onclick=()=>submit(true);
async function handlePrimaryAction(){
  const hasText=$("txt").value.trim().length>0;
  if(busy && !hasText){
    if(tid){
      const r=await api("/v1/stop",{thread:tid}).catch(()=>null);
      if(token && !r?.ok) showToast(tr("No se pudo detener el turno.","Could not stop the turn."),"warn");
    }
    return;
  }
  if(hasText){ submit(false); return; }
  showToast(tr("La voz en vivo está disponible en las apps de escritorio, Android e iOS.","Live voice is available in the desktop, Android and iOS apps."));
}
$("primaryAction").onclick=handlePrimaryAction;
$("primaryInline").onclick=handlePrimaryAction;
$("composerPlusBtn").onclick=()=>{
  setComposerExpanded(true);
  $("attachInput")?.click();
};
$("composerPlusExpanded").onclick=()=>{ $("attachInput")?.click(); };
$("attachInput")?.addEventListener("change",async e=>{
  const files=Array.from(e.target.files||[]);
  e.target.value="";
  if(!files.length) return;
  let tooBig=false;
  for(const f of files.slice(0,6)){
    if(pendingAttachments.length>=6) break;
    if(f.size>8*1024*1024){ tooBig=true; continue; }
    const buf=await f.arrayBuffer();
    let bin=""; const bytes=new Uint8Array(buf);
    for(let i=0;i<bytes.length;i+=8192) bin+=String.fromCharCode(...bytes.subarray(i,i+8192));
    pendingAttachments.push({name:f.name||"archivo.bin",data_b64:btoa(bin)});
  }
  if(tooBig) showToast(tr("Máximo 8 MB por archivo.","Max 8 MB per file."),"warn");
  if(pendingAttachments.length){ setComposerExpanded(true); renderPendingAttachments(); updateComposerButtons(); }
});
$("composerCard").addEventListener("pointerdown",()=>{ composerPointerInside=true; setTimeout(()=>{ composerPointerInside=false; },260); });
$("txt").addEventListener("focus",()=>setComposerExpanded(true));
$("txt").addEventListener("click",()=>setComposerExpanded(true));
$("txt").addEventListener("blur",()=>{
  setTimeout(()=>{
    if(composerPointerInside) return;
    if(!$("composerCard").contains(document.activeElement) && !$("txt").value.trim() && !pendingAttachments.length){
      setComposerExpanded(false);
    }
  },80);
});
$("txt").addEventListener("input",updateComposerButtons);
$("txt").addEventListener("keydown",e=>{
  if(e.key!=="Enter"||e.shiftKey||e.isComposing||e.keyCode===229||e.defaultPrevented) return;
  e.preventDefault();
  if(e.repeat||!$("txt").value.trim()) return;
  submit(false);
});

/* Scroll auto-hide top/bottom navbars + Jump-to-latest centered button */
(function initFeedScrollUx(){
  const f=$("feed"), botBtn=$("scrollTopBtn");
  if(!f || !botBtn) return;
  f.addEventListener("scroll",()=>{
    const maxScroll=Math.max(0,f.scrollHeight-f.clientHeight);
    const y=Math.max(0,Math.min(f.scrollTop,maxScroll));
    f.classList.toggle("away-bottom",(maxScroll-y)>140);
    if(performance.now()<ignoreFeedScrollUntil){ lastFeedScrollY=y; scrollHideAccum=0; return; }
    const dy=y-lastFeedScrollY;
    lastFeedScrollY=y;
    if(maxScroll<72 || y<=12 || maxScroll-y<=24){
      scrollHideAccum=0;
      setBarsHidden(false);
      return;
    }
    scrollHideAccum+=Math.abs(dy);
    if(scrollHideAccum>=22){
      scrollHideAccum=0;
      setBarsHidden(true);
    }
  },{passive:true});
  f.addEventListener("click",e=>{
    if(e.target.closest("a,button,input,textarea,summary,[role='button']")) return;
    if(barsHidden) setBarsHidden(false);
    if(composerExpanded && !$("txt").value.trim()){
      $("txt").blur();
      setComposerExpanded(false);
    }
  });
  botBtn.addEventListener("click",()=>{
    ignoreFeedScrollUntil=performance.now()+650;
    setBarsHidden(false);
    const reduce=window.matchMedia?.("(prefers-reduced-motion: reduce)")?.matches;
    f.scrollTo({top:f.scrollHeight,behavior:reduce?"auto":"smooth"});
  });
  botBtn.addEventListener("focusout",e=>{
    if(!e.relatedTarget && getComputedStyle(botBtn).visibility==="hidden"){
      f.focus({preventScroll:true});
    }
  });
})();

function genUuid(){
  if(typeof crypto!=="undefined" && typeof crypto.randomUUID==="function") return crypto.randomUUID();
  const b=new Uint8Array(16);
  if(typeof crypto!=="undefined" && typeof crypto.getRandomValues==="function") crypto.getRandomValues(b);
  else for(let i=0;i<16;i++) b[i]=Math.floor(Math.random()*256);
  b[6]=(b[6]&0x0f)|0x40; b[8]=(b[8]&0x3f)|0x80;
  const h=Array.from(b,x=>x.toString(16).padStart(2,"0")).join("");
  return h.slice(0,8)+"-"+h.slice(8,12)+"-"+h.slice(12,16)+"-"+h.slice(16,20)+"-"+h.slice(20);
}

let sending=false;
async function submit(isSteer){
  const input=$("txt"), draft=input.value, text=draft.trim(), thread=tid;
  const atts=pendingAttachments.slice();
  if(sending||(!text && !atts.length)||!thread) return;
  sending=true; $("dock").setAttribute("aria-busy","true");
  let uploadedPaths=[];
  if(!isSteer && atts.length){
    for(const att of atts){
      const ur=await api("/v1/upload",{name:att.name,data_b64:att.data_b64}).catch(()=>null);
      const saved=ur?.ok?ur.data:null;
      if(saved?.path){ uploadedPaths.push(saved.path); }
      else {
        sending=false; $("dock").setAttribute("aria-busy","false");
        showToast(tr("Error al subir adjunto.","Attachment upload failed."),"warn");
        return;
      }
    }
  }
  const promptBody={id:genUuid(),thread,text:text||tr("Adjunto","Attachment")};
  if(uploadedPaths.length) promptBody.attachments=uploadedPaths;
  const r=await (isSteer?api("/v1/steer",{thread,text}):api("/v1/prompt",promptBody)).catch(()=>null);
  sending=false; $("dock").setAttribute("aria-busy","false");
  if(!token) return;
  if(!r?.ok){
    showToast(r?.status===429?tr("La cola está llena.","The queue is full."):tr("No se pudo confirmar el envío.","Delivery could not be confirmed."),"warn");
    return;
  }
  if(atts.length){ pendingAttachments=[]; renderPendingAttachments(); }
  if(thread===tid && input.value===draft){ input.value=""; updateComposerButtons(); }
  announce(isSteer?tr("Indicación enviada.","Guidance sent."):tr("Mensaje enviado.","Message sent."));
  setTimeout(()=>poll(true),350);
}
