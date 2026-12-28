// Cross-check the angular examples from their original drawings and reports.
// The contact replay poses whole groups as static solids, outside Studio.
import {readFileSync,writeFileSync,mkdtempSync} from 'node:fs'
import {resolve,join} from 'node:path'
import {spawnSync} from 'node:child_process'
import assert from 'node:assert/strict'

assert(process.argv[2],'Pass a Studio test build')
const build=resolve(process.argv[2]),dir=mkdtempSync(resolve('target/arc-audit-'))
const source=name=>readFileSync(join(build,'Examples',name+'.ax'),'utf8')
const read=name=>JSON.parse(readFileSync(join(build,'checks',name+'.json')))
const write=(name,data)=>{
  const file=join(dir,name)
  writeFileSync(file,typeof data==='string'?data:JSON.stringify(data,null,2),{flag:'wx'})
  return file
}
const near=(a,b,tol=1e-9)=>assert(Math.abs(a-b)<=tol,a+' != '+b)
function cli(...args){
  const p=spawnSync(join(build,'axiom.exe'),[...args,'--json'],{encoding:'utf8',maxBuffer:16<<20})
  assert.equal(p.status,0,p.stderr||p.stdout.slice(0,500))
  return JSON.parse(p.stdout)
}
const plan=ax=>JSON.parse(ax.split('\n')[0].slice('# @studio-physics '.length))
const rad=degrees=>degrees*Math.PI/180
function replay(name){
  const r=read(name),j=r.continuous.joint_contact
  assert.equal(r.code,'ANGULAR_CONFLICT')
  assert.deepEqual(j.parts,['bar','saddle'])
  const angle=rad(j.angle_deg),travel=j.rack_mm
  assert(travel>=0&&travel<=120.1)
  if(j.linked)near(j.angle_deg,travel*5)
  const c=Math.cos(angle),s=Math.sin(angle)
  const [x,y,z]=j.rotated_vertex_mm
  near(Math.abs(c*(x+100)-s*(z+46)),16)
  near(Math.abs(s*(x+100)+c*(z+46)),3)
  near(Math.abs(y-20.5),2.5)
  const depth=Math.min(20-Math.abs(x+98-travel),11-Math.abs(y-21),30-Math.abs(z))
  assert(depth>0)
  let ax=source(j.linked?'RackDrive':'IndexConflict')
  if(j.linked)ax=ax.replace('"rack_deg_per_mm":2','"rack_deg_per_mm":5')
  function append(part,operation){
    const binding=new RegExp('^'+part+' = .+$','m')
    assert(binding.test(ax))
    ax=ax.replace(binding,line=>line+' | '+operation)
  }
  const [slider,,index]=plan(ax).bodies
  for(const part of index.members)
    append(part,'translate(100mm,-11mm,46mm) | rotate(0deg,'+j.angle_deg.toFixed(12)+'deg,0deg) | translate(-100mm,11mm,-46mm)')
  for(const part of slider.members)append(part,'translate('+travel.toFixed(12)+'mm,0,0)')
  append('stop','translate('+(1000*r.stop_displacement_m[0]+j.stop_offset_mm[0]).toFixed(12)+'mm,0,0)')
  const check=cli('solve',write(name+'-pose.ax',ax),'--contacts')
  assert(check.contacts.complete&&check.contacts.pairs.length===78)
  const hit=check.contacts.pairs.find(({a,b})=>j.parts.includes(a)&&j.parts.includes(b)).query
  assert(hit.surfaces_meet||hit.containment)
  assert.equal(hit.solid_distance_m,0)
  return {angle_deg:j.angle_deg,slider_mm:travel,vertex_depth_mm:depth,surfaces_meet:hit.surfaces_meet}
}

const free=replay('index-conflict'),fast=replay('rack-fast')
const fixed=read('repair'),limited=read('limited'),rack=read('rack')
for(const r of [fixed,limited,rack])assert.equal(r.continuous.status,'verified')
for(const r of [fixed,rack]){
  assert.equal(r.manufacturing.cases.length,32)
  assert(r.manufacturing.cases.every(row=>row.status==='passed'))
  assert.equal(r.continuous.moving_fixed_pairs,40)
  assert.equal(r.continuous.moving_moving_pairs,20)
}
assert.deepEqual(fixed.hinge_repair.selected_mm,[0,0,-.38])
assert.deepEqual(limited.continuous.joint_ranges[2].range_deg,[-55,55])
const radius=Math.hypot(16,3)
const repairedGap=46+.38-30-radius
const span=a=>16*Math.sin(rad(a))+3*Math.cos(rad(a))
const limitedGap=46-30-span(55)
assert(repairedGap>.1&&limitedGap>1)
// From 0 to 30 mm the angle stays within 60 degrees, below the
// maximum of the support function. Beyond 30 mm the saddle has passed
// any point in the rotor disk that could reach its Z span.
const earlyGap=46-30-span(60)
const laterGap=(-118+30)-(-100+Math.sqrt(16*16+3*3-16*16))
assert(earlyGap>0&&laterGap>0)
assert.equal(rack.continuous.joint_ranges[2].rack_deg_per_mm,2)
const timeline=read('rack-clip')
const [slide,,wheel]=timeline.tracks
assert.equal(slide.keys.length,wheel.keys.length)
let max=0,returns=0
for(let i=1;i<slide.keys.length;i++){
  const [sa,sb]=slide.keys.slice(i-1,i+1),[wa,wb]=wheel.keys.slice(i-1,i+1)
  assert.equal(sa[0],wa[0]);assert.equal(sb[0],wb[0])
  if(sb[1]<sa[1])returns++
  for(const u of [0,.125,.5,.875,1]){
    const angle=wa[1]*(1-u)+wb[1]*u
    const distance=sa[1]*(1-u)+sb[1]*u
    max=Math.max(max,Math.abs(angle-2000*distance))
  }
}
assert(returns&&max<1e-10)
const spec=plan(source('RackDrive'))
const result=cli('simulate',join(build,'checks','rack.ax'),'--plan',write('plan.json',spec),'--out',join(dir,'rebaked.json'))
assert.deepEqual(JSON.parse(readFileSync(join(dir,'rebaked.json'))),timeline)
near(result.report[2].pivot_inertia_kg_m2*rad(2000)**2,rack.reflected_mass_kg,1e-12)
const summary={free,fast,repair_min_gap_mm:repairedGap,limited_min_gap_mm:limitedGap,
  linked_early_z_gap_mm:earlyGap,linked_later_x_separation_mm:laterGap,
  reflected_mass_kg:rack.reflected_mass_kg,keys:slide.keys.length,max_relation_error_deg:max,
  return_segments:returns,rebake_matches:true}
write('angular.json',summary)
console.log(dir,summary)
