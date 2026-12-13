import test from 'node:test'
import assert from 'node:assert/strict'
import {DatabaseSync} from 'node:sqlite'
import {createHash, generateKeyPairSync, sign} from 'node:crypto'
import worker, {authorize, Inbox, valid} from './worker.mjs'

const sample = {id:'1'.repeat(32),app:'Cockpit',platform:'windows',version:'0.2.97',
  code:'cua_native_pipe',area:'computer_use',line:0,exit:null,at:1797124150}
const now = Math.floor(Date.now()/1000)
const token = 'd'.repeat(64)
const hash = createHash('sha256').update(token).digest('hex')
test('only the original authorized GitHub workflow on main can sign a reader in', async () => {
  const claims = {aud:'cockpit-inbox-'+hash,iss:'https://token.actions.githubusercontent.com',
    actor_id:'12',repository_id:'1462268486',repository:'M4QSZ/agent-orchestrator',ref:'refs/heads/main',
    workflow_ref:'M4QSZ/agent-orchestrator/.github/workflows/bug-inbox.yml@refs/heads/main',
    run_attempt:'1',event_name:'workflow_dispatch',iat:now,nbf:now-2,exp:now+300}
  const {privateKey,publicKey} = generateKeyPairSync('rsa',{modulusLength:2048})
  const jwks = async () => Response.json({keys:[{...publicKey.export({format:'jwk'}),kid:'1'}]})
  const make = (c) => {
    const body = [{alg:'RS256',kid:'1'},c].map(s=>Buffer.from(JSON.stringify(s)).toString('base64url')).join('.')
    return body+'.'+sign('sha256', Buffer.from(body),privateKey).toString('base64url')
  }
  assert.equal((await authorize(make(claims),'12',jwks)).hash,hash)
  for (const patch of [{actor_id:'3'},{ref:'refs/heads/fork'},{workflow_ref:'other'},
    {exp:now-1},{repository_id:'44'},{run_attempt:'2'},{event_name:'pull_request'},{aud:'oops'}]) {
    assert.equal(await authorize(make({...claims,...patch}),'12',jwks),null)
  }
  assert.equal(await authorize(make(claims).slice(0,-5)+'aaaaa','12',jwks),null)
})
test('no free text, unknown keys, arbitrary tools, usernames or raw logs', () => {
  assert.ok(valid(sample))
  for (const change of [{args:'secret'},{prompt:'x'},{code:'x'},{area:'user'},
    {id:'no'},{platform:'invalid'},{version:'user-built'},{exit:'-1'},{at:null}]) {
    assert.equal(valid({...sample,...change}),false)
  }
})
test('write only, exact retry, repeats, filters, paging, revoked session',async () => {
  const db = new DatabaseSync(':memory:')
  const storage = {sql:{exec:(q,...args)=>({rows:db.prepare(q).all(...args),toArray(){return this.rows}})},transactionSync:f=>f()}
  const env = {MODERATOR_IDS:'12',INGRESS:{limit:async()=>({success:true})}}
  const obj = new Inbox({storage},env)
  env.INBOX = {idFromName:s=>s,get:()=>({fetch:(url,init)=>obj.fetch(new Request(url,init))})}
  const send = (path,body=[],key='') => {
    const data=JSON.stringify(body)
    return worker.fetch(new Request('https://test/v1/'+path,{method:'POST',body:data,
      headers:{'Content-Length':String(data.length),'Authorization':'Bearer '+key}}),env)
  }
  assert.equal((await send('inbox',[],token)).status,403)
  assert.equal((await send('events',[{...sample,note:'abc'}])).status,400)
  assert.equal((await send('events',[sample,sample,{...sample,id:'2'.repeat(32)},
    {...sample,id:'3'.repeat(32),platform:'ios',app:'Cluster'}])).status,200)
  await env.INBOX.get().fetch('https://internal/',{method:'POST',body:JSON.stringify({action:'grant',hash,actor:'12',until:now+60})})
  assert.equal((await send('inbox',[],'1'.repeat(64))).status,403)
  const read = async q => (await send('inbox'+q,[],token)).json()
  assert.equal((await read('')).rows.length,2)
  assert.equal((await read('?app=Cockpit&platform=windows')).rows[0].count,2)
  assert.equal((await read('?app=Cockpit&platform=ios')).rows.length,0)
  assert.equal((await send('events',Array.from({length:60},(_,i)=>({...sample,id:(100+i).toString(16).padStart(32,'0'),line:10+i})))).status,200)
  const first = await read('')
  assert.equal(first.more,true)
  await send('events',[{...sample,id:'f'.repeat(32),line:9999}])
  assert.equal((await read('?offset=50&before='+first.before)).rows.length,12)
  env.MODERATOR_IDS='15'
  assert.equal((await send('inbox',[],token)).status,403)
  db.close()
})
