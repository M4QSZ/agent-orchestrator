let previousChat=null;
function announceChatChanges(cur){
  const prev=previousChat, last=cur?.turns?.at(-1);
  const current=cur?{id:cur.id,running:Boolean(cur.running),queued:cur.queued||0,
    reply:last && !(last.user??last.is_user) && (last.text||last.error)?last.id:null}:null;
  previousChat=current;
  if(!current||prev?.id!==current.id||cur.needs_attention) return;
  if(prev.running && !current.running) return;
  const updates=[];
  if(current.running && !prev.running) updates.push(tr("Trabajando.","Working."));
  if(current.queued!==prev.queued) updates.push(current.queued?
    tr(current.queued+" en fila.",current.queued+" queued."):tr("Cola vacía.","Queue empty."));
  if(!current.running && current.reply && current.reply!==prev.reply)
    updates.push(last.error?tr("Error en la respuesta.","Reply failed."):tr("Nueva respuesta.","New reply."));
  if(updates.length) announce(updates.join(" "));
}

function updateText(id,text){ const el=$(id); if(el.textContent!==text) el.textContent=text; }

function checkTransitions(threads){
  const busyNow={}, attentionNow={};
  threads.forEach(t=>{
    const wasBusy=prevBusyByThread[t.id], nowBusy=Boolean(t.running);
    const prevAttn=prevAttnByThread[t.id]||"", nowAttn=t.needs_attention||"";
    const name=cleanThreadTitle(t.title,t.turns)||"Chat";
    if(nowAttn && nowAttn!==prevAttn){
      const isErr=/error|fallo/i.test(nowAttn);
      triggerAlert((isErr?tr("Error en ","Error in "):tr("Atención en ","Attention needed in "))+name, nowAttn, isErr?"err":"warn", t.id);
    } else if(wasBusy===true && !nowBusy){
      const lastAi=Array.isArray(t.turns)?[...t.turns].reverse().find(x=>!(x.user??x.is_user)):null;
      const snippet=String(lastAi?.text||"").split(/\r?\n/).map(s=>s.replace(/^[#>*\-\s`]+/,"").trim()).find(Boolean)||name;
      triggerAlert(tr("Chat completado · ","Chat complete · ")+name, snippet.slice(0,140), "", t.id);
    }
    busyNow[t.id]=nowBusy; attentionNow[t.id]=nowAttn;
  });
  prevBusyByThread=busyNow; prevAttnByThread=attentionNow;
}

function makeWorkingEq(color){
  const eq=document.createElement("span");
  eq.className="cockpit-eq";
  eq.style.color=color;
  eq.setAttribute("aria-hidden","true");
  eq.innerHTML="<i></i><i></i><i></i>";
  return eq;
}

function renderThreads(threads){
  const spBox=$("drawerSpaces");
  const spTrig=$("spaceTrigger");
  if(spTrig && !spTrig._bound){
    spTrig._bound=true;
    spTrig.onclick=()=>{
      if(!spBox) return;
      const open=spBox.classList.toggle("hide")===false;
      spTrig.setAttribute("aria-expanded",String(open));
    };
  }
  if(spBox){
    const spaces=(Array.isArray(state?.spaces) && state.spaces.length)?state.spaces:[
      {id:null,name:"Chat",mode:"chat"},
      {id:null,name:tr("Trabajo","Work"),mode:"work"},
      {id:null,name:tr("Código","Code"),mode:"code"},
      {id:null,name:tr("Estudio","Study"),mode:"study"},
    ];
    const activeSid=state?.active_space_id;
    const activeSp=spaces.find(sp=>sp.id!=null && activeSid!=null && sp.id===activeSid) || spaces[0];
    if($("activeSpaceLabel") && activeSp) $("activeSpaceLabel").textContent=activeSp.name;
    spBox.replaceChildren();
    spaces.forEach(sp=>{
      const btn=document.createElement("button");
      btn.type="button";
      const on=sp===activeSp;
      btn.className="drw-space-opt"+(on?" active":"");
      btn.setAttribute("role","menuitemradio");
      btn.setAttribute("aria-checked",String(on));
      const nm=document.createElement("span"); nm.textContent=sp.name;
      btn.appendChild(nm);
      if(on){ const chk=document.createElement("span"); chk.textContent="✓"; chk.style.color="var(--pri)"; btn.appendChild(chk); }
      btn.onclick=async ()=>{
        spBox.classList.add("hide");
        if(spTrig) spTrig.setAttribute("aria-expanded","false");
        const body={mode:sp.mode||"chat"};
        if(sp.id!=null) body.space_id=sp.id;
        try{ await api("/v1/space",body); await poll(true); }catch{}
      };
      spBox.appendChild(btn);
    });
  }
  const prof=state?.user_profile;
  if(prof){
    const nm=prof.display_name||prof.account_email||tr("Sesión Cockpit","Cockpit session");
    if($("sessionName")) $("sessionName").textContent=nm;
    if($("sessionSub")) $("sessionSub").textContent=prof.account_email||tr("PC conectada","Connected PC");
    if($("sessionAvatar") && nm) $("sessionAvatar").textContent=nm.trim().charAt(0).toUpperCase();
  }
  const q=drawerSearchQuery.trim().toLowerCase();
  const assistants=threads.filter(t=>Boolean(t.assistant)).sort((a,b)=>(Number(a.assistant_order)||0)-(Number(b.assistant_order)||0));
  const asstBox=$("drawerAssistants");
  const editable=Boolean(state?.assistant_editor);
  const matchingAsst=q?assistants.filter(t=>String(t.assistant||"").toLowerCase().includes(q)):assistants;
  asstBox.replaceChildren();
  if(matchingAsst.length || (editable && !q)){
    asstBox.classList.remove("hide");
    matchingAsst.forEach(a=>{
      const card=document.createElement("div");
      card.className="drw-asst-card"+(!pendingNewChat && a.id===tid?" active":"");
      const main=document.createElement("button"); main.type="button"; main.className="drw-asst-main";
      main.threadId=a.id; main.onclick=selectThread;
      const head=a.assistant_head||a.assistant_icon;
      if(head){
        const im=document.createElement("img"); im.src="data:image/png;base64,"+head; im.alt="";
        main.appendChild(im);
      } else {
        const sp=makeSvg("ic-sparkles"); sp.style.width="16px"; sp.style.height="16px"; sp.style.color="var(--pri)";
        main.appendChild(sp);
      }
      const nm=document.createElement("span"); nm.textContent=a.assistant||tr("Mascota","Mascot");
      main.appendChild(nm);
      card.appendChild(main);
      if(editable){
        const ed=document.createElement("button"); ed.type="button"; ed.className="drw-asst-act";
        ed.setAttribute("aria-label",tr("Editar mascota","Edit mascot"));
        ed.appendChild(makeSvg("ic-pencil")); ed.onclick=()=>openAssistantEditor(a.id);
        card.appendChild(ed);
      }
      asstBox.appendChild(card);
    });
    if(editable && !q){
      const add=document.createElement("button"); add.type="button"; add.className="drw-asst-card";
      add.style.cssText="width:100%;padding:8px 12px;gap:8px;cursor:pointer;color:var(--mut);font-size:13px;font-weight:600";
      const ps=makeSvg("ic-plus"); ps.style.width="14px"; ps.style.height="14px";
      add.append(ps, document.createTextNode(matchingAsst.length?tr("Añadir mascota","Add mascot"):tr("Crear mascota / asistente","Create mascot / assistant")));
      add.onclick=()=>openAssistantEditor(null);
      asstBox.appendChild(add);
    }
  } else {
    asstBox.classList.add("hide");
  }

  const list=$("drawerThreads");
  const runSec=$("drawerRunningSec"), runList=$("drawerRunning");
  const regular=threads.filter(t=>!t.assistant);
  const filtered=q?regular.filter(t=>(cleanThreadTitle(t.title,t.turns)+" "+(t.project||"")).toLowerCase().includes(q)):regular;
  const inProgress=filtered.filter(t=>Boolean(t.running) || Number(t.queued)>0);
  const inProgressIds=new Set(inProgress.map(t=>t.id));
  const rest=filtered.filter(t=>!inProgressIds.has(t.id));

  if(runSec && runList){
    runList.replaceChildren();
    if(inProgress.length){
      runSec.textContent=tr("En proceso · ","In progress · ")+inProgress.length;
      runSec.classList.remove("hide");
      runList.classList.remove("hide");
      inProgress.forEach(thread=>{
        const btn=document.createElement("button"); btn.type="button"; btn.className="drw-item"+(!pendingNewChat && thread.id===tid?" active":"");
        btn.threadId=thread.id; btn.onclick=selectThread;
        const b=resolveBrand(thread.provider,thread.model);
        const lbl=document.createElement("span"); lbl.textContent=cleanThreadTitle(thread.title,thread.turns)||"Chat";
        btn.append(lbl,makeWorkingEq(b.color));
        runList.appendChild(btn);
      });
    } else {
      runSec.classList.add("hide");
      runList.classList.add("hide");
    }
  }

  const available=new Map(Array.from(list.children,btn=>[btn.threadId,btn]));
  rest.forEach((thread,i)=>{
    const id=thread.id;
    let btn=available.get(id);
    if(!btn){
      btn=document.createElement("button"); btn.type="button"; btn.className="drw-item";
      btn.threadId=id;
      btn.labelSpan=document.createElement("span");
      btn.append(btn.labelSpan);
      btn.onclick=selectThread;
    }
    available.delete(id);
    const title=cleanThreadTitle(thread.title,thread.turns)||"Chat";
    if(btn.labelSpan.textContent!==title) btn.labelSpan.textContent=title;
    if(btn.classList.toggle("active",!pendingNewChat && id===tid)){
      if(!btn.hasAttribute("aria-current")) btn.setAttribute("aria-current","true");
    } else btn.removeAttribute("aria-current");
    const hasDot=btn.querySelector(".drw-dot");
    if(thread.needs_attention && !hasDot){
      const dot=document.createElement("i"); dot.className="drw-dot"; dot.style.background="var(--amb)";
      btn.appendChild(dot);
    } else if(!thread.needs_attention && hasDot) hasDot.remove();
    if(list.children[i]!==btn){
      const focused=btn===document.activeElement;
      list.insertBefore(btn,list.children[i]||null);
      if(focused) btn.focus({preventScroll:true});
    }
  });
  for(const btn of available.values()) btn.remove();
}

function selectThread(e){ pendingNewChat=false; stopPetWalk(); tid=e.currentTarget.threadId; closeDrawer(); setBarsHidden(false); render(); }

const turnFields=["id","user","is_user","text","error","model","provider","thinking","steps","tokens","status"];
function sameTurnContent(a,b){
  if(a===b) return true;
  if(!a||!b||turnFields.some(k=>a[k]!==b[k])) return false;
  const aa=Array.isArray(a.activity)?a.activity:[], ba=Array.isArray(b.activity)?b.activity:[];
  if(aa.length!==ba.length||aa.some((name,i)=>name!==ba[i])) return false;
  const aAtt=Array.isArray(a.attachments)?a.attachments:[], bAtt=Array.isArray(b.attachments)?b.attachments:[];
  if(aAtt.length!==bAtt.length) return false;
  const aFiles=Array.isArray(a.attachment_files)?a.attachment_files:[], bFiles=Array.isArray(b.attachment_files)?b.attachment_files:[];
  if(aFiles.length!==bFiles.length) return false;
  const af=Array.isArray(a.modified_files)?a.modified_files:[], bf=Array.isArray(b.modified_files)?b.modified_files:[];
  if(af.length!==bf.length) return false;
  for(let i=0;i<Math.min(af.length,6);i++){
    const x=af[i], y=bf[i];
    if(x.name!==y.name||x.dir!==y.dir||x.path!==y.path||x.stat!==y.stat||x.added!==y.added||x.removed!==y.removed||(x.diff_lines?.length||0)!==(y.diff_lines?.length||0)) return false;
  }
  return true;
}
