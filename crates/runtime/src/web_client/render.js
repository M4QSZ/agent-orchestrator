function render(){
  if(!state) return;
  if(themePref==="sync" && state.theme && state.theme.id){
    applyTheme(state.theme.id, Boolean(state.theme.monochrome_accent), state.theme.glass!==false, state.theme.glass_opacity_pct||55);
  }
  const threads=state.threads||[];
  checkTransitions(threads);
  if(pendingNewChat && threads.some(t=>t.id===tid)) pendingNewChat=false;
  if(!pendingNewChat && !threads.some(t=>t.id===tid)) tid=threads.find(t=>t.id===(state.active||state.active_thread))?.id||threads[0]?.id||"";
  const cur=currentThread();
  busy=Boolean(cur&&cur.running);
  announceChatChanges(cur);

  const petBtn=$("petTopBtn"), petImg=$("petTopImg");
  const petSrc=cur&&cur.assistant?(cur.assistant_icon||cur.assistant_head):"";
  if(petSrc){
    const uri="data:image/png;base64,"+petSrc;
    if(petImg.src!==uri) petImg.src=uri;
    petBtn.setAttribute("aria-label",tr("Jugar con ","Play with ")+cur.assistant);
    petBtn.classList.remove("hide");
  } else {
    petBtn.classList.add("hide");
    if(petWalkThread) stopPetWalk();
  }

  updateText("host",pendingNewChat?tr("Chat nuevo","New chat"):((cur&&(cur.assistant||cleanThreadTitle(cur.title,cur.turns)))||state.host||"Cockpit"));
  const subParts=[];
  if(cur&&cur.project) subParts.push(cur.project);
  else if(state.host) subParts.push(state.host);
  if(busy) subParts.push(tr("Trabajando…","Working…"));
  if(cur&&cur.queued) subParts.push(cur.queued+tr(" en fila"," queued"));
  updateText("sub",subParts.join(" · "));
  $("sub").classList.toggle("hide",subParts.length===0);
  const activeBrand=resolveBrand(cur&&cur.provider, state.active_model||(cur&&cur.model));
  const hdrEq=$("headerEq");
  if(hdrEq){ hdrEq.classList.toggle("hide",!busy); hdrEq.style.color=activeBrand.color; }
  const is4g=/4g|relay/i.test(state.host||"");
  const signal=$("transportSvg").firstElementChild, icon=is4g?"#ic-signal":"#ic-wifi";
  if(signal.getAttribute("href")!==icon) signal.setAttribute("href",icon);

  if(drawer.open) renderThreads(threads);

  // Top strip of in-progress chats (shown when any background/multiple chats are running or queued)
  const runStrip=$("runningStrip");
  if(runStrip){
    const runningAll=threads.filter(t=>Boolean(t.running) || Number(t.queued)>0);
    const showStrip=runningAll.length>0 && (pendingNewChat || runningAll.some(t=>t.id!==tid) || runningAll.length>1);
    runStrip.classList.toggle("hide",!showStrip);
    runStrip.replaceChildren();
    if(showStrip){
      runningAll.slice(0,8).forEach(t=>{
        const pill=document.createElement("button"); pill.type="button";
        pill.className="run-pill"+(!pendingNewChat && t.id===tid?" active":"");
        pill.threadId=t.id; pill.onclick=selectThread;
        const b=resolveBrand(t.provider,t.model);
        const eq=document.createElement("span"); eq.className="cockpit-eq"; eq.style.color=b.color; eq.setAttribute("aria-hidden","true");
        eq.innerHTML="<i></i><i></i><i></i>";
        const ttl=document.createElement("span"); ttl.className="run-pill-title";
        ttl.textContent=t.assistant||cleanThreadTitle(t.title,t.turns)||"Chat";
        pill.appendChild(ttl);
        if(!t.running && t.queued>0){
          const qTag=document.createElement("span"); qTag.className="run-pill-tag";
          qTag.textContent=t.queued+tr(" fila"," q");
          pill.appendChild(qTag);
        }
        pill.appendChild(eq);
        runStrip.appendChild(pill);
      });
    }
  }

  const rawModelPill=(state.active_model||(cur&&cur.model))||"";
  updateText("aiPillLabel",rawModelPill?shortModel(rawModelPill):"Auto");
  const pillSvg=$("aiPill").querySelector("svg:first-child");
  if(pillSvg){
    pillSvg.style.color=activeBrand.color;
    const useEl=pillSvg.firstElementChild;
    if(useEl && useEl.getAttribute("href")!=="#"+activeBrand.icon) useEl.setAttribute("href","#"+activeBrand.icon);
  }
  if(state.pace){ updateText("aiPillPace",state.pace); $("aiPillPace").classList.remove("hide"); }
  else { $("aiPillPace").classList.add("hide"); }
  updateComposerButtons();

  const approvals=Array.isArray(state.pending_approvals)?state.pending_approvals:[];
  const ab=$("approvalBar");
  if(approvals.length){
    const ap=approvals[0];
    ab.classList.remove("hide");
    ab.classList.toggle("err",ap.risk==="high");
    const risk=ap.risk==="high"?tr("ALTO RIESGO","HIGH RISK"):tr("MEDIO","MEDIUM");
    updateText("approvalTitle",tr("Aprobar comando (","Approve command (")+risk+")"+(approvals.length>1?" · "+approvals.length+tr(" pendientes"," pending"):""));
    updateText("approvalMeta",[ap.engine,ap.reason].filter(Boolean).join(" · "));
    updateText("approvalCmd",ap.command||"");
    const sendDec=async(dec)=>{ await api("/v1/approvals/decide",{id:ap.id,decision:dec}); await poll(true); };
    $("approvalAllow").onclick=()=>sendDec("allow_once");
    $("approvalSession").onclick=()=>sendDec("allow_session");
    $("approvalDeny").onclick=()=>sendDec("deny");
  } else { ab.classList.add("hide"); }

  const attn=cur&&cur.needs_attention||"";
  const attnKey=cur?(cur.id+":"+attn):"";
  const showAttn=Boolean(attn) && attnKey!==dismissedAttnKey;
  $("attnBar").classList.toggle("hide",!showAttn);
  $("attnBar").classList.toggle("err",/error|fallo/i.test(attn));
  if(showAttn) updateText("attnText",tr("Requiere atención (","Attention needed (")+(cur.title||"Chat")+"). "+attn);

  const f=$("feed"), fl=$("feedList"); const atBot=f.scrollHeight-f.scrollTop-f.clientHeight<60;
  const threadSwitched=f.dataset.thread!==tid;
  if(threadSwitched){ fl.textContent=""; f.dataset.thread=tid; setBarsHidden(false); }
  const turns=(cur&&cur.turns)||[];
  if(!turns.length){
    const empKey=(pendingNewChat?"new":(cur?.assistant||"empty"))+":"+(petSrc?petSrc.length:0);
    if(fl.querySelector(".empty-chat") && fl.dataset.emptyKey===empKey){ syncChromeMetrics(); return; }
    fl.textContent="";
    fl.dataset.emptyKey=empKey;
    const emp=document.createElement("div"); emp.className="empty-chat";
    if(petSrc && cur?.assistant){
      const pim=document.createElement("img"); pim.className="empty-pet-img";
      pim.src="data:image/png;base64,"+petSrc; pim.alt=cur.assistant;
      pim.onclick=()=>togglePetWalk(cur);
      emp.appendChild(pim);
      const h2=document.createElement("h2"); h2.textContent=cur.assistant;
      const p=document.createElement("p"); p.textContent=tr("Toca a tu mascota para jugar o escribe abajo.","Tap your mascot to play or write below.");
      emp.append(h2,p);
    } else {
      emp.appendChild(makeSvg("ic-logo"));
      const h2=document.createElement("h2"); h2.textContent=pendingNewChat?tr("¿En qué te ayudo?","How can I help?"):tr("Listo para empezar","Ready to start");
      const p=document.createElement("p"); p.textContent=tr("Escribe abajo o abre el panel para ver tus chats.","Write below or open the sidebar to see your chats.");
      emp.append(h2,p);
    }
    fl.appendChild(emp);
  } else {
    const visibleTurns=turns.slice(-30);
    const retained=new Map(visibleTurns.map(m=>[m.id,null]));
    for(const node of Array.from(fl.children)){
      if(node.turnId && retained.has(node.turnId)) retained.set(node.turnId,node);
      else node.remove();
    }
    visibleTurns.forEach((m,idx)=>{
      const isLast=idx===visibleTurns.length-1;
      const isUser=Boolean(m.user ?? m.is_user);
      const old=retained.get(m.id), running=isLast && busy;
      if(old && old!==fl.children[idx]){
        const focused=old.contains(document.activeElement)?document.activeElement:null;
        fl.insertBefore(old,fl.children[idx]||null);
        if(focused) focused.focus({preventScroll:true});
      }
      if(old?.turnRunning===running && sameTurnContent(old.turn,m)){ old.turn=m; return; }
      const sameTurn=old && old.turnId===m.id;
      const wasExpanded=sameTurn && old.querySelector(".a-steps[aria-expanded=true]");
      const focusIndex=sameTurn?Array.from(old.querySelectorAll("button")).indexOf(document.activeElement):-1;
      function insertTurn(node){
        node.turnId=m.id; node.turn=m; node.turnRunning=running;
        if(sameTurn) old.replaceWith(node); else fl.insertBefore(node,fl.children[idx]||null);
        if(focusIndex>=0) (node.querySelectorAll("button")[focusIndex]||f).focus({preventScroll:true});
      }
      if(isUser){
        const w=document.createElement("div"); w.className="u-wrap";
        w.setAttribute("role","group"); w.setAttribute("aria-label",tr("Tú","You"));
        const cleanUserText=stripRemotePrefix(m.text||"");
        const b=document.createElement("div"); b.className="u-bubble";
        appendInlineFormatted(b, cleanUserText);
        w.appendChild(b);
        if(Array.isArray(m.attachment_files) && m.attachment_files.length){
          const nonImg=m.attachment_files.filter(af=>af && !af.is_image && (af.path||af.name));
          if(nonImg.length){
            const chips=document.createElement("div"); chips.className="att-chips";
            nonImg.slice(0,6).forEach(af=>{
              const chip=document.createElement("button"); chip.type="button"; chip.className="att-chip";
              chip.appendChild(makeSvg("ic-file-text"));
              const sz=formatFileSize(af.size_bytes);
              const nm=af.name||shortFilename(af.path,"file");
              chip.appendChild(document.createTextNode(sz?nm+" · "+sz:nm));
              if(af.path) chip.onclick=()=>openRemoteFile(af.path, nm);
              chips.appendChild(chip);
            });
            w.appendChild(chips);
          }
        }
        const imgs=extractImagePaths(cleanUserText, m.attachments, null);
        if(imgs.length) appendInlineImages(w, imgs);
        const docs=extractOnlineDocs(cleanUserText);
        if(docs.length) appendOnlineDocCards(w, docs);
        insertTurn(w);
      } else {
        const card=document.createElement("article"); card.className="a-turn";
        card.setAttribute("aria-label",tr("Respuesta del agente","Agent reply"));
        const brand=resolveBrand(m.provider, m.model);
        if(m.model){
          const meta=document.createElement("div"); meta.className="a-meta";
          const bSvg=makeSvg(brand.icon);
          bSvg.style.width="15px"; bSvg.style.height="15px"; bSvg.style.color=brand.color;
          meta.appendChild(bSvg);
          const lbl=document.createElement("span"); lbl.style.color="var(--fg)"; lbl.textContent=shortModel(m.model);
          meta.appendChild(lbl);
          if(running){
            const orb=document.createElement("span"); orb.className="cockpit-orbital"; orb.style.color=brand.color; orb.setAttribute("aria-hidden","true");
            meta.appendChild(orb);
          }
          card.appendChild(meta);
        }
        const imgs=extractImagePaths(m.text, m.attachments, m.modified_files);
        if(imgs.length) appendInlineImages(card, imgs);

        const detail=m.thinking || (Array.isArray(m.activity)?m.activity.join("\n"):"");
        if(m.steps>0 || detail){
          const btn=document.createElement(detail?"button":"span");
          btn.className="a-steps";
          const parts=[];
          if(m.steps>0) parts.push(m.steps===1?tr("1 paso","1 step"):m.steps+tr(" pasos"," steps"));
          else parts.push(tr("Actividad","Activity"));
          if(m.tokens>0) parts.push(m.tokens>=1000?(m.tokens/1000).toFixed(1)+"k tok":m.tokens+" tok");
          const sp=document.createElement("span"); sp.textContent=parts.join(" · ");
          card.appendChild(btn);
          if(detail){
            btn.type="button";
            const chev=makeSvg("ic-chev-r");
            const th=document.createElement("div"); th.className="a-think"; th.textContent=detail;
            th.id="activity-"+(m.id||idx);
            btn.setAttribute("aria-controls",th.id);
            const expand=open=>{ th.classList.toggle("hide",!open); btn.setAttribute("aria-expanded",String(open)); };
            expand(Boolean(wasExpanded));
            btn.onclick=()=>expand(th.classList.contains("hide"));
            btn.appendChild(chev); card.appendChild(th);
          }
          btn.appendChild(sp);
        }
        if(m.text){
          renderMarkdownBlocks(card, m.text);
          const docs=extractOnlineDocs(m.text);
          if(docs.length) appendOnlineDocCards(card, docs);
          if(running){
            const liveStep=(m.status&&String(m.status).trim())||(Array.isArray(m.activity)&&m.activity.length?m.activity[m.activity.length-1]:"")||tr("Trabajando…","Working…");
            const lp=document.createElement("div"); lp.className="live-pill";
            const rp=document.createElement("span"); rp.className="cockpit-ripple"; rp.style.color=brand.color; rp.setAttribute("aria-hidden","true");
            const lt=document.createElement("span"); lt.textContent=liveStep;
            lp.append(rp,lt); card.appendChild(lp);
          } else {
            const act=document.createElement("div"); act.className="turn-actions";
            const cp=document.createElement("button"); cp.type="button"; cp.className="turn-act-btn";
            cp.append(makeSvg("ic-copy"), document.createTextNode(tr("Copiar","Copy")));
            cp.onclick=()=>navigator.clipboard?.writeText(m.text).then(()=>showToast(tr("Copiado","Copied"))).catch(()=>{});
            const sh=document.createElement("button"); sh.type="button"; sh.className="turn-act-btn";
            sh.append(makeSvg("ic-share"), document.createTextNode(tr("Compartir","Share")));
            sh.onclick=()=>{
              if(navigator.share) navigator.share({text:m.text}).catch(()=>{});
              else navigator.clipboard?.writeText(m.text).then(()=>showToast(tr("Copiado para compartir","Copied to share"))).catch(()=>{});
            };
            act.append(cp,sh); card.appendChild(act);
          }
        } else if(!m.error){
          const stText=(m.status&&String(m.status).trim())||(running?tr("Pensando…","Thinking…"):"");
          if(stText){
            const lp=document.createElement("div"); lp.className="live-pill";
            const ind=document.createElement("span"); ind.className=running?"cockpit-orbital":"cockpit-ripple"; ind.style.color=brand.color; ind.setAttribute("aria-hidden","true");
            const lt=document.createElement("span"); lt.style.color="var(--fg)"; lt.textContent=stText;
            lp.append(ind,lt); card.appendChild(lp);
          }
        }
        if(Array.isArray(m.modified_files) && m.modified_files.length){
          const mb=document.createElement("div"); mb.className="mod-box";
          const totAdd=m.modified_files.reduce((s,x)=>s+(Number(x.added)||0),0);
          const totDel=m.modified_files.reduce((s,x)=>s+(Number(x.removed)||0),0);
          const mh=document.createElement("div"); mh.className="mod-hdr";
          mh.appendChild(makeSvg("ic-diff"));
          const mt=document.createElement("span"); mt.textContent=tr("Archivos modificados · ","Modified files · ")+m.modified_files.length;
          mh.appendChild(mt);
          if(totAdd>0){ const sa=document.createElement("span"); sa.className="mod-stat-add"; sa.textContent="+"+totAdd; mh.appendChild(sa); }
          if(totDel>0){ const sd=document.createElement("span"); sd.className="mod-stat-del"; sd.textContent="-"+totDel; mh.appendChild(sd); }
          mb.appendChild(mh);
          m.modified_files.slice(0,8).forEach(mf=>{
            const wrap=document.createElement("div"); wrap.className="mod-item";
            const dlines=Array.isArray(mf.diff_lines)?mf.diff_lines.filter(Boolean):[];
            const row=document.createElement(dlines.length?"button":"div");
            if(dlines.length) row.type="button";
            row.className="mod-row"+(dlines.length?" expandable":"");
            const nm=document.createElement("span"); nm.className="mod-name"; nm.textContent=mf.name||mf.path||"";
            const pt=document.createElement("span"); pt.className="mod-path"; pt.textContent=mf.dir||mf.path||"";
            row.append(nm,pt);
            const addN=Number(mf.added)||0, delN=Number(mf.removed)||0;
            if(addN>0){ const sa=document.createElement("span"); sa.className="mod-stat-add"; sa.textContent="+"+addN; row.appendChild(sa); }
            if(delN>0){ const sd=document.createElement("span"); sd.className="mod-stat-del"; sd.textContent="-"+delN; row.appendChild(sd); }
            else if(addN===0 && mf.stat){ const st=document.createElement("span"); st.className="mod-stat"; st.textContent=mf.stat; row.appendChild(st); }
            wrap.appendChild(row);
            if(dlines.length){
              const pre=document.createElement("div"); pre.className="mod-diff-preview hide";
              dlines.slice(0,6).forEach(line=>{
                const dl=document.createElement("div");
                dl.className="dl "+(line.startsWith("+")?"add":line.startsWith("-")?"del":"");
                dl.textContent=line; pre.appendChild(dl);
              });
              row.setAttribute("aria-expanded","false");
              row.onclick=()=>{
                const open=pre.classList.toggle("hide")===false;
                row.setAttribute("aria-expanded",String(open));
              };
              wrap.appendChild(pre);
            }
            mb.appendChild(wrap);
          });
          card.appendChild(mb);
        }
        if(m.error){ const er=document.createElement("div"); er.className="a-err"; er.textContent=m.error; card.appendChild(er); }
        insertTurn(card);
      }
    });
  }
  syncChromeMetrics();
  if((atBot || threadSwitched) && !f.contains(document.activeElement)){
    ignoreFeedScrollUntil=performance.now()+200;
    f.scrollTop=f.scrollHeight;
    lastFeedScrollY=f.scrollTop;
  }
}

