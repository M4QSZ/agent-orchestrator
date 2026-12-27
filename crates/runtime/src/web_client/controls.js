let composerExpanded=false, composerPointerInside=false, barsHidden=false, lastFeedScrollY=0, scrollHideAccum=0, ignoreFeedScrollUntil=0;
function syncChromeMetrics(){
  const shell=$("appShell"), top=$("topChrome"), dock=$("dock");
  if(!shell) return;
  const th=top&&!top.classList.contains("hide")?Math.ceil(top.getBoundingClientRect().height):0;
  const dh=dock&&!dock.classList.contains("hide")?Math.ceil(dock.getBoundingClientRect().height):0;
  if(th>0) shell.style.setProperty("--top-chrome-h",th+"px");
  if(dh>0){
    shell.style.setProperty("--dock-h",dh+"px");
    document.documentElement.style.setProperty("--dock-edge",(dh+10)+"px");
  }
}
if(typeof ResizeObserver==="function"){
  const ro=new ResizeObserver(syncChromeMetrics);
  ro.observe($("topChrome"));
  ro.observe($("dock"));
}
function setBarsHidden(hide){
  const approvalOpen=!$("approvalBar").classList.contains("hide");
  const next=Boolean(hide) && !composerExpanded && !approvalOpen && !drawer.open && !$("dock").contains(document.activeElement);
  if(barsHidden===next) return;
  barsHidden=next;
  $("appShell").classList.toggle("bars-hidden",next);
}
function setComposerExpanded(open){
  const hasText=$("txt").value.trim().length>0;
  const next=Boolean(open) || hasText;
  if(composerExpanded===next) return;
  composerExpanded=next;
  $("composerCard").classList.toggle("expanded",next);
  const extras=$("composerExtras");
  if(extras) extras.inert=!next;
  if(next) setBarsHidden(false);
  requestAnimationFrame(syncChromeMetrics);
}

let pendingAttachments=[];
function renderPendingAttachments(){
  const box=$("attachChips");
  if(!box) return;
  box.replaceChildren();
  if(!pendingAttachments.length){ box.classList.add("hide"); return; }
  pendingAttachments.forEach((att,idx)=>{
    const chip=document.createElement("span"); chip.className="attach-chip";
    const nm=document.createElement("span"); nm.textContent=att.name;
    const rm=document.createElement("button"); rm.type="button"; rm.textContent="×";
    rm.setAttribute("aria-label",tr("Quitar adjunto","Remove attachment"));
    rm.onclick=()=>{ pendingAttachments.splice(idx,1); renderPendingAttachments(); updateComposerButtons(); };
    chip.append(nm,rm);
    box.appendChild(chip);
  });
  box.classList.remove("hide");
}
function updateComposerButtons(){
  const hasText=$("txt").value.trim().length>0 || pendingAttachments.length>0;
  if(hasText && !composerExpanded) setComposerExpanded(true);
  const primary=$("primaryAction"), icon=$("primaryActionIcon");
  const inline=$("primaryInline"), inlineIcon=$("primaryInlineIcon");
  const showStop=busy && !hasText;
  const showSteer=busy && hasText;
  if(!showSteer && document.activeElement===$("steer")) $("txt").focus({preventScroll:true});
  $("steer").classList.toggle("hide",!showSteer);
  const label=showStop?tr("Detener","Stop"):hasText?tr("Enviar","Send"):tr("Dónde usar la voz en vivo","Where to use live voice");
  const svgMarkup=showStop?'<use href="#ic-stop"/>':hasText?'<use href="#ic-up"/>':'<use href="#ic-wave"/>';
  if(primary.title!==label){
    primary.className="dock-btn "+(showStop?"stop":"primary");
    icon.innerHTML=svgMarkup;
    primary.title=label;
    primary.setAttribute("aria-label",label);
  }
  if(inline && inline.title!==label){
    inline.className="dock-btn compact-primary "+(showStop?"stop":"primary");
    inlineIcon.innerHTML=svgMarkup;
    inline.title=label;
    inline.setAttribute("aria-label",label);
  }
}

