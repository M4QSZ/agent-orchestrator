const REMOTE_PREFIX_RE=/^\[(?:Android|iOS|iPhone|M[óo]vil|Mobile|Cockpit\s+remoto)(?:\s*[·•-]\s*[^\]]+)?\]\s*/i;
function stripRemotePrefix(raw){ return String(raw||"").trim().replace(REMOTE_PREFIX_RE,"").trim(); }
function cleanThreadTitle(raw, turns){
  const cleaned=stripRemotePrefix(raw);
  if(cleaned) return cleaned;
  if(Array.isArray(turns)){
    for(const t of turns){
      if(!(t.user??t.is_user)) continue;
      const first=stripRemotePrefix(t.text).split(/\r?\n/).map(s=>s.trim()).find(Boolean);
      if(first) return first.length>48?first.slice(0,48)+"…":first;
    }
  }
  return "";
}
function resolveBrand(provider, model){
  const raw=(String(provider||"")+" "+String(model||"")).trim().toLowerCase();
  if(!raw || raw==="auto" || raw==="automático" || raw==="automatic") return {icon:"ic-sparkles",color:"var(--pri)"};
  if(/gemini|gemma|google|neon|hydrogen|argon|carbon|helium|3\.8[\s-]flash/.test(raw)) return {icon:"ic-brand-gemini",color:"#4285F4"};
  if(/claude|anthropic|opus|sonnet|haiku|fable/.test(raw)) return {icon:"ic-brand-claude",color:"#D97757"};
  if(/copilot|github-copilot/.test(raw)) return {icon:"ic-brand-copilot",color:"var(--fg)"};
  if(raw.includes("deepseek")) return {icon:"ic-brand-deepseek",color:"#4D6BFE"};
  if(/qwen|qwq/.test(raw)) return {icon:"ic-brand-qwen",color:"#615CED"};
  if(/nvidia|nemotron/.test(raw)) return {icon:"ic-brand-nvidia",color:"#76B900"};
  if(/\bmeta\b|llama/.test(raw)) return {icon:"ic-brand-meta",color:"#1877F2"};
  if(/mistral|codestral|devstral|mixtral/.test(raw)) return {icon:"ic-brand-mistral",color:"#FA520F"};
  if(/grok|\bxai\b|x-ai/.test(raw)) return {icon:"ic-brand-xai",color:"var(--fg)"};
  if(raw.includes("openrouter")) return {icon:"ic-brand-openrouter",color:"var(--mut)"};
  if(/openai|chatgpt|codex|\bgpt\b|\bsol\b|\bluna\b|\bastra\b|\bterra\b|^o[134]\b/.test(raw)) return {icon:"ic-brand-openai",color:"var(--fg)"};
  if(raw.includes("antigravity")) return {icon:"ic-brand-antigravity",color:"#4285F4"};
  if(/opencode|zen|big-pickle|beam|tidepool/.test(raw)) return {icon:"ic-brand-opencode",color:"var(--fg)"};
  return {icon:"ic-sparkles",color:"var(--pri)"};
}
function shortModel(raw){
  if(!raw) return "";
  let s=String(raw).trim();
  if(s.includes("/")) s=s.split("/").pop();
  s=s.replace(/^Auto\s*·\s*/i,"")
     .replace(/:free$/i,"")
     .replace(/-(?:xhigh|high|medium|low|free)$/i,"")
     .replace(/^(?:claude|openai|anthropic|google|deepseek|nvidia|qwen)[\s-]+/i,"")
     .replace(/(\d)-(\d)/g,"$1.$2")
     .replace(/-/g," ")
     .trim();
  return s.replace(/\b[a-z]/g,c=>c.toUpperCase());
}
function makeSvg(id, cls){
  const s=document.createElementNS("http://www.w3.org/2000/svg","svg");
  if(cls) s.setAttribute("class",cls);
  const u=document.createElementNS("http://www.w3.org/2000/svg","use");
  u.setAttribute("href","#"+id);
  s.appendChild(u);
  return s;
}
function formatFileSize(bytes){
  const n=Number(bytes)||0;
  if(n<=0) return "";
  if(n>=1048576) return (n/1048576).toFixed(1)+" MB";
  if(n>=1024) return Math.max(1,Math.round(n/1024))+" KB";
  return n+" B";
}
