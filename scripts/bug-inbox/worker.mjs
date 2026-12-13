// The public collector accepts enumerated metadata only. The session secret
// never enters GitHub. The GitHub CLI credential never enters this service.
const issuer = 'https://token.actions.githubusercontent.com'
const repo = 'M4QSZ/agent-orchestrator'
export const apps = ['Cockpit', 'Cluster', 'Obliterate', 'Kepler', 'Tess']
export const platforms = ['windows', 'macos', 'linux', 'ios', 'android', 'web', 'unknown']
const codes = new Set([
  'panic', 'unexpected_exit', 'session_crash', 'pet_window', 'agent', 'permission',
  'delegation', 'supabase', 'github_releases_404', 'github_auth', 'cua_window_id',
  'cua_native_pipe', 'cua_disconnected', 'cua_capture', 'cua_blocked', 'cua_session',
  'cua_api', 'cua_other', 'context', 'quota', 'credits', 'auth', 'region', 'interrupted',
  'tool', 'network', 'no_response', 'cli', 'silent', 'mobile_transport', 'workflow',
  'long_run', 'report', 'update', 'pairing', 'voice', 'sync', 'storage', 'media',
  'webview', 'ui', 'transport', 'database', 'connection', 'api', 'model', 'timeout'
])
const areas = new Set(['app', 'runtime', 'pets', 'agent', 'mcp', 'github', 'computer_use',
  'remote', 'mobile', 'updater', 'ui', 'cloud', 'auth', 'storage', 'voice', 'chat'])
const fields = ['id','app','platform','version','code','area','line','exit','at']
const ok = (v, re) => typeof v === 'string' && re.test(v)
const int = (v, lo, hi) => Number.isSafeInteger(v) && v >= lo && v <= hi
export function valid(e) {
  return e && Object.keys(e).length === fields.length && fields.every(k => Object.hasOwn(e,k)) &&
    ok(e.id, /^[a-f0-9]{32}$/) && apps.includes(e.app) && platforms.includes(e.platform) &&
    ok(e.version, /^\d{1,4}\.\d{1,4}\.\d{1,6}$/) && codes.has(e.code) && areas.has(e.area) &&
    int(e.line, 0, 10000000) && (e.exit === null || int(e.exit, -2147483648, 2147483647)) &&
    int(e.at, 0, 4102444800)
}
function json(body, status = 200) {
  return Response.json(body,{status,headers:{'Cache-Control':'no-store'}})
}
const bytes = new TextEncoder()
const decode = s => Uint8Array.from(atob(s.replace(/-/g,'+').replace(/_/g,'/')), c=>c.charCodeAt(0))
const parse = s => JSON.parse(new TextDecoder().decode(decode(s)))
export function permits(c, ids, now) {
  return c.iss === issuer && c.repository_id === '1462268486' && c.repository === repo &&
    c.workflow_ref === repo + '/.github/workflows/bug-inbox.yml@refs/heads/main' &&
    c.ref === 'refs/heads/main' && c.event_name === 'workflow_dispatch' && c.run_attempt === '1' &&
    ids.split(',').includes(c.actor_id) && ok(c.aud, /^cockpit-inbox-[0-9a-f]{64}$/) &&
    int(c.exp, now + 1, now + 900) && int(c.nbf, 0, now) && int(c.iat, now - 600, now + 30)
}
export async function authorize(token, ids, get = (url,opts) => globalThis.fetch(url,opts)) {
  try {
    const parts = token.split('.')
    if (parts.length !== 3) return null
    const [a,b,sig] = parts, head = parse(a), claims = parse(b)
    if (head.alg !== 'RS256' || !head.kid || !permits(claims,ids,Math.floor(Date.now()/1000))) {
      return null
    }
    const response = await get(issuer + '/.well-known/jwks', {redirect:'manual',headers:{accept:'application/json'}})
    if (!response.ok) return null
    const jwks = await response.json()
    const jwk = jwks.keys.find(k => k.kid === head.kid && k.kty === 'RSA')
    if (!jwk) return null
    const algo = {name:'RSASSA-PKCS1-v1_5',hash:'SHA-256'}
    const key = await crypto.subtle.importKey('jwk',jwk,algo,false,['verify'])
    if (!await crypto.subtle.verify(algo,key,decode(sig),bytes.encode(a+'.'+b))) return null
    return {hash:claims.aud.slice('cockpit-inbox-'.length),actor:claims.actor_id,until:claims.iat+28800}
  } catch { return null }
}
const digest = async s => Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256',
  bytes.encode(s))), b => b.toString(16).padStart(2,'0')).join('')

