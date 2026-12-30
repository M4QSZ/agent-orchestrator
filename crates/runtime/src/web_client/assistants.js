function stopPetWalk(){
  if(petWalkRaf){ cancelAnimationFrame(petWalkRaf); petWalkRaf=0; }
  petWalkThread="";
  const w=$("petWalker");
  if(w) w.classList.add("hide");
}

function togglePetWalk(thread){
  if(!thread || !thread.assistant) return;
  if(petWalkRaf && petWalkThread===thread.id){ stopPetWalk(); return; }
  stopPetWalk();
  const stride=thread.assistant_stride;
  const fallback=thread.assistant_icon||thread.assistant_head;
  if(!stride && !fallback) return;
  const walker=$("petWalker"), inner=$("petWalkerInner");
  petWalkThread=thread.id;
  petWalkStart=performance.now();
  walker.classList.remove("hide");
  if(stride){
    inner.style.backgroundImage="url(data:image/png;base64,"+stride+")";
    inner.style.backgroundSize="192px 48px";
  } else {
    inner.style.backgroundImage="url(data:image/png;base64,"+fallback+")";
    inner.style.backgroundSize="48px 48px";
    inner.style.backgroundPosition="0 0";
  }
  const appEl=document.querySelector(".app");
  const step=(now)=>{
    if(!petWalkThread || petWalkThread!==tid){ stopPetWalk(); return; }
    const elapsed=now-petWalkStart;
    const span=Math.max(0,(appEl?.clientWidth||360)-56);
    const cycle=(elapsed%16000)/8000;
    const dir=cycle<=1?1:-1;
    const prog=cycle<=1?cycle:(2-cycle);
    const x=4+prog*span;
    const bob=stride?0:Math.sin(elapsed/150)*3;
    walker.style.transform=`translate3d(${x.toFixed(1)}px,${bob.toFixed(1)}px,0) scaleX(${dir})`;
    if(stride){
      const frame=Math.floor(elapsed/125)%4;
      inner.style.backgroundPosition=(-frame*48)+"px 0px";
    }
    petWalkRaf=requestAnimationFrame(step);
  };
  petWalkRaf=requestAnimationFrame(step);
}

