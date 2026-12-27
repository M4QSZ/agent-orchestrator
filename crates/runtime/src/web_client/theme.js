const BASE=location.pathname.replace(/\/$/,"");
const K="cockpit_web_token_v1:"+BASE, TK="cockpit_web_theme_v1", $=id=>document.getElementById(id);
const lang=new URLSearchParams(location.search).get("lang");
const english=lang==="en" || (lang!=="es" && /^en(?:-|$)/i.test(navigator.language));
const tr=(es,en)=>english?en:es;
if(english){
  document.documentElement.lang="en";
  for(const el of document.querySelectorAll("[data-en]")) el.textContent=el.dataset.en;
  for(const el of document.querySelectorAll("[data-en-label]")){
    el.setAttribute("aria-label",el.dataset.enLabel);
    if(el.title) el.title=el.dataset.enLabel;
  }
  for(const el of document.querySelectorAll("[data-en-title]")) el.title=el.dataset.enTitle;
  for(const el of document.querySelectorAll("[data-en-placeholder]")) el.placeholder=el.dataset.enPlaceholder;
}

/* Exact 1:1 Desktop 23 palettes (suite_presets.rs + presets_catalog.rs + presets_catalog_warm.rs) */
const THEMES={
  "suite-cockpit":{collection:"Suite",n:"Cockpit",dark:1,bg:"#221f34",bar:"#1a1829",card:"#2b2740",elev:"#35314d",bd:"#4a4469",fg:"#d0cce2",mut:"#958fb3",pri:"#a886e8",pfg:"#181229",ok:"#15b79d",warn:"#ffc43b",err:"#f4609e",sel:"#9956ff"},
  "suite-cluster":{collection:"Suite",n:"Cluster",dark:1,bg:"#1b2c30",bar:"#142226",card:"#23373c",elev:"#2c444a",bd:"#3e5c64",fg:"#cbe0dc",mut:"#89aba6",pri:"#52c4b0",pfg:"#0c211e",ok:"#aed421",warn:"#ffc43b",err:"#ff775c",sel:"#15aef4"},
  "suite-kepler":{collection:"Suite",n:"Kepler",dark:1,bg:"#1c293e",bar:"#152030",card:"#24344d",elev:"#2d405e",bd:"#40587c",fg:"#cddbeb",mut:"#8ba3be",pri:"#5cb3e3",pfg:"#0d1c2e",ok:"#15b79d",warn:"#ffc43b",err:"#ff775c",sel:"#4f79ff"},
  "suite-tess":{collection:"Suite",n:"Tess",dark:1,bg:"#2e2024",bar:"#24191c",card:"#39282d",elev:"#463238",bd:"#5e464d",fg:"#e0d1cc",mut:"#ae948d",pri:"#e08f7c",pfg:"#26120e",ok:"#15b79d",warn:"#ffc43b",err:"#f4609e",sel:"#ff775c"},
  "suite-obliterate":{collection:"Suite",n:"Obliterate",dark:1,bg:"#1e202b",bar:"#161720",card:"#272936",elev:"#313444",bd:"#464a5e",fg:"#d4d0c7",mut:"#9493a1",pri:"#e0ba60",pfg:"#1c1709",ok:"#15b79d",warn:"#ffc43b",err:"#f4609e",sel:"#ffc43b"},
  "cockpit-graphite":{collection:"Eclipse",n:"Nadir",dark:1,bg:"#18181c",bar:"#121215",card:"#1e1e23",elev:"#202026",bd:"#2b2b34",fg:"#ccced6",mut:"#8a8b98",pri:"#e8e8ed",pfg:"#16161a",ok:"#15b79d",warn:"#ffc43b",err:"#ff775c",sel:"#4f79ff"},
  "obsidian-oled":{collection:"Eclipse",n:"Umbra",dark:1,bg:"#161821",bar:"#0f1117",card:"#1f222d",elev:"#282c3a",bd:"#3a3f52",fg:"#c8ccd9",mut:"#82889b",pri:"#d0d6eb",pfg:"#11131c",ok:"#15b79d",warn:"#ffc43b",err:"#ff775c",sel:"#15aef4"},
  "github-dimmed":{collection:"Eclipse",n:"Ceres",dark:1,bg:"#202733",bar:"#181e27",card:"#283140",elev:"#323d50",bd:"#404e66",fg:"#d2dae8",mut:"#8a97ad",pri:"#6b90ff",pfg:"#0b1121",ok:"#15b79d",warn:"#ffc43b",err:"#ff775c",sel:"#4f79ff"},
  "tokyo-night":{collection:"Órbita",n:"Vega",dark:1,bg:"#1e2233",bar:"#161926",card:"#262c42",elev:"#2b324e",bd:"#3c456b",fg:"#d4daf0",mut:"#8c96b8",pri:"#7696eb",pfg:"#0d1226",ok:"#15b79d",warn:"#ffc43b",err:"#f4609e",sel:"#4f79ff"},
  "tokyo-storm":{collection:"Órbita",n:"Triton",dark:1,bg:"#232940",bar:"#1b2033",card:"#2c3452",elev:"#364064",bd:"#46527d",fg:"#d4daf0",mut:"#8f9bc2",pri:"#58bcf0",pfg:"#0a1a29",ok:"#aed421",warn:"#ffc43b",err:"#f4609e",sel:"#15aef4"},
  "catppuccin-mocha":{collection:"Órbita",n:"Lyra",dark:1,bg:"#202033",bar:"#181826",card:"#292940",elev:"#32324f",bd:"#454469",fg:"#d7d5eb",mut:"#9593b2",pri:"#c982d4",pfg:"#1a0b1e",ok:"#15b79d",warn:"#ffc43b",err:"#f4609e",sel:"#cd5bd7"},
  "one-dark-pro":{collection:"Órbita",n:"Altair",dark:1,bg:"#242933",bar:"#1c2028",card:"#2d3440",elev:"#373f4e",bd:"#475166",fg:"#d3d8e2",mut:"#8c95a6",pri:"#52b4e8",pfg:"#0b1924",ok:"#aed421",warn:"#ffc43b",err:"#ff775c",sel:"#15aef4"},
  "dracula":{collection:"Órbita",n:"Pulsar",dark:1,bg:"#252738",bar:"#1c1d2a",card:"#2f3247",elev:"#3b3e59",bd:"#4f5375",fg:"#dad8eb",mut:"#979cbd",pri:"#a880eb",pfg:"#150b26",ok:"#15b79d",warn:"#ffc43b",err:"#f4609e",sel:"#9956ff"},
  "nord":{collection:"Órbita",n:"Polaris",dark:1,bg:"#222833",bar:"#1a2029",card:"#2a3240",elev:"#343e50",bd:"#455269",fg:"#d8e0eb",mut:"#8e9cb2",pri:"#58b4c9",pfg:"#0a181e",ok:"#15b79d",warn:"#ffc43b",err:"#ff775c",sel:"#15aef4"},
  "gruvbox-dark":{collection:"Solsticio",n:"Io",dark:1,bg:"#262321",bar:"#1d1b19",card:"#312d2a",elev:"#3d3733",bd:"#524943",fg:"#e0d5c0",mut:"#a69682",pri:"#e0ae48",pfg:"#1a1408",ok:"#aed421",warn:"#ff775c",err:"#f4609e",sel:"#ffc43b"},
  "kanagawa-wave":{collection:"Solsticio",n:"Nereida",dark:1,bg:"#20202b",bar:"#181820",card:"#282836",elev:"#333344",bd:"#46465c",fg:"#dcd5c4",mut:"#9894ab",pri:"#7496db",pfg:"#0e1321",ok:"#15b79d",warn:"#ffc43b",err:"#ff775c",sel:"#4f79ff"},
  "rose-pine":{collection:"Solsticio",n:"Rosetta",dark:1,bg:"#211e30",bar:"#191724",card:"#2a263d",elev:"#35304d",bd:"#494269",fg:"#ddd8ee",mut:"#9993b5",pri:"#e6a1aa",pfg:"#210d12",ok:"#15b79d",warn:"#ffc43b",err:"#f4609e",sel:"#cd5bd7"},
  "everforest-dark":{collection:"Solsticio",n:"Borealis",dark:1,bg:"#293236",bar:"#1f2629",card:"#333e43",elev:"#3e4b50",bd:"#506066",fg:"#d4cbb6",mut:"#9ba89f",pri:"#3ebea8",pfg:"#081e1a",ok:"#aed421",warn:"#ffc43b",err:"#ff775c",sel:"#15b79d"},
  "ayu-mirage":{collection:"Solsticio",n:"Helios",dark:1,bg:"#212836",bar:"#181d28",card:"#2a3245",elev:"#323c52",bd:"#43506e",fg:"#d6d4cc",mut:"#909bb0",pri:"#e8be5a",pfg:"#191408",ok:"#15b79d",warn:"#ff775c",err:"#f4609e",sel:"#15aef4"},
  "monokai-pro":{collection:"Solsticio",n:"Solaris",dark:1,bg:"#2a262d",bar:"#1f1c21",card:"#353039",elev:"#423c47",bd:"#564e5c",fg:"#ded9d2",mut:"#a098a6",pri:"#e0745e",pfg:"#1e0906",ok:"#aed421",warn:"#ffc43b",err:"#f4609e",sel:"#cd5bd7"},
  "paper-light":{collection:"Alba",n:"Luna",dark:0,bg:"#f5f6fa",bar:"#edf0f6",card:"#fcfdfe",elev:"#edf0f8",bd:"#d8deec",fg:"#353845",mut:"#676d7d",pri:"#343847",pfg:"#f5f6fa",ok:"#0e8a75",warn:"#b57400",err:"#d94330",sel:"#3b66f5"},
  "tokyo-day":{collection:"Alba",n:"Atlas",dark:0,bg:"#f0f3fa",bar:"#e6ebf5",card:"#f8f9fd",elev:"#e4eaf7",bd:"#c6d0e8",fg:"#303954",mut:"#5c688a",pri:"#456ae0",pfg:"#f8f9fd",ok:"#0f8a75",warn:"#b37400",err:"#d13372",sel:"#4f79ff"},
  "catppuccin-latte":{collection:"Alba",n:"Nova",dark:0,bg:"#f4f1fa",bar:"#ede8f6",card:"#faf8fd",elev:"#ebe5f8",bd:"#d3c8ec",fg:"#3a3452",mut:"#696185",pri:"#784ae0",pfg:"#faf8fd",ok:"#0f8a75",warn:"#b57400",err:"#cf2f74",sel:"#9956ff"}
};