export class Inbox {
  constructor(ctx,env) {
    this.ctx = ctx
    this.env = env
    const sql = this.sql = ctx.storage.sql
    sql.exec('CREATE TABLE IF NOT EXISTS sessions(hash TEXT PRIMARY KEY, actor TEXT, until INTEGER)')
    sql.exec('CREATE TABLE IF NOT EXISTS events(id TEXT PRIMARY KEY, app TEXT, platform TEXT, version TEXT, code TEXT, area TEXT, line INTEGER, exit INTEGER, at INTEGER, received INTEGER)')
    sql.exec('CREATE INDEX IF NOT EXISTS by_app ON events(app,platform,received)')
  }
  async fetch(req) {
    const r = await req.json(), sql = this.sql
    const now = Math.floor(Date.now()/1000)
    if (r.action === 'grant') {
      sql.exec('DELETE FROM sessions WHERE until <= ?', now)
      sql.exec('INSERT OR IGNORE INTO sessions VALUES (?,?,?)',r.hash,r.actor,r.until)
      return json({ok:true})
    }
    if (r.action === 'events') {
      this.ctx.storage.transactionSync(() => {
        for (const e of r.events) {
          sql.exec('INSERT OR IGNORE INTO events VALUES (?,?,?,?,?,?,?,?,?,?)',...fields.map(k=>e[k]),now)
        }
      })
      return json({accepted:r.events.length})
    }
    const session = sql.exec('SELECT actor FROM sessions WHERE hash=? AND until>?', r.hash,now).toArray()[0]
    if (!session || !this.env.MODERATOR_IDS.split(',').includes(session.actor)) return json({},403)
    const where = [], params = []
    for (const key of ['app','platform']) {
      if (r[key]) { where.push(key + ' = ?'); params.push(r[key]) }
    }
    if (r.before) { where.push('rowid <= ?'); params.push(r.before) }
    const rows = sql.exec('SELECT app,platform,version,code,area,line,exit,COUNT(*) AS count,MIN(at) AS first,MAX(at) AS last,MAX(rowid) AS seq FROM events ' +
      (where.length ? 'WHERE ' + where.join(' AND ') : '') +
      ' GROUP BY app,platform,version,code,area,line,exit ORDER BY seq DESC LIMIT 51 OFFSET ?', ...params,r.offset).toArray()
    return json({rows:rows.slice(0,50),more:rows.length>50,before:r.before || rows[0]?.seq || 0})
  }
}
export default {
  async fetch(req,env) {
    const url = new URL(req.url)
    if (req.method !== 'POST') return json({},405)
    const bearer = req.headers.get('Authorization')?.match(/^Bearer ([^ ]+)$/)?.[1]
    const ip = req.headers.get('CF-Connecting-IP') || 'unknown'
    if (!(await env.INGRESS.limit({key:ip})).success) return json({},429)
    const call = data => env.INBOX.get(env.INBOX.idFromName('cockpit-v1')).fetch(
      'https://internal/', {method:'POST',body:JSON.stringify(data)})
    if (url.pathname === '/v1/authorize') {
      const grant = bearer && await authorize(bearer,env.MODERATOR_IDS)
      return grant ? call({action:'grant',...grant}) : json({},403)
    }
    if (url.pathname === '/v1/inbox') {
      if (!ok(bearer,/^[0-9a-f]{64}$/)) return json({},403)
      const app = url.searchParams.get('app'), platform = url.searchParams.get('platform')
      const offset = Number(url.searchParams.get('offset')), before = Number(url.searchParams.get('before'))
      if ((app && !apps.includes(app)) || (platform && !platforms.includes(platform)) ||
          !int(offset,0,Number.MAX_SAFE_INTEGER) || !int(before,0,Number.MAX_SAFE_INTEGER)) return json({},400)
      return call({action:'read',hash:await digest(bearer),app,platform,offset,before})
    }
    if (url.pathname !== '/v1/events') return json({},404)
    if (!int(Number(req.headers.get('Content-Length')),1,32768)) return json({},413)
    const events = await req.json().catch(()=>null)
    if (!Array.isArray(events) || !int(events.length,1,64) || !events.every(valid)) return json({},400)
    return call({action:'events',events})
  }
}
