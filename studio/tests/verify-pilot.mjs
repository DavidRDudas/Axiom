// Independent replay of the paired shaft trial, using the packaged CLI.
import {readFileSync,writeFileSync,mkdtempSync,existsSync} from 'node:fs'
import {resolve,join} from 'node:path'
import {spawnSync} from 'node:child_process'
import assert from 'node:assert/strict'
assert(process.argv[2],'Pass a Studio test directory')
const build=resolve(process.argv[2]),dir=mkdtempSync(resolve('target/pilot-audit-'))
const read=file=>readFileSync(file,'utf8')
const check=name=>join(build,'checks',name)
const json=name=>JSON.parse(read(check(name+'.json')))
const save=(name,data)=>{
  const filename=join(dir,name)
  writeFileSync(filename,typeof data==='string'?data:JSON.stringify(data,null,2),{flag:'wx'})
  return filename
}
const near=(x,y,epsilon=1e-8)=>assert(Math.abs(x-y)<epsilon,x+' != '+y)
function cli(args,ok=true){
  const child=spawnSync(join(build,'axiom.exe'),[...args,'--json'],{encoding:'utf8',maxBuffer:16<<20})
  assert.equal(child.status,ok?0:2,child.stderr||child.stdout.slice(0,320))
  return JSON.parse(child.stdout)
}
const start=read(join(build,'Examples','PilotDrive.ax')),model=read(check('pilot.ax'))
const plan=ax=>JSON.parse(ax.split('\n')[0].slice('# @studio-physics '.length))
const spec=plan(start),[slide,feed,west,east]=spec.bodies
assert.deepEqual(plan(model),spec)
const hit=json('pilot-conflict').continuous.joint_contact,proof=json('pilot')
assert.equal(hit.stroke,'return')
assert.equal(proof.phase_repair.selected_deg,15)
assert.equal(proof.continuous.status,'verified')
assert.equal(proof.manufacturing.cases.length,32)
assert(proof.manufacturing.cases.every(c=>c.status==='passed'&&c.max_vertex_error_m<1e-10))
assert.deepEqual(proof.continuous.angular.pairs.map(p=>p.stroke),['outbound','return','all_play_states'])
assert(proof.continuous.angular.pairs.every(p=>p.status==='verified'))
const timeline=json('pilot-clip'),[rack,aux,...rotors]=timeline.tracks
const settings=save('plan.json',spec)
const rebake=join(dir,'rebake.json')
const simulation=cli(['simulate',check('pilot.ax'),'--plan',settings,'--out',rebake])
assert.deepEqual(JSON.parse(read(rebake)),timeline)
function value(track,t){
  const i=track.keys.findIndex(k=>k[0]>=t)
  assert(i>=0)
  if(!i)return track.keys[0][1]
  const [a,x]=track.keys[i-1],[b,y]=track.keys[i]
  return x+(t-a)*(y-x)/(b-a)
}
const follower=[]
for(const [i,track] of rotors.entries()){
  const body=spec.bodies[i+2],width=body.rack_backlash_deg,k=body.rack_deg_per_mm*1000
  let output=0,error=0,tests=0,holds=0
  const times=new Set(rack.keys.map(([t])=>t))
  for(let j=1;j<rack.keys.length;j++){
    const [a,x]=rack.keys[j-1],[b,y]=rack.keys[j]
    // Calculate distance beyond the currently active flank. Test every
    // interior engagement event as well as a grid between driver knots.
    const start=x*k,delta=(y-x)*k
    const slack=delta>=0?output-start:start+width-output
    const takeup=slack/Math.abs(delta)
    const fractions=[0,.125,.5,.875,1]
    if(takeup>1e-9&&takeup<1-1e-9)fractions.push(takeup)
    const expected=f=>output+Math.sign(delta)*Math.max(0,Math.abs(delta)*f-slack)
    for(const f of fractions){
      const t=a+(b-a)*f
      error=Math.max(error,Math.abs(value(track,t)-expected(f)))
      tests++
    }
    const next=expected(1)
    if(next===output&&delta!==0)holds++
    output=next
  }
  assert(error<1e-8,body.name+" error "+error)
  const extra=track.keys.filter(([t])=>!times.has(t)).length
  assert(extra>0&&track.keys.some((p,i)=>i>0&&Math.abs(p[1]-track.keys[i-1][1])<1e-10))
  follower.push({joint:body.name,width_deg:width,extra_keys:extra,tests,held_segments:holds,max_error_deg:error})
}

