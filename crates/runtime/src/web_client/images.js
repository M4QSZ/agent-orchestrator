/* ---- Images (inline + Save/Download + Web Share + Zoomable Lightbox) ---- */
const IMG_EXT_RE=/\.(png|jpe?g|webp|gif|bmp|svg|avif|heic)(\?.*)?$/i;
const MD_IMG_RE=/!\[[^\]]*\]\(([^)]+)\)/g;
function extractImagePaths(text, attachments, modifiedFiles){
  const out=[], seen=new Set();
  const add=raw=>{
    const p=String(raw||"").trim();
    if(p && IMG_EXT_RE.test(p) && !seen.has(p)){ seen.add(p); out.push(p); }
  };
  if(Array.isArray(attachments)) attachments.forEach(add);
  if(Array.isArray(modifiedFiles)) modifiedFiles.forEach(mf=>add(mf?.path));
  let m; MD_IMG_RE.lastIndex=0;
  while((m=MD_IMG_RE.exec(String(text||"")))!==null) add(m[1]);
  return out.slice(0,4);
}
function shortFilename(raw, fallback){
  const clean=String(raw||"").split("?")[0].split(/[\\/]/).pop();
  return clean||fallback;
}
async function loadImageEntry(rawPath){
  if(imageBlobCache.has(rawPath)) return imageBlobCache.get(rawPath);
  const isHttps=/^https:\/\//i.test(rawPath);
  if(isHttps){
    const entry={src:rawPath, blob:null, blobUrl:null, name:shortFilename(rawPath,"image.png"), isHttps:true};
    imageBlobCache.set(rawPath, entry);
    return entry;
  }
  const r=await fetch(BASE+"/v1/attachment?path="+encodeURIComponent(rawPath),{
    headers:{"Authorization":"Bearer "+token}
  });
  if(!r.ok) return null;
  const blob=await r.blob();
  const blobUrl=URL.createObjectURL(blob);
  const entry={src:blobUrl, blob, blobUrl, name:shortFilename(rawPath,"image.png"), isHttps:false};
  imageBlobCache.set(rawPath, entry);
  return entry;
}
function triggerBlobDownload(blobUrl, filename){
  const a=document.createElement("a");
  a.href=blobUrl; a.download=filename; a.rel="noopener";
  document.body.appendChild(a); a.click(); a.remove();
}
async function saveImageEntry(entry){
  if(!entry) return;
  if(entry.blobUrl){
    triggerBlobDownload(entry.blobUrl, entry.name);
    showToast(tr("Imagen guardada","Image saved"));
    return;
  }
  try{
    const r=await fetch(entry.src);
    if(r.ok){
      const b=await r.blob();
      const u=URL.createObjectURL(b);
      triggerBlobDownload(u, entry.name);
      setTimeout(()=>URL.revokeObjectURL(u),4000);
      showToast(tr("Imagen guardada","Image saved"));
      return;
    }
  }catch{}
  window.open(entry.src,"_blank","noopener,noreferrer");
}
async function shareImageEntry(entry){
  if(!entry) return;
  try{
    if(entry.blob && navigator.canShare){
      const file=new File([entry.blob], entry.name, {type:entry.blob.type||"image/png"});
      if(navigator.canShare({files:[file]})){
        await navigator.share({files:[file], title:entry.name});
        return;
      }
    }
    if(entry.isHttps && navigator.share){
      await navigator.share({title:entry.name, url:entry.src});
      return;
    }
  }catch(e){
    if(e?.name==="AbortError") return;
  }
  await saveImageEntry(entry);
}

let activeLightboxEntry=null;
function openImageLightbox(entry){
  activeLightboxEntry=entry;
  $("lbTitle").textContent=entry.name;
  const img=$("lbImg");
  img.classList.remove("zoomed");
  img.src=entry.src; img.alt=entry.name;
  $("lightboxDialog").showModal();
}
$("lbImg").onclick=()=>$("lbImg").classList.toggle("zoomed");
$("lbSaveBtn").onclick=()=>saveImageEntry(activeLightboxEntry);
$("lbShareBtn").onclick=()=>shareImageEntry(activeLightboxEntry);
$("lbCloseBtn").onclick=()=>closeTopLayer($("lightboxDialog"));
$("lightboxDialog").addEventListener("close",()=>{
  if(pendingToast){ const p=pendingToast; pendingToast=null; showToast(p.msg,p.tone); }
});

function appendInlineImages(container, paths){
  if(!paths.length) return;
  const list=document.createElement("div"); list.className="img-list";
  paths.forEach(rawPath=>{
    const card=document.createElement("div"); card.className="img-card";
    const btn=document.createElement("button"); btn.type="button"; btn.className="img-card-btn";
    btn.setAttribute("aria-label",tr("Ampliar imagen","Expand image"));
    const img=document.createElement("img"); img.loading="lazy"; img.referrerPolicy="no-referrer";
    const bar=document.createElement("div"); bar.className="img-card-bar";
    const nm=document.createElement("span"); nm.className="img-card-name"; nm.textContent=shortFilename(rawPath,tr("Imagen","Image"));
    const saveBtn=document.createElement("button"); saveBtn.type="button"; saveBtn.className="img-act";
    saveBtn.setAttribute("aria-label",tr("Guardar imagen","Save image")); saveBtn.appendChild(makeSvg("ic-download"));
    const shareBtn=document.createElement("button"); shareBtn.type="button"; shareBtn.className="img-act";
    shareBtn.setAttribute("aria-label",tr("Compartir imagen","Share image")); shareBtn.appendChild(makeSvg("ic-share"));
    bar.append(nm,saveBtn,shareBtn);
    btn.appendChild(img); card.append(btn,bar); list.appendChild(card);

    loadImageEntry(rawPath).then(entry=>{
      if(!entry){ card.remove(); return; }
      img.src=entry.src; img.alt=entry.name;
      btn.onclick=()=>openImageLightbox(entry);
      saveBtn.onclick=()=>saveImageEntry(entry);
      shareBtn.onclick=()=>shareImageEntry(entry);
    }).catch(()=>card.remove());
  });
  container.appendChild(list);
}