let diffRequest=0;
async function loadDiff(){
  const current=++diffRequest;
  const body=$("diffBody"), meta=$("diffMeta");
  meta.textContent=tr("Cargando cambios…","Loading changes…"); body.textContent="";
  const cur=currentThread();
  const q=cur&&cur.project_path?"?project="+encodeURIComponent(cur.project_path):"";
  const r=await api("/v1/diff"+q,null,false).catch(()=>null);
  if(current!==diffRequest || !$("diffDialog").open) return;
  if(!r||!r.ok||!r.data){ meta.textContent=tr("No se pudo cargar /v1/diff","Could not load /v1/diff"); return; }
  const d=r.data, files=d.files||[], hunks=d.hunks||[];
  meta.textContent="";
  const br=document.createElement("span");
  br.textContent=(d.branch||"HEAD")+(d.base_branch?" → "+d.base_branch:"")+" · "+files.length+tr(" archivo(s) · ",files.length===1?" file · ":" files · ");
  const sAdd=document.createElement("span"); sAdd.className="stat-add"; sAdd.textContent="+"+(d.total_additions||0);
  const sp=document.createElement("span"); sp.textContent=" / ";
  const sDel=document.createElement("span"); sDel.className="stat-del"; sDel.textContent="-"+(d.total_deletions||0);
  meta.append(br,sAdd,sp,sDel);
  if(!files.length && !hunks.length){
    const empty=document.createElement("div"); empty.className="status-line";
    empty.textContent=tr("No hay cambios pendientes en este repositorio.","No pending changes in this repository.");
    body.appendChild(empty); return;
  }
  if(files.length){
    const fb=document.createElement("div"); fb.className="files-box";
    files.forEach(f=>{
      const row=document.createElement("div"); row.className="file-row";
      const badge=document.createElement("span"); badge.className="badge"; badge.textContent=f.section||f.status_code||"mod";
      const fp=document.createElement("span"); fp.className="file-path"; fp.textContent=f.path||"";
      const st=document.createElement("span"); st.style.flexShrink="0"; st.style.fontSize="11px";
      const a=document.createElement("span"); a.className="stat-add"; a.textContent="+"+(f.additions||0);
      const b=document.createElement("span"); b.className="stat-del"; b.style.marginLeft="6px"; b.textContent="-"+(f.deletions||0);
      st.append(a,b); row.append(badge,fp,st); fb.appendChild(row);
    });
    body.appendChild(fb);
  }
  hunks.forEach(h=>{
    const card=document.createElement("div"); card.className="hunk";
    const hdr=document.createElement("div"); hdr.className="hunk-hdr";
    const left=document.createElement("span"); left.textContent=(h.file||"")+"  "+(h.header||"");
    const right=document.createElement("span");
    const ha=document.createElement("span"); ha.className="stat-add"; ha.textContent="+"+(h.additions||0);
    const hd=document.createElement("span"); hd.className="stat-del"; hd.style.marginLeft="6px"; hd.textContent="-"+(h.deletions||0);
    right.append(ha,hd); hdr.append(left,right);
    const code=document.createElement("div"); code.className="hunk-code";
    (h.body_lines||[]).forEach(line=>{
      const l=document.createElement("div");
      l.className="dl "+(line.startsWith("+")?"add":line.startsWith("-")?"del":"ctx");
      l.textContent=line; code.appendChild(l);
    });
    card.append(hdr,code); body.appendChild(card);
  });
}

