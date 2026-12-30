/* Top-layer exit fallback — modern-web-guidance animate-to-from-top-layer */
let supportsDisplayTransition;
function canTransitionDisplay(){
  if(supportsDisplayTransition!==undefined) return supportsDisplayTransition;
  if(!window.CSS?.supports?.("transition-behavior","allow-discrete") || !document.body) return false;
  const probe=document.createElement("div");
  probe.style.cssText="transition: display 1s allow-discrete !important; display: block;";
  document.body.appendChild(probe);
  getComputedStyle(probe).display;
  probe.style.display="none";
  supportsDisplayTransition=getComputedStyle(probe).display==="block";
  probe.remove();
  return supportsDisplayTransition;
}
function supportsTopLayerExit(){
  return Boolean(window.CSS?.supports?.("overlay","auto") && canTransitionDisplay());
}
async function closeTopLayer(dlg){
  if(!dlg.open) return;
  if(!supportsTopLayerExit()){
    dlg.setAttribute("data-closing","");
    const anims=dlg.getAnimations({subtree:true});
    if(anims.length>0){
      await Promise.race([
        Promise.allSettled(anims.map(a=>a.finished)),
        new Promise(r=>setTimeout(r,450))
      ]);
    }
    if(!dlg.hasAttribute("data-closing")) return;
    dlg.removeAttribute("data-closing");
  }
  dlg.close();
}

/* Wire modal dialogs (closedby Safari fallback + smooth cancel + returnValue reset) */
const modalDialogs=[$("rightPanelDlg"),$("diffDialog"),$("lightboxDialog"),$("docDialog"),$("assistantDialog")];
for(const dlg of modalDialogs){
  dlg.addEventListener("cancel",e=>{
    if(e.cancelable){ e.preventDefault(); closeTopLayer(dlg); }
  });
  dlg.addEventListener("close",()=>{
    dlg.removeAttribute("data-closing");
    dlg.returnValue="";
  });
}
if(!("closedBy" in HTMLDialogElement.prototype)){
  const outside=(e,dlg)=>{
    const r=dlg.getBoundingClientRect();
    return e.clientX<r.left||e.clientX>r.right||e.clientY<r.top||e.clientY>r.bottom;
  };
  for(const dlg of modalDialogs){
    let pressedOutside=false;
    dlg.addEventListener("pointerdown",e=>{ pressedOutside=outside(e,dlg); });
    dlg.addEventListener("pointerup",e=>{ if(pressedOutside && outside(e,dlg)) closeTopLayer(dlg); });
  }
}

/* Navigation drawer controller — modern-web-guidance navigation-drawer */
const drawer=$("drawer"), drawerOpen=$("drawerOpen"), drawerClose=$("drawerClose");
for(const btn of [$("transportBtn"),$("sessionFootBtn")]){
  btn.setAttribute("aria-haspopup","dialog");
  btn.setAttribute("aria-controls","rightPanelDlg");
}
const drawerTriggers=[drawerOpen,$("titleBtn"),$("aiPill")];
for(const btn of drawerTriggers){
  btn.setAttribute("aria-haspopup","dialog");
  btn.setAttribute("aria-controls","drawer");
  btn.setAttribute("aria-expanded","false");
}
let drawerTrigger=null, drawerHasOpened=false;
const scroller=drawer.querySelector(".Drawer-scroller"), sheet=drawer.querySelector(".Drawer-sheet");
async function openDrawer(event){
  if(drawer.open) return;
  drawerTrigger=event?.currentTarget||drawerOpen;
  drawerHasOpened=false;
  renderThreads(state?.threads||[]);
  drawer.showModal();
  if(!event || event.detail===0) drawerClose.focus({preventScroll:true});
  else drawer.focus({preventScroll:true});
  document.body.classList.add("drawer-glass-active");
  if(!CSS.supports("scroll-initial-target","nearest")){
    scroller.scrollTo({left:scroller.offsetWidth,behavior:"instant"});
    await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)));
  }
  scroller.scrollTo({left:0,behavior:"auto"});
  for(const btn of drawerTriggers) btn.setAttribute("aria-expanded","true");
}
function closeDrawer(){
  if(!drawer.open) return;
  drawerHasOpened=true;
  document.body.classList.remove("drawer-glass-active");
  scroller.scrollTo({left:scroller.offsetWidth,behavior:"auto"});
}
function onDrawerClosed(){
  if(!drawer.open || !drawerHasOpened) return;
  document.body.classList.remove("drawer-glass-active");
  drawer.close();
}
drawer.addEventListener("close",()=>{
  drawerHasOpened=false;
  document.body.classList.remove("drawer-glass-active");
  for(const btn of drawerTriggers) btn.setAttribute("aria-expanded","false");
  if(token && drawerTrigger && document.activeElement===document.body) drawerTrigger.focus({preventScroll:true});
  drawerTrigger=null;
});
const visibleThreshold=1/Math.max(320,window.innerWidth);
const drawerObserver=new IntersectionObserver(entries=>{
  if(!drawer.open) return;
  const entry=entries.at(-1);
  if(entry.intersectionRatio>=visibleThreshold) drawerHasOpened=true;
  if(entry.intersectionRatio<visibleThreshold && drawerHasOpened) onDrawerClosed();
  else if(entry.intersectionRatio===1){
    for(const btn of drawerTriggers) btn.setAttribute("aria-expanded","true");
  }
},{root:drawer,threshold:[visibleThreshold,1]});
drawerObserver.observe(sheet);
if(!CSS.supports("animation-timeline: scroll()")){
  scroller.addEventListener("scroll",()=>{
    if(!drawer.open) return;
    const width=sheet.offsetWidth;
    if(!width) return;
    const ratio=Math.max(0,Math.min(1,1-scroller.scrollLeft/width));
    drawer.style.setProperty("--drawer-backdrop",String(ratio));
  },{passive:true});
}
drawerOpen.addEventListener("click",openDrawer);
$("titleBtn").addEventListener("click",openDrawer);
drawerClose.addEventListener("click",closeDrawer);
drawer.addEventListener("click",e=>{ if(!sheet.contains(e.target)) closeDrawer(); });
drawer.addEventListener("cancel",e=>{ if(e.cancelable){ e.preventDefault(); closeDrawer(); } });
$("drawerSearch").addEventListener("input",e=>{
  drawerSearchQuery=e.target.value||"";
  renderThreads(state?.threads||[]);
});
