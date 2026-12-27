/* ---- Online Documents (Google Docs/Sheets/Slides/Drive, Figma, Notion, etc.) & /v1/file ---- */
const MD_LINK_SCAN_RE=/(!?)\[([^\]]{1,160})\]\((https?:\/\/[^)\s]+)\)/g;
const BARE_URL_SCAN_RE=/https?:\/\/[^\s<>()"'`]+/g;
function classifyOnlineDoc(rawUrl, explicitLabel){
  const clean=String(rawUrl||"").trim().replace(/[.,;:!?)\]]+$/,"");
  if(!/^https?:\/\//i.test(clean) || IMG_EXT_RE.test(clean)) return null;
  let u; try{ u=new URL(clean); }catch{ return null; }
  const host=u.hostname.toLowerCase().replace(/^www\./,"");
  const path=u.pathname.toLowerCase();
  const gId=prefix=>{ const m=new RegExp("/"+prefix+"/d/([A-Za-z0-9_-]{8,})").exec(u.pathname); return m?m[1]:null; };
  let service=tr("Enlace web","Web link"), badge="WEB", color="var(--sel)", embed=null;
  if(host==="docs.google.com" && path.includes("/document/")){
    const id=gId("document"); service="Google Docs"; badge="DOC"; color="#4285F4";
    if(id) embed="https://docs.google.com/document/d/"+id+"/preview";
  } else if(host==="docs.google.com" && path.includes("/spreadsheets/")){
    const id=gId("spreadsheets"); service="Google Sheets"; badge="XLS"; color="#0F9D58";
    if(id) embed="https://docs.google.com/spreadsheets/d/"+id+"/preview";
  } else if(host==="docs.google.com" && path.includes("/presentation/")){
    const id=gId("presentation"); service="Google Slides"; badge="PPT"; color="#F4B400";
    if(id) embed="https://docs.google.com/presentation/d/"+id+"/preview";
  } else if(host==="docs.google.com" && path.includes("/forms/")){
    service="Google Forms"; badge="FRM"; color="#7248B9";
  } else if(host==="drive.google.com"){
    const m=/\/file\/d\/([A-Za-z0-9_-]{8,})/.exec(u.pathname);
    service="Google Drive"; badge="DRV"; color="#1FA463";
    if(m) embed="https://drive.google.com/file/d/"+m[1]+"/preview";
  } else if(host==="figma.com"||host.endsWith(".figma.com")){
    service="Figma"; badge="FIG"; color="#A259FF";
    embed="https://www.figma.com/embed?embed_host=cockpit&url="+encodeURIComponent(clean);
  } else if(host==="notion.so"||host.endsWith(".notion.site")){
    service="Notion"; badge="NOT"; color="var(--fg)";
  } else if(host==="canva.com"||host.endsWith(".canva.com")){
    service="Canva"; badge="CNV"; color="#00C4CC";
  } else if(host==="onedrive.live.com"||host==="1drv.ms"||host.endsWith(".sharepoint.com")||host.endsWith(".office.com")||host.endsWith(".live.com")){
    service="Microsoft 365"; badge="DOC"; color="#0078D4";
  } else if(host==="dropbox.com"||host.endsWith(".dropbox.com")){
    service="Dropbox"; badge="DBX"; color="#0061FF";
  } else if(host==="github.com"||host==="gitlab.com"){
    service=host.startsWith("github")?"GitHub":"GitLab"; badge="GIT"; color="var(--fg)";
  } else if(path.endsWith(".pdf")){
    service="PDF"; badge="PDF"; color="#E5484D";
  }
  const seg=u.pathname.replace(/\/+$/,"").split("/").pop()||"";
  const fallback=(seg.length>2 && !/^(edit|view)$/i.test(seg))?decodeURIComponent(seg):host;
  const lbl=(explicitLabel&&explicitLabel.trim()&&explicitLabel.trim().toLowerCase()!==clean.toLowerCase())
    ?explicitLabel.trim():(badge!=="WEB"&&fallback===host?service:fallback);
  return {url:clean,label:lbl.slice(0,72),service,badge,color,host,embed};
}
function extractOnlineDocs(text){
  const s=String(text||"");
  if(!s.includes("http://")&&!s.includes("https://")) return [];
  const map=new Map(); let m;
  MD_LINK_SCAN_RE.lastIndex=0;
  while((m=MD_LINK_SCAN_RE.exec(s))!==null){
    if(m[1]==="!") continue;
    const d=classifyOnlineDoc(m[3],m[2]);
    if(d && !map.has(d.url)) map.set(d.url,d);
  }
  BARE_URL_SCAN_RE.lastIndex=0;
  while((m=BARE_URL_SCAN_RE.exec(s))!==null){
    const d=classifyOnlineDoc(m[0],null);
    if(d && !map.has(d.url)) map.set(d.url,d);
  }
  return Array.from(map.values()).sort((a,b)=>(a.badge==="WEB"?1:0)-(b.badge==="WEB"?1:0)).slice(0,5);
}

