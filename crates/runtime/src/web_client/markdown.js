function appendInlineFormatted(parent, text){
  const re=/(`[^`]+`|\*\*[^*]+\*\*|\[[^\]]{1,160}\]\((?:https?|file):\/\/[^)\s]+\)|https?:\/\/[^\s<>()"'`]+)/g;
  let last=0, m;
  while((m=re.exec(text))!==null){
    if(m.index>last) parent.appendChild(document.createTextNode(text.slice(last,m.index)));
    const tok=m[0];
    if(tok.startsWith("`")){
      const c=document.createElement("code"); c.className="icode"; c.textContent=tok.slice(1,-1); parent.appendChild(c);
    } else if(tok.startsWith("**")){
      const b=document.createElement("strong"); b.textContent=tok.slice(2,-2); parent.appendChild(b);
    } else if(tok.startsWith("[")){
      const split=tok.indexOf("](");
      const lbl=tok.slice(1,split), href=tok.slice(split+2,-1);
      if(href.startsWith("file://")){
        let p=href.replace(/^file:\/\//i,"");
        if(/^\/[A-Za-z]:/.test(p)) p=p.slice(1);
        const btn=document.createElement("button"); btn.type="button"; btn.className="file-link-btn";
        btn.textContent=lbl; btn.onclick=()=>openRemoteFile(decodeURIComponent(p), lbl);
        parent.appendChild(btn);
      } else {
        const a=document.createElement("a"); a.href=href; a.target="_blank"; a.rel="noopener noreferrer"; a.textContent=lbl;
        parent.appendChild(a);
      }
    } else {
      const clean=tok.replace(/[.,;:!?)\]]+$/,"");
      const trail=tok.slice(clean.length);
      const a=document.createElement("a"); a.href=clean; a.target="_blank"; a.rel="noopener noreferrer"; a.textContent=clean;
      parent.appendChild(a);
      if(trail) parent.appendChild(document.createTextNode(trail));
    }
    last=re.lastIndex;
  }
  if(last<text.length) parent.appendChild(document.createTextNode(text.slice(last)));
}

function renderMarkdownBlocks(container, raw){
  const parts=String(raw||"").split(/```([a-zA-Z0-9_+-]*)\n([\s\S]*?)```/g);
  for(let i=0;i<parts.length;i++){
    if(i%3===0){
      const chunk=parts[i].trim();
      if(!chunk) continue;
      const prose=document.createElement("div"); prose.className="a-prose";
      let ul=null;
      chunk.split("\n").forEach(line=>{
        const ln=line.trim();
        if(!ln || /^(?:[-*_]\s*){3,}$/.test(ln)){ ul=null; return; }
        const heading=/^(#{1,3})\s+(.*)$/.exec(ln);
        if(heading){
          ul=null;
          const h=document.createElement(heading[1].length<=2?"h3":"h4");
          appendInlineFormatted(h, heading[2]); prose.appendChild(h);
          return;
        }
        const bullet=/^(?:[-•*])\s+(.*)$/.exec(ln);
        if(bullet){
          if(!ul){ ul=document.createElement("ul"); prose.appendChild(ul); }
          const li=document.createElement("li"); const sp=document.createElement("span");
          appendInlineFormatted(sp, bullet[1]); li.appendChild(sp); ul.appendChild(li);
        } else {
          ul=null;
          const p=document.createElement("p"); appendInlineFormatted(p, ln); prose.appendChild(p);
        }
      });
      container.appendChild(prose);
    } else if(i%3===1){
      const lang=parts[i]||"code", code=parts[i+1]||"";
      const card=document.createElement("div"); card.className="code-card";
      const hdr=document.createElement("div"); hdr.className="code-hdr";
      const lspan=document.createElement("span"); lspan.textContent=lang;
      const cbtn=document.createElement("button"); cbtn.type="button";
      cbtn.append(makeSvg("ic-copy","ic")); cbtn.firstChild.style.width="12px"; cbtn.firstChild.style.height="12px";
      const clbl=document.createElement("span"); clbl.textContent=tr("Copiar","Copy"); cbtn.appendChild(clbl);
      cbtn.onclick=async()=>{
        try{
          await navigator.clipboard.writeText(code.trimEnd());
          clbl.textContent=tr("Copiado","Copied"); announce(clbl.textContent);
          setTimeout(()=>clbl.textContent=tr("Copiar","Copy"),1400);
        }catch{ showToast(tr("No se pudo copiar el código.","Could not copy the code."),"warn"); }
      };
      hdr.append(lspan,cbtn);
      const pre=document.createElement("pre"); pre.className="code-pre"; pre.textContent=code.trimEnd();
      card.append(hdr,pre); container.appendChild(card);
    }
  }
}
