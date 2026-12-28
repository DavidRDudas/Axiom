// Independent exact audit of the rectangular carriage and an interior
// obstruction missed by a three-level grid. No Studio geometry code is used.
import assert from 'node:assert/strict'
import {spawnSync} from 'node:child_process'
import {mkdtempSync,readFileSync,writeFileSync} from 'node:fs'
import {join,resolve} from 'node:path'

assert(process.argv[2],'Pass a Studio test build')
const build=resolve(process.argv[2]), checks=join(build,'checks')
const work=mkdtempSync(resolve('target/continuous-audit-'))
const input=name=>join(checks,name)
const read=name=>readFileSync(input(name),'utf8')
const write=(name,data)=>{
  const path=join(work,name)
  writeFileSync(path,typeof data==='string'?data:JSON.stringify(data,null,2),{flag:'wx'})
  return path
}
function run(...args){
  const r=spawnSync(join(build,'axiom.exe'),[...args,'--json'],{encoding:'utf8',maxBuffer:16<<20})
  if(r.status!==0)throw Error(r.stderr||r.stdout||r.error)
  return JSON.parse(r.stdout)
}
const min=xs=>xs.reduce((a,b)=>a<b?a:b),max=xs=>xs.reduce((a,b)=>a>b?a:b)
const abs=x=>x<0n?-x:x
const {continuous:c,manufacturing:m}=JSON.parse(read('tolerance.json'))
assert.equal(c.status,'verified')
assert.equal(c.moving_fixed_pairs,182)
assert.equal(c.stationary_clear_pairs,20)
const exact=c.exact,U=BigInt(exact.length_divisor)
assert.equal(U,2n**192n)
assert.equal(BigInt(exact.volume_divisor),6000n*U**3n)
function scaled(v){
  const n=v*2**192
  assert(Number.isInteger(n))
  return BigInt(n)
}
function obj(file){
  const dest=join(work,file+'.obj')
  run('export',input(file),'--out',dest)
  const solids={},all=[null]
  let part
  for(const line of readFileSync(dest,'utf8').split(/\r?\n/)){
    const [kind,...rest]=line.split(' ')
    if(kind==='o')part=solids[rest[0]]={v:[],f:[]}
    if(kind==='v'){
      const p=rest.map(k=>scaled(Number(k))*1000n)
      part.v.push(p);all.push(p)
    }
    if(kind==='f')part.f.push(rest.map(i=>all[Number(i)]))
  }
  return solids
}
const old=obj('before.ax'),parts=obj('toleranced.ax')
const s=scaled(m.stop_xz_plus_minus_mm),b=scaled(m.support_xz_plus_minus_mm),w=scaled(m.support_width_plus_minus_mm)/2n
const q=min(parts.stop.v.map(p=>p[0]))-max(parts.saddle.v.map(p=>p[0]))
assert.deepEqual(exact.travel_mm.map(BigInt),[q-s,q+s])
assert(q-s>=120n*U&&q+s<BigInt(exact.free_excursion_mm))
function cap(solid,extreme){
  const y=extreme(solid.v.map(p=>p[1]))
  const points=solid.v.filter(p=>p[1]===y)
  assert.equal(points.length,4)
  return [0,2].map(i=>[min(points.map(p=>p[i])),max(points.map(p=>p[i]))])
}
function gaps(foot,support,d){
  const lower=cap(foot,min),upper=cap(support,max)
  return min(lower.flatMap(([a,z],i)=>[a-upper[i][0]-d[i],upper[i][1]-z-d[i]]))
}
const seat=gaps(parts.stop,parts.railBed,[s+b,s+b+w])
const base=gaps(parts.railBed,parts.base,[b,b+w])
assert.equal(BigInt(exact.stop_min_mm),seat)
assert.equal(BigInt(exact.base_min_mm),base)
assert(seat>=6n*U&&base>=6n*U)
// Integrate volume via signed area projected on XY times mean Z.
// Width error changes only Z, so the volume is affine in that error.
function volume6(solid,d){
  const shifted=z=>z+(z>0n?d:-d)
  return abs(solid.f.reduce((sum,[a,b,c])=>{
    const twiceArea=(b[0]-a[0])*(c[1]-a[1])-(b[1]-a[1])*(c[0]-a[0])
    return sum+twiceArea*(shifted(a[2])+shifted(b[2])+shifted(c[2]))
  },0n))
}
const changes=[-w,w].map(e=>volume6(parts.railBed,e)-volume6(old.railBed,0n))
assert.deepEqual(exact.volume_change_cm3.map(BigInt),changes)
assert(max(changes)<=10n*BigInt(exact.volume_divisor))

const hidden=JSON.parse(read('hidden.json'))
assert.equal(hidden.manufacturing.cases.length,32)
assert(hidden.manufacturing.cases.every(r=>r.status==='passed'))
assert.equal(hidden.status,'refused')
const zone=hidden.continuous.stop_collision_xz_mm
assert.equal(zone.length,4)
for(const [i,bound] of [.4,.85,.4,.85].entries())assert(Math.abs(zone[i]-bound)<1e-8)
const witness=hidden.continuous.counterexample
const source=read('hidden.ax')
const plan=JSON.parse(source.split('\n')[0].slice('# @studio-physics '.length))
plan.bodies[0].obstacles=['bed','plinth','pin','tab']
const spec=write('plan.json',plan)
function trial(key,x,z,bx,bz,dw){
  const v=source.replace('translate(0.125mm,10mm,0)','translate('+(22.125+x)+'mm,10mm,'+z+'mm)')
    .replace('box(400mm,10mm,100mm)','box(400mm,10mm,'+(100+dw)+'mm)')
    .replace('translate(0,-5mm,0)','translate('+bx+'mm,-5mm,'+bz+'mm)')
  const file=write(key+'.ax',v)
  const {contacts}=run('solve',file,'--contacts')
  assert(contacts.complete&&contacts.pairs.length===10)
  const q=contacts.pairs.find(({a,b})=>[a,b].includes('tab')&&[a,b].includes('pin')).query
  if(key==='witness'){
    assert(q.containment||q.surfaces_meet)
    assert.equal(q.solid_distance_m,0)
    return {x,z,containment:q.containment,surfaces_meet:q.surfaces_meet}
  }
  assert(q.solid_distance_m>0)
  const sim=run('simulate',file,'--plan',spec,'--out',join(work,key+'.json'))
  const hit=sim.report[0].impacts[0]
  assert.equal(hit.obstacle,'tab')
  assert(Math.abs(hit.position*1000-(122+x))<1e-8)
  return q.solid_distance_m*1000
}
let trials=0,closest=Infinity
for(const x of [-2,0,2])for(const z of [-2,0,2])
for(const bx of [-.05,0,.05])for(const bz of [-.05,0,.05])for(const dw of [-.1,0,.1]){
  closest=Math.min(closest,trial('grid'+trials++,x,z,bx,bz,dw))
}
assert.equal(trials,243)
assert(Math.abs(witness.stop_x_mm-.625)<1e-8&&Math.abs(witness.stop_z_mm-.625)<1e-8)
const failure=trial('witness',witness.stop_x_mm,witness.stop_z_mm,0,0,0)
const summary={exact_carriage_travel_and_margins:true,exact_volume_bounds:true,
  pin_grid_passes:trials,closest_grid_gap_mm:closest,stop_collision_xz_mm:zone,interior_failure:failure}
write('audit.json',summary)
console.log(work,summary)