$("diffCloseBtn").onclick=()=>closeTopLayer($("diffDialog"));
$("diffDialog").addEventListener("close",()=>{
  diffRequest++;
  $("diffBody").replaceChildren();
  if(pendingToast){ const p=pendingToast; pendingToast=null; showToast(p.msg,p.tone); }
});
$("diffBtn").onclick=()=>{ closeTopLayer($("rightPanelDlg")); $("diffDialog").showModal(); loadDiff(); };
$("diffRefresh").onclick=()=>loadDiff();
$("newChatBtn").onclick=startNewChat;
$("newChatTopBtn").onclick=()=>{ closeTopLayer($("rightPanelDlg")); startNewChat(); };
$("petTopBtn").onclick=()=>{ const c=currentThread(); if(c) togglePetWalk(c); };
function openRightPanel(){
  const m=$("rpStatusMeta");
  if(m) m.textContent=$("sub")?.textContent||tr("Conectado","Connected");
  if(!$("rightPanelDlg").open) $("rightPanelDlg").showModal();
}
$("transportBtn").onclick=openRightPanel;
$("rpCloseBtn").onclick=()=>closeTopLayer($("rightPanelDlg"));
(function initPanelSwipeGestures(){
  let sx=0,sy=0,active=false;
  const appEl=$("appShell");
  if(appEl){
    appEl.addEventListener("touchstart",e=>{
      if(e.touches.length!==1 || !isPaired || drawer.open || $("rightPanelDlg").open) return;
      const t=e.target;
      if(t && t.closest && t.closest("pre,code,.running-strip,.drw-spaces,input,textarea")) return;
      sx=e.touches[0].clientX; sy=e.touches[0].clientY; active=true;
    },{passive:true});
    appEl.addEventListener("touchend",e=>{
      if(!active || !e.changedTouches.length) return;
      active=false;
      const dx=e.changedTouches[0].clientX-sx;
      const dy=e.changedTouches[0].clientY-sy;
      if(Math.abs(dx)>56 && Math.abs(dx)>Math.abs(dy)*1.45){
        if(dx>0) openDrawer();
        else openRightPanel();
      }
    },{passive:true});
  }
  const rp=$("rightPanelDlg");
  if(rp){
    let rsx=0,rsy=0,ra=false;
    rp.addEventListener("touchstart",e=>{
      if(e.touches.length!==1 || !rp.open) return;
      rsx=e.touches[0].clientX; rsy=e.touches[0].clientY; ra=true;
    },{passive:true});
    rp.addEventListener("touchend",e=>{
      if(!ra || !e.changedTouches.length) return;
      ra=false;
      const dx=e.changedTouches[0].clientX-rsx;
      const dy=e.changedTouches[0].clientY-rsy;
      if(dx>56 && Math.abs(dx)>Math.abs(dy)*1.45) closeTopLayer(rp);
    },{passive:true});
  }
})();
$("drawerSearchToggle").onclick=()=>{
  const w=$("drawerSearchWrap");
  if(!w) return;
  const open=w.classList.toggle("hide")===false;
  if(open){ $("drawerSearch")?.focus(); } else { drawerSearchQuery=""; if($("drawerSearch")) $("drawerSearch").value=""; render(); }
};
$("draftsBtn").onclick=()=>showToast(tr("El borrador actual se guarda automáticamente en el campo de mensaje.","Your current draft is auto-saved in the composer."));
$("sessionFootBtn").onclick=()=>{ closeDrawer(); $("rightPanelDlg").showModal(); };
(function initWallpaperWeb(){
  const KEY="cockpit_web_wallpaper_v1";
  function applyWp(dataUrl){
    const has=Boolean(dataUrl);
    document.body.classList.toggle("has-wp",has);
    $("appShell")?.classList.toggle("has-wp",has);
    if($("wpLayer")) $("wpLayer").style.backgroundImage=has?`url("${dataUrl}")`:"";
    $("wpClearBtn")?.classList.toggle("hide",!has);
  }
  function saveAndApplyWp(url){
    if(!url){ showToast(tr("No se pudo cargar la imagen","Couldn't load image"),"warn"); return; }
    try{ localStorage.setItem(KEY,url); }catch{}
    applyWp(url);
    closeDrawer();
    showToast(tr("Foto de fondo actualizada","Background photo updated"));
  }
  function normalizeWpFile(file, done){
    const reader=new FileReader();
    reader.onerror=()=>done("");
    reader.onload=()=>{
      const rawUrl=String(reader.result||"");
      if(!rawUrl){ done(""); return; }
      const img=new Image();
      img.onload=()=>{
        try{
          const maxDim=1600;
          let w=img.naturalWidth||img.width||0, h=img.naturalHeight||img.height||0;
          if(!w || !h){ done(rawUrl); return; }
          if(w>maxDim || h>maxDim){
            const s=maxDim/Math.max(w,h);
            w=Math.max(1,Math.round(w*s));
            h=Math.max(1,Math.round(h*s));
          }
          const c=document.createElement("canvas");
          c.width=w; c.height=h;
          const ctx=c.getContext("2d");
          if(!ctx){ done(rawUrl); return; }
          ctx.drawImage(img,0,0,w,h);
          const out=c.toDataURL("image/jpeg",0.84);
          done(out && out.startsWith("data:image/") ? out : rawUrl);
        }catch{ done(rawUrl); }
      };
      img.onerror=()=>done(rawUrl);
      img.src=rawUrl;
    };
    reader.readAsDataURL(file);
  }
  try{ applyWp(localStorage.getItem(KEY)||""); }catch{}
  $("wpClearBtn").onclick=()=>{ try{ localStorage.removeItem(KEY); }catch{} applyWp(""); showToast(tr("Foto de fondo eliminada","Background photo removed")); };
  $("wpInput").addEventListener("change",e=>{
    const file=e.target.files?.[0]; if(!file) return;
    normalizeWpFile(file, saveAndApplyWp);
    e.target.value="";
  });
})();
$("aiPill").onclick=openDrawer;
$("micBtn").onclick=()=>showToast(tr("El dictado está disponible en las apps de Android e iOS.","Dictation is available in the Android and iOS apps."));
$("bellBtn").onclick=()=>{
  if(!("Notification" in window)) return;
  if(Notification.permission==="granted"){ showToast(tr("Notificaciones ya activas","Notifications are already on")); return; }
  Notification.requestPermission().then(p=>{
    syncBellState();
    showToast(p==="granted"?tr("Notificaciones activadas","Notifications enabled"):tr("Permiso de notificaciones denegado","Notifications not allowed"), p==="granted"?"":"warn");
  }).catch(()=>{});
};
$("attnClose").onclick=()=>{
  const cur=currentThread();
  if(cur) dismissedAttnKey=cur.id+":"+(cur.needs_attention||"");
  $("attnBar").classList.add("hide");
  $("txt").focus({preventScroll:true});
};