// Recover real contact times on the forward and return legs of the baked
// motion. Replay in static source, including the independent feed position.
function posed(returning,repaired){
  let ax=(repaired?model:start).split('\n').slice(1).join('\n')
  const q=hit.rack_mm
  const i=rack.keys.findIndex(([t,v],j)=>j>0&&(returning?
    v*1000<=q&&rack.keys[j-1][1]*1000>q:v*1000>=q&&rack.keys[j-1][1]*1000<q))
  assert(i>0)
  const [t0,x0]=rack.keys[i-1],[t1,x1]=rack.keys[i]
  const time=t0+(t1-t0)*(q/1000-x0)/(x1-x0)
  const append=(name,text)=>{
    const re=new RegExp('^'+name+' = .+$','m')
    assert(re.test(ax))
    ax=ax.replace(re,line=>line+' | '+text)
  }
  const mm=v=>v.toFixed(12)+'mm'
  for(const name of slide.members)append(name,'translate('+mm(q)+',0,0)')
  for(const name of feed.members)append(name,'translate(0,0,'+mm(value(aux,time)*1000)+')')
  if(!repaired)append('stop','translate('+mm(proof.stop_displacement_m[0]*1000)+',0,0)')
  const angles=rotors.map(track=>value(track,time))
  for(const [i,body] of [west,east].entries()){
    const angle=angles[i]
    near(angle,returning?[hit.angle_deg,hit.other_angle_deg][i]:1.5*q)
    const x=i===0?105:64
    for(const name of body.members)append(name,'translate('+x+'mm,0,55mm) | rotate(0deg,'+angle.toFixed(12)+'deg,0deg) | translate(-'+x+'mm,0,-55mm)')
  }
  const path=save((repaired?'fixed-':'before-')+(returning?'return':'forward')+'.ax',ax)
  const contacts=cli(['solve',path,'--contacts']).contacts
  assert(contacts.complete&&contacts.pairs.length===105)
  const arms=contacts.pairs.find(({a,b})=>[a,b].sort().join(',')==='tallArm,wideArm').query
  assert.equal(arms.surfaces_meet,!repaired&&returning)
  return {returning,repaired,travel_mm:q,time_s:time,angles_deg:angles,pairs:contacts.pairs.length,
    contact:arms.surfaces_meet,gap_mm:arms.solid_distance_m*1000}
}
const poses=[posed(false,false),posed(true,false),posed(false,true),posed(true,true)]

// Recompute ideal facet envelopes from the fixture dimensions and the
// inscribed radii of regular 32-gons. Compare to the independently fitted
// radial bounds with the engine's explicit numerical guard included.
const guard=1e-7,c=Math.cos(Math.PI/32)
for(const [i,fit] of proof.shaft_fits.entries()){
  near(fit.radial_gap_mm[0],1.25*c-1.2-.01-2*guard)
  near(fit.radial_gap_mm[1],1.25-1.2*c+.01+2*guard)
  near(fit.wall_lower_mm,(i?2:4)-1.255-2*guard)
  near(fit.engagement_mm,(i?8:4)-guard)
  assert.deepEqual(simulation.report[i+2].shaft_fit.radial_gap_mm,fit.radial_gap_mm)
}
const rejected=[]
function refuse(name,code,ax,document=spec,args=[]){
  const filename=join(dir,name+'.json')
  const reply=cli(['simulate',save(name+'.ax',ax),'--plan',save(name+'.plan.json',document),'--out',filename,...args],false)
  assert.equal(reply.diagnostic.code,code,reply.diagnostic.message)
  assert(!existsSync(filename))
  rejected.push({name,code,message:reply.diagnostic.message})
}
for(const r of [1.22,1.29])refuse('gap-'+r,'SHAFT_GAP',start,spec,['--set','boreRadius='+r+'mm'])
const thin=structuredClone(spec)
thin.bodies[3].shaft_fit.min_wall_mm=.8
refuse('thin','SHAFT_WALL',start,thin)
const short=structuredClone(spec)
short.bodies[2].shaft_fit.min_engagement_mm=4.1
refuse('short','SHAFT_LENGTH',start,short)
refuse('floating','SHAFT_SEAT',start.replace('translate(-105mm,19mm','translate(-105mm,19.01mm'),spec)
refuse('solid','SHAFT_TOPOLOGY',start.replace(/wideArm = difference\((extrude\(.*?\)),translate\(cylinder.*?\)\) \|/,'wideArm = $1 |'))
const invalid=structuredClone(spec)
invalid.bodies[2].rack_backlash_deg=-1
refuse('invalid','MOTION',start,invalid)
const summary={poses,follower,rebake_matches:true,shaft_fit:proof.shaft_fits,rejected}
save('audit.json',summary)
console.log(dir,JSON.stringify({poses,follower,refusals:rejected.length}))