let asstEditorState=null;
$("asstCloseBtn").onclick=()=>closeTopLayer($("assistantDialog"));
$("assistantDialog").addEventListener("close",()=>{
  asstEditorState=null;
  $("asstDlgBody").replaceChildren();
  if(pendingToast){ const p=pendingToast; pendingToast=null; showToast(p.msg,p.tone); }
});
async function openAssistantEditor(threadId){
  closeDrawer();
  const dlg=$("assistantDialog"), body=$("asstDlgBody"), meta=$("asstDlgMeta");
  $("asstDlgTitle").textContent=threadId?tr("Editar mascota","Edit mascot"):tr("Nueva mascota","New mascot");
  meta.textContent=tr("Cargando catálogo…","Loading catalog…");
  body.replaceChildren();
  dlg.showModal();
  const req=threadId?{op:"catalog",thread:threadId}:{op:"catalog"};
  const r=await api("/v1/assistant",req).catch(()=>null);
  if(!dlg.open) return;
  if(!r||!r.ok||!r.data){
    meta.textContent=r?.status===403?tr("Solo dispositivos de confianza pueden editar mascotas.","Only trusted devices can edit mascots."):tr("No se pudo cargar el editor de mascotas.","Could not load mascot editor.");
    return;
  }
  const d=r.data;
  const rawPet=String(d.pet||"beta:0:0:"+(d.color||"5984ff"));
  const parts=rawPet.split(":");
  const kind=(parts[0]==="simple"||parts[0]==="glass"||parts[0]==="beta")?parts[0]:"beta";
  asstEditorState={
    thread:threadId||genUuid(),
    create:!threadId,
    rev:String(d.rev||""),
    name:String(d.name||""),
    pet:String(d.pet||""),
    kind,
    shape:Number(parts[1])||0,
    eyes:Number(parts[2])||0,
    color:String(d.color||"5984ff"),
    removable:Boolean(d.removable),
    shapes:Array.isArray(d.shapes)?d.shapes:[],
    eyesList:Array.isArray(d.eyes)?d.eyes:[],
    colors:Array.isArray(d.colors)?d.colors:[]
  };
  meta.textContent=tr("Personaliza tu mascota interactiva","Customize your interactive mascot");

  const pvWrap=document.createElement("div"); pvWrap.className="asst-preview-wrap";
  const pvImg=document.createElement("img"); pvImg.className="asst-preview-img";
  const firstImg=asstEditorState.shapes[asstEditorState.shape]?.image||asstEditorState.shapes[0]?.image||"";
  if(firstImg) pvImg.src="data:image/png;base64,"+firstImg;
  const nameIn=document.createElement("input"); nameIn.className="pair-in"; nameIn.maxLength=40;
  nameIn.placeholder=tr("Nombre de la mascota (ej. Pit)","Mascot name (e.g. Pit)");
  nameIn.value=asstEditorState.name;
  nameIn.oninput=()=>{ asstEditorState.name=nameIn.value; };
  pvWrap.append(pvImg,nameIn);
  body.appendChild(pvWrap);

  const designToken=()=>asstEditorState.pet?`${asstEditorState.kind}:${asstEditorState.shape}:${asstEditorState.eyes}:${asstEditorState.color}`:"";
  let pvSeq=0;
  async function refreshPreview(){
    const seq=++pvSeq;
    const pr=await api("/v1/assistant",{op:"preview",pet:designToken(),color:asstEditorState.color}).catch(()=>null);
    if(seq===pvSeq && pr?.ok && pr.data?.image) pvImg.src="data:image/png;base64,"+pr.data.image;
  }

  const addGrid=(title,items,getSel,onPick)=>{
    if(!items.length) return;
    const h=document.createElement("div"); h.className="drw-sec"; h.style.paddingLeft="0"; h.textContent=title;
    const g=document.createElement("div"); g.className="asst-grid";
    const btns=[];
    items.forEach((it,idx)=>{
      const b=document.createElement("button"); b.type="button"; b.className="asst-tile"+(getSel(idx)?" sel":"");
      b.title=it.label||"";
      if(it.image){ const im=document.createElement("img"); im.src="data:image/png;base64,"+it.image; im.alt=it.label||""; b.appendChild(im); }
      b.onclick=()=>{ onPick(idx); btns.forEach((x,j)=>x.classList.toggle("sel",getSel(j))); refreshPreview(); };
      btns.push(b); g.appendChild(b);
    });
    body.append(h,g);
  };
  addGrid(tr("Forma","Shape"),asstEditorState.shapes,i=>asstEditorState.kind==="simple"&&asstEditorState.shape===i,i=>{ asstEditorState.kind="simple"; asstEditorState.shape=i; if(!asstEditorState.pet) asstEditorState.pet="simple:"; });
  addGrid(tr("Mirada","Eyes"),asstEditorState.eyesList,i=>asstEditorState.kind==="simple"&&asstEditorState.eyes===i,i=>{ asstEditorState.kind="simple"; asstEditorState.eyes=i; if(!asstEditorState.pet) asstEditorState.pet="simple:"; });
  if(asstEditorState.colors.length){
    const ch=document.createElement("div"); ch.className="drw-sec"; ch.style.paddingLeft="0"; ch.textContent=tr("Color","Color");
    const cg=document.createElement("div"); cg.className="asst-grid";
    const cBtns=[];
    asstEditorState.colors.forEach(hex=>{
      const b=document.createElement("button"); b.type="button"; b.className="asst-swatch"+(asstEditorState.color===hex?" sel":"");
      b.style.background="#"+hex; b.setAttribute("aria-label","#"+hex);
      b.onclick=()=>{ asstEditorState.color=hex; cBtns.forEach(x=>x.classList.toggle("sel",x===b)); refreshPreview(); };
      cBtns.push(b); cg.appendChild(b);
    });
    body.append(ch,cg);
  }
  if(asstEditorState.removable){
    const del=document.createElement("button"); del.type="button"; del.className="drw-item"; del.style.color="var(--red)";
    del.textContent=tr("Eliminar mascota","Delete mascot");
    del.onclick=async()=>{
      const rr=await api("/v1/assistant",{op:"remove",thread:asstEditorState.thread,rev:asstEditorState.rev,confirmed:true}).catch(()=>null);
      if(rr?.ok){ closeTopLayer(dlg); showToast(tr("Mascota eliminada","Mascot removed")); poll(true); }
      else showToast(rr?.data?.error||tr("No se pudo eliminar","Could not delete"),"warn");
    };
    body.appendChild(del);
  }
  refreshPreview();
}
$("asstSaveBtn").onclick=async()=>{
  if(!asstEditorState) return;
  const clean=asstEditorState.name.trim();
  if(!clean){ showToast(tr("Escribe un nombre para la mascota.","Enter a name for the mascot."),"warn"); return; }
  const tokenPet=asstEditorState.pet?`${asstEditorState.kind}:${asstEditorState.shape}:${asstEditorState.eyes}:${asstEditorState.color}`:"";
  const r=await api("/v1/assistant",{
    op:"save",thread:asstEditorState.thread,create:asstEditorState.create,
    rev:asstEditorState.rev,name:clean,pet:tokenPet,color:asstEditorState.color
  }).catch(()=>null);
  if(r?.ok){
    pendingNewChat=false;
    if(r.data?.thread) tid=String(r.data.thread);
    closeTopLayer($("assistantDialog"));
    showToast(tr("Mascota guardada","Mascot saved"));
    poll(true);
  } else {
    showToast(r?.data?.error||tr("No se pudo guardar la mascota.","Could not save mascot."),"warn");
  }
};