let activeDocBlobUrl=null;
function clearDocDialog(){
  if(activeDocBlobUrl){ URL.revokeObjectURL(activeDocBlobUrl); activeDocBlobUrl=null; }
  $("docBody").replaceChildren();
  $("docCopyBtn").classList.add("hide");
  $("docDownloadBtn").classList.add("hide");
  $("docExtLink").classList.add("hide");
}
$("docCloseBtn").onclick=()=>closeTopLayer($("docDialog"));
$("docDialog").addEventListener("close",()=>{
  clearDocDialog();
  if(pendingToast){ const p=pendingToast; pendingToast=null; showToast(p.msg,p.tone); }
});

function openOnlineDocModal(doc){
  clearDocDialog();
  $("docTitle").textContent=doc.label;
  $("docMeta").textContent=doc.service+" · "+doc.host;
  const ext=$("docExtLink"); ext.href=doc.url; ext.classList.remove("hide");
  const cp=$("docCopyBtn"); cp.classList.remove("hide");
  cp.onclick=()=>navigator.clipboard?.writeText(doc.url).then(()=>showToast(tr("Enlace copiado","Link copied"))).catch(()=>{});
  const frame=document.createElement("iframe");
  frame.className="doc-frame";
  frame.src=doc.embed||doc.url;
  frame.setAttribute("sandbox","allow-scripts allow-same-origin allow-forms allow-popups");
  frame.setAttribute("referrerpolicy","no-referrer");
  $("docBody").appendChild(frame);
  $("docDialog").showModal();
}