function hexRgb(h){ return [parseInt(h.slice(1,3),16),parseInt(h.slice(3,5),16),parseInt(h.slice(5,7),16)]; }
function hexRgba(h,a){ const [r,g,b]=hexRgb(h); return `rgba(${r},${g},${b},${a.toFixed(3)})`; }
function blendHex(a,b,k){
  const [r1,g1,b1]=hexRgb(a),[r2,g2,b2]=hexRgb(b);
  const f=(x,y)=>Math.round(x+(y-x)*k).toString(16).padStart(2,"0");
  return "#"+f(r1,r2)+f(g1,g2)+f(b1,b2);
}

let token=localStorage.getItem(K)||"", themePref=localStorage.getItem(TK)||"sync", state=null, etag="", tid="", busy=false;
let pendingNewChat=false, petWalkRaf=0, petWalkThread="", petWalkStart=0;
let prevBusyByThread={}, prevAttnByThread={}, dismissedAttnKey="", pendingToast=null;
let drawerSearchQuery="";
const imageBlobCache=new Map();

let appliedThemeKey="";
function applyTheme(id, mono, glass=true, opacityPct=55){
  const t=THEMES[id]||THEMES["cockpit-graphite"];
  const gOn=glass!==false;
  const gPct=Math.max(20,Math.min(95,Number(opacityPct)||55));
  const key=`${id}|${mono?1:0}|${gOn?1:0}|${gPct}`;
  if(appliedThemeKey===key) return;
  appliedThemeKey=key;
  const r=document.documentElement.style;
  const lift=t.dark?"#ffffff":"#000000";
  const pri=mono?t.fg:t.pri;
  const pfg=mono?(t.dark?t.bar:(t.bg==="#f5f6fa"?"#ffffff":t.card)):t.pfg;
  const isNeutral=(id==="cockpit-graphite"||id==="obsidian-oled"||id==="paper-light"||mono);
  const norm=gPct/100;
  const panelBase=t.dark?blendHex(t.bar,t.card,.50):blendHex(t.bar,"#ffffff",.28);
  const panelTint=isNeutral?panelBase:blendHex(panelBase,pri,t.dark?.07:.05);
  const panelAlpha=gOn?Math.min(.68,t.dark?(.30+norm*.26):(.40+norm*.24)):1;
  const compAlpha=gOn?Math.min(.92,t.dark?(.62+norm*.28):(.72+norm*.22)):1;
  const panelRim=gOn
    ?(isNeutral?(t.dark?"rgba(255,255,255,.18)":"rgba(0,0,0,.14)"):hexRgba(blendHex(t.dark?"#ffffff":t.fg,pri,.30),t.dark?.24:.20))
    :t.bd;
  const compRim=gOn
    ?(isNeutral?(t.dark?"rgba(214,216,227,.22)":"rgba(24,24,27,.16)"):hexRgba(blendHex(t.dark?"#ffffff":t.fg,pri,.45),t.dark?.28:.24))
    :t.bd;

  r.colorScheme=t.dark?"dark":"light";
  r.setProperty("--bg",t.bg);
  r.setProperty("--sidebar",t.bar);
  r.setProperty("--card",t.card);
  r.setProperty("--elev",t.elev);
  r.setProperty("--code",blendHex(t.bar,t.bg,t.dark?.30:.55));
  r.setProperty("--bd",t.bd);
  r.setProperty("--bd-strong",blendHex(t.bd,lift,t.dark?.16:.14));
  r.setProperty("--fg",t.fg);
  r.setProperty("--mut",t.mut);
  r.setProperty("--dim",blendHex(t.mut,t.bg,t.dark?.28:.22));
  r.setProperty("--pri",pri);
  r.setProperty("--pri-fg",pfg);
  r.setProperty("--sel",t.sel);
  r.setProperty("--u-bg",id==="cockpit-graphite"?"#1c1c22":(t.dark?blendHex(t.elev,pri,.04):t.elev));
  r.setProperty("--u-bd",t.dark?blendHex(t.bd,"#ffffff",.08):t.bd);
  r.setProperty("--icode-bg",t.dark?blendHex(t.elev,lift,.08):t.elev);
  r.setProperty("--icode-fg",t.sel);
  r.setProperty("--grn",t.ok);
  r.setProperty("--amb",t.warn);
  r.setProperty("--red",t.err);
  r.setProperty("--red-tint",blendHex(t.card,t.err,t.dark?.18:.12));
  r.setProperty("--add-bg",hexRgba(t.ok,t.dark?.15:.11));
  r.setProperty("--del-bg",hexRgba(t.err,t.dark?.16:.11));
  r.setProperty("--glass-panel",hexRgba(panelTint,panelAlpha));
  r.setProperty("--glass-panel-rim",panelRim);
  r.setProperty("--glass-comp",hexRgba(t.card,compAlpha));
  r.setProperty("--glass-comp-rim",compRim);
  r.setProperty("--glass-blur",gOn?"blur(32px) saturate(210%)":"none");
  r.setProperty("--glass-sheen",gOn
    ?(t.dark?"linear-gradient(180deg,rgba(255,255,255,.12) 0%,rgba(255,255,255,.03) 30%,transparent 68%,rgba(255,255,255,.04) 100%)"
      :"linear-gradient(180deg,rgba(255,255,255,.55) 0%,rgba(255,255,255,.16) 32%,transparent 70%,rgba(255,255,255,.18) 100%)")
    :"none");
  const m=$("metaTheme"); if(m) m.content=t.bg;
}

(function initThemeSelect(){
  const s=$("thm");
  const ao=document.createElement("option"); ao.value="sync"; ao.textContent=tr("Sincronizar con PC","Sync with PC"); s.appendChild(ao);
  const groups={};
  for(const [id,spec] of Object.entries(THEMES)){
    const group=groups[spec.collection] ||= document.createElement("optgroup");
    group.label=spec.collection;
    const opt=document.createElement("option");
    opt.value=id; opt.textContent=spec.n;
    group.appendChild(opt);
  }
  for(const group of Object.values(groups)) s.appendChild(group);
  s.value=themePref;
  s.onchange=()=>{
    themePref=s.value; localStorage.setItem(TK,themePref);
    if(themePref==="sync" && state && state.theme){
      applyTheme(state.theme.id, Boolean(state.theme.monochrome_accent), state.theme.glass!==false, state.theme.glass_opacity_pct||55);
    } else if(themePref!=="sync"){
      applyTheme(themePref, false, true, 55);
    }
  };
  applyTheme(themePref==="sync"?"cockpit-graphite":themePref, false, true, 55);
})();