async function poll(force){
  if(!token) return;
  if(force){
    etag="";
    if(pollAbort){ try{ pollAbort.abort(); }catch{} pollAbort=null; }
  }
  const gen=++pollGen;
  const ctrl=typeof AbortController!=="undefined"?new AbortController():null;
  pollAbort=ctrl;
  try{
    const useLongPoll=!force && Boolean(etag) && !document.hidden;
    const path=useLongPoll?"/v1/state?wait=10":"/v1/state";
    const r=await api(path,null,true,ctrl?ctrl.signal:undefined);
    if(gen!==pollGen || !token) return;
    if(!r) return;
    if(!r.ok && !r.notModified) throw new Error("state");
    pollErrors=0;
    const restored=$("transportBtn").classList.contains("off");
    if(restored){ $("transportBtn").classList.remove("off"); announce(tr("Conexión recuperada.","Reconnected.")); }
    if(r.data) state=r.data;
    if(r.data||restored) render();
  }catch(err){
    if(err && err.name==="AbortError") return;
    if(gen!==pollGen || !token) return;
    pollErrors=Math.min(pollErrors+1,6);
    if(!$("transportBtn").classList.contains("off")) announce(tr("Sin conexión.","Offline."));
    updateText("sub",tr("Sin conexión","Offline"));
    $("sub").classList.remove("hide");
    $("transportBtn").classList.add("off");
  }finally{
    if(pollAbort===ctrl) pollAbort=null;
  }
}
show(Boolean(token));
if(token){ poll(true).then(schedulePoll); }
