// Independent closed-form checks for the two new fixtures and a replay of
// the slider intersection using the CLI's solid query. All lengths in mm.
import assert from 'node:assert/strict'
import {spawnSync} from 'node:child_process'
import {mkdtempSync,readFileSync,writeFileSync} from 'node:fs'
import {join,resolve} from 'node:path'

assert(process.argv[2],'Pass a Studio test build')
const build=resolve(process.argv[2]),dir=mkdtempSync(resolve('target/profile-audit-'))
const read=name=>readFileSync(join(build,'checks',name),'utf8')
const json=name=>JSON.parse(read(name+'.json'))
const close=(a,b)=>assert(Math.abs(a-b)<1e-8,a+' != '+b)
function save(name,contents){
  const path=join(dir,name)
  writeFileSync(path,contents,{flag:'wx'})
  return path
}

const c=json('crossfeed'),p=c.continuous,m=p.mounting
assert.equal(p.status,'verified')
assert.equal(c.manufacturing.cases.length,32)
assert.equal(p.moving_fixed_pairs,(4+2+2)*5)
assert.equal(p.moving_moving_pairs,4*2+4*2+2*2)
const plan=JSON.parse(read('crossfeed.ax').split('\n')[0].slice('# @studio-physics '.length))
assert.deepEqual(plan.bodies.map(b=>b.members),p.joint_ranges.map(j=>j.members))
assert.equal(p.joint_ranges[2].coverage,'full-turn enclosure')
const area=300*150-62*30-24*9*9*Math.sin(Math.PI/12)/2
close(p.profiles.bed_top.area_mm2,area)
close(p.profiles.foundation.area_mm2,330*180-12*12)
close(m.base_min_contact_mm2,area*149.9/150)
close(m.volume_change_cm3[1],area*12*(.1/150)/1000)
close(m.volume_change_cm3[0],-m.volume_change_cm3[1])
close(p.travel_mm[0],120)
close(p.travel_mm[1],120.1)
// The 24-gon has its leftmost vertex inside the tab's Z span. The
// nearest edge of the foundation window faces the end of the notch.
close(m.stop_min_mm,(81-9)-(50.05+8)-.1)
const trueBase=64-6-45*150.1/150-.05
close(m.base_min_mm,trueBase)
close(Math.min(...c.manufacturing.cases.map(r=>r.base_edge_mm)),trueBase)
for(const row of c.manufacturing.cases){
  close(row.stop_edge_mm,81-9+row.support_x_mm-(50.05+8+row.stop_x_mm))
  close(row.base_edge_mm,64-6-45*row.width_mm/150+row.support_z_mm)
  close(row.volume_delta_cm3,area*12*row.width_error_mm/150000)
  close(row.travel_mm,120.05+row.stop_x_mm)
}
const perforated=json('perforated')
close(perforated.continuous.mounting.base_min_mm,211-1-200)

const hole=json('hole')
assert.equal(hole.manufacturing.status,'passed')
assert.equal(hole.manufacturing.cases.length,32)
assert.equal(hole.code,'INTERIOR_PARTIAL_SEAT')
function overlap(delta,a,b){return Math.max(0,Math.min(2*a,2*b,a+b-Math.abs(delta)))}
function contact(sx,sz,bx,bz,dw){
  const k=(100+dw)/100
  const x=22.75+bx-(22.125+sx),z=.625*k+bz-sz
  const edge=Math.hypot(Math.max(0,Math.abs(x)-.225),Math.max(0,Math.abs(z)-.125-.1*k))
  const area=.25**2-overlap(x,.125,.1)*overlap(z,.125,.1*k)
  return {area,edge}
}
let min=Infinity,grid=0
for(const x of [-2,0,2])for(const z of [-2,0,2])
for(const bx of [-.05,0,.05])for(const bz of [-.05,0,.05])for(const dw of [-.1,0,.1]){
  const test=contact(x,z,bx,bz,dw)
  close(test.area,.25**2)
  assert(test.edge>=.1)
  min=Math.min(min,test.edge)
  grid++
}
assert.equal(grid,243)
const w=hole.continuous.counterexample
const supported=contact(w.stop_x_mm,w.stop_z_mm,w.support_x_mm,w.support_z_mm,w.width_error_mm)
close(w.contact_mm2,supported.area)
assert(supported.area>0&&supported.area<.25**2)
assert(Math.abs(w.stop_x_mm)<2&&Math.abs(w.stop_z_mm)<2)

// Place whole moving groups at the two reported coordinates, independently
// of the time parameter, and check the actual generated solids.
const crossing=json('crossing')
assert.equal(crossing.code,'JOINT_CONFLICT')
const j=crossing.continuous.joint_contact
assert.deepEqual(j.parts,['saddle','feed'])
const [a,b]=[j.first_translation_mm,j.second_translation_mm]
assert(0<a[0]&&a[0]<120.1&&0<b[2]&&b[2]<85)
for(const x of [0,120.1])for(const z of [0,85]){
  assert(Math.abs(-98+x+35)>33||Math.abs(-48+z)>45)
}
let source=read('crossing.ax')
function shift(part,offset){
  const pattern=new RegExp('^'+part+' = .+$','m')
  assert(pattern.test(source))
  source=source.replace(pattern,line=>line+' | translate('+offset.map(v=>v.toFixed(9)+'mm').join(',')+')')
}
for(const name of plan.bodies[0].members)shift(name,a)
for(const name of plan.bodies[1].members)shift(name,b)
shift('stop',crossing.stop_displacement_m.map((x,i)=>1000*x+j.stop_offset_mm[i]))
const run=spawnSync(join(build,'axiom.exe'),['solve',save('witness.ax',source),'--contacts','--json'],
  {encoding:'utf8',maxBuffer:16<<20})
assert.equal(run.status,0,run.stderr)
const r=JSON.parse(run.stdout)
assert.equal(r.contacts.complete,true)
assert.equal(r.contacts.pairs.length,78)
const q=r.contacts.pairs.find(({a,b})=>j.parts.includes(a)&&j.parts.includes(b)).query
assert(q.surfaces_meet||q.containment)
assert.equal(q.solid_distance_m,0)
const unresolved=json('unresolved')
assert.equal(unresolved.continuous.status,'unresolved')
assert.equal(unresolved.code,'CONTINUOUS_ANGULAR_BUDGET')
const result={crossfeed_endpoint_matches:32,bed_area_mm2:area,base_lower_bound_mm:m.base_min_mm,
  actual_base_min_mm:trueBase,hole_grid_passes:grid,grid_min_gap_mm:min,interior_contact_mm2:supported.area,
  interior_support_percent:100*supported.area/.0625,slider_corner_cases_clear:4,joint_contact:j,
  solid_check:{containment:q.containment,surfaces_meet:q.surfaces_meet,distance_m:q.solid_distance_m}}
save('profiles.json',JSON.stringify(result,null,2))
console.log(dir,result)