async function openRemoteFile(rawPath, displayName){
  if(!token||!rawPath) return;
  const name=displayName||shortFilename(rawPath,"document");
  clearDocDialog();
  $("docTitle").textContent=name;
  $("docMeta").textContent=tr("Cargando desde tu PC…","Loading from your PC…");
  $("docDialog").showModal();
  try{
    const r=await fetch(BASE+"/v1/file?path="+encodeURIComponent(rawPath),{
      headers:{"Authorization":"Bearer "+token}
    });
    if(!r.ok){
      $("docMeta").textContent=tr("Archivo no disponible o fuera del workspace","File unavailable or outside allowed workspace");
      return;
    }
    const ct=(r.headers.get("content-type")||"application/octet-stream").toLowerCase();
    const blob=await r.blob();
    activeDocBlobUrl=URL.createObjectURL(blob);
    $("docMeta").textContent=rawPath+(blob.size?" · "+formatFileSize(blob.size):"");
    const dl=$("docDownloadBtn"); dl.classList.remove("hide");
    dl.onclick=()=>{ triggerBlobDownload(activeDocBlobUrl, name); showToast(tr("Archivo guardado","File saved")); };
    const ext=name.split(".").pop().toLowerCase();
    const isText=(ct.startsWith("text/")||ct.includes("json")||ct.includes("xml")||
      /^(md|markdown|txt|json|csv|ya?ml|toml|rs|kt|swift|tsx?|jsx?|py|go|c|cpp|h|sh|ps1|sql|css|html?|log)$/.test(ext)) && blob.size<=512*1024;
    if(isText){
      const text=await blob.text();
      const cp=$("docCopyBtn"); cp.classList.remove("hide");
      cp.onclick=()=>navigator.clipboard?.writeText(text).then(()=>showToast(tr("Copiado","Copied"))).catch(()=>{});
      const pre=document.createElement("pre"); pre.className="doc-text-pre"; pre.textContent=text;
      $("docBody").appendChild(pre);
    } else if(ct.includes("pdf")||ext==="pdf"){
      const frame=document.createElement("iframe"); frame.className="doc-frame"; frame.src=activeDocBlobUrl;
      $("docBody").appendChild(frame);
    } else {
      const box=document.createElement("div");
      box.style.cssText="margin:auto;text-align:center;padding:24px;display:flex;flex-direction:column;align-items:center;gap:12px";
      const ico=makeSvg("ic-file-text"); ico.style.cssText="width:40px;height:40px;color:var(--mut)";
      const msg=document.createElement("p"); msg.style.cssText="font-size:13px;color:var(--mut)";
      msg.textContent=tr("Listo para descargar o abrir en tu dispositivo.","Ready to save or open on your device.");
      const btn=document.createElement("button"); btn.type="button"; btn.className="mini-btn";
      btn.style.cssText="background:var(--pri);color:var(--pri-fg);border-color:var(--pri);padding:10px 18px;border-radius:14px";
      btn.textContent=tr("Descargar ","Download ")+name;
      btn.onclick=()=>triggerBlobDownload(activeDocBlobUrl, name);
      box.append(ico,msg,btn);
      $("docBody").appendChild(box);
    }
  }catch{
    $("docMeta").textContent=tr("Error al cargar el archivo","Failed to load file");
  }
}

function appendOnlineDocCards(container, docs){
  if(!docs.length) return;
  const list=document.createElement("div"); list.className="doc-list";
  docs.forEach(doc=>{
    const card=document.createElement("div"); card.className="doc-card";
    const badge=document.createElement("span"); badge.className="doc-badge";
    badge.textContent=doc.badge; badge.style.color=doc.color;
    badge.style.background="color-mix(in srgb, "+doc.color+" 16%, transparent)";
    const main=document.createElement("a"); main.className="doc-main";
    main.href=doc.url; main.target="_blank"; main.rel="noopener noreferrer";
    const title=document.createElement("span"); title.className="doc-title"; title.textContent=doc.label;
    const sub=document.createElement("span"); sub.className="doc-sub"; sub.textContent=doc.service+" · "+doc.host;
    main.append(title,sub);
    const acts=document.createElement("div"); acts.className="doc-actions";
    if(doc.embed){
      const pv=document.createElement("button"); pv.type="button"; pv.className="doc-act";
      pv.setAttribute("aria-label",tr("Vista previa","Preview")); pv.title=tr("Vista previa en Cockpit","Preview in Cockpit");
      pv.appendChild(makeSvg("ic-globe")); pv.onclick=()=>openOnlineDocModal(doc);
      acts.appendChild(pv);
    }
    const sh=document.createElement("button"); sh.type="button"; sh.className="doc-act";
    sh.setAttribute("aria-label",tr("Compartir enlace","Share link"));
    sh.appendChild(makeSvg("ic-share"));
    sh.onclick=()=>{
      if(navigator.share) navigator.share({title:doc.label,url:doc.url}).catch(()=>{});
      else navigator.clipboard?.writeText(doc.url).then(()=>showToast(tr("Enlace copiado","Link copied"))).catch(()=>{});
    };
    const ext=document.createElement("a"); ext.className="doc-act"; ext.style.color="var(--fg)";
    ext.href=doc.url; ext.target="_blank"; ext.rel="noopener noreferrer";
    ext.setAttribute("aria-label",tr("Abrir documento","Open document"));
    ext.appendChild(makeSvg("ic-external"));
    acts.append(sh,ext);
    card.append(badge,main,acts);
    list.appendChild(card);
  });
  container.appendChild(list);
}
