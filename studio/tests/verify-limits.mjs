// Independent reconstruction of the carriage at three values per input.
// No Studio source editing, placement or margin code is reused. The CLI
// provides mesh evaluation and dynamics. Distances are checked analytically.
import assert from 'node:assert/strict'
import {spawnSync} from 'node:child_process'
import {mkdtempSync, readFileSync, writeFileSync} from 'node:fs'
import {join,resolve} from 'node:path'

assert(process.argv[2],'Pass the test build directory')
const build=resolve(process.argv[2]), checks=join(build,'checks')
const dir=mkdtempSync(resolve('target/limits-grid-'))
const read=file=>readFileSync(join(checks,file),'utf8')
const json=file=>JSON.parse(read(file))
const design=read('toleranced.ax'), previous=read('mounted.ax')
const record=json('tolerance.json').manufacturing
const expected=json('plan.json')
const oldPlan=JSON.parse(previous.split('\n')[0].slice('# @studio-physics '.length))
assert.deepEqual(expected,oldPlan)
const fixed=json('tolerance.json').stationary
assert.equal(fixed.length,14)
const all=structuredClone(expected)
all.bodies[0].obstacles=fixed
const plan=join(dir,'all.json')
writeFileSync(plan,JSON.stringify(all),{flag:'wx'})
function run(...args){
  const result=spawnSync(join(build,'axiom.exe'),[...args,'--json'],{encoding:'utf8',maxBuffer:16<<20})
  if(result.status!==0)throw Error(result.stderr||result.stdout||result.error)
  return JSON.parse(result.stdout)
}
function near(a,b,tol=1e-8){assert(Math.abs(a-b)<=tol,'Expected '+b+' received '+a)}
function variant(source,key,sx,sz,bx,bz,dw){
  const width=Number(source.match(/^param railBedMountWidth = ([.\d]+)mm/m)[1])+dw
  const shift=Number(source.match(/^param stopTravelOffset = ([.\d]+)mm/m)[1])
  // Change the original placements directly, leaving the Studio-generated
  // axial translation intact. This does not use its trial translation suffix.
  const body=source.replace('length/4,44mm+lift,51mm',(80+sx)+'mm,44mm+lift,'+(51+sz)+'mm')
    .replace('translate(0,25mm,0)','translate('+bx+'mm,25mm,'+bz+'mm)')
    .replace(/param railBedMountWidth = [\d.]+mm/,'param railBedMountWidth = '+width+'mm')
  const file=join(dir,key+'.ax')
  writeFileSync(file,body,{flag:'wx'})
  const result=run('solve',file,'--contacts')
  assert(result.contacts.complete&&result.contacts.pairs.length===351)
  const p=Object.fromEntries(result.parts.map(o=>[o.name,o]))
  const bounds=name=>p[name].bounds
  const travel=(bounds('stop').min[0]-bounds('saddle').max[0])*1000
  near(travel,95.5+shift+sx)
  near(bounds('railBed').max[2]*1000,width/2+bz)
  near(bounds('railBed').min[0]*1000,-152+bx)
  near(bounds('stop').min[2]*1000,43.5+sz)
  // The bevel removes 2 mm at the edges of both opposing horizontal
  // faces. The base top has a 3 mm bevel. Test all four sides in XZ.
  function margin(foot,bed,bevelA,bevelB){
    const f=bounds(foot),b=bounds(bed)
    near(f.min[1],b.max[1])
    return Math.min(...[0,2].flatMap(j=>[(f.min[j]-b.min[j])*1000,(b.max[j]-f.max[j])*1000]))+bevelA-bevelB
  }
  const edge=margin('stop','railBed',2,2),base=margin('railBed','base',2,3)
  const added=(width-124)*(304*6-8)/1000
  near((p.railBed.signed_volume-originalVolume)*1e6,added)
  const sim=run('simulate',file,'--plan',plan,'--out',join(dir,key+'-clip.json'))
  const hit=sim.report[0].impacts[0]
  assert.equal(hit.obstacle,'stop')
  near(hit.position*1000,travel)
  return {sx,sz,bx,bz,dw,travel,edge,base,added,hit_s:hit.time_s}
}
const originalVolume=run('eval',join(checks,'before.ax')).parts.find(p=>p.name==='railBed').signed_volume
const prior=variant(previous,'prior',-.05,.05,.05,-.05,-.1)
near(prior.travel,119.95)
near(prior.edge,5.85)
const levels=[-.05,0,.05],rows=[]
let corners=0
for(const sx of levels)for(const sz of levels)for(const bx of levels)for(const bz of levels)for(const dw of [-.1,0,.1]){
  const r=variant(design,'case-'+rows.length,sx,sz,bx,bz,dw)
  assert(r.edge>=6-1e-8&&r.base>=6-1e-8&&r.added<=10+1e-8&&r.travel>=120-1e-8)
  if(sx&&sz&&bx&&bz&&dw){
    const match=record.cases.filter(x=>x.stop_x_mm===sx&&x.stop_z_mm===sz&&x.support_x_mm===bx&&x.support_z_mm===bz&&x.width_error_mm===dw)
    assert.equal(match.length,1)
    const [x]=match
    near(r.travel,x.travel_mm);near(r.edge,x.stop_edge_mm);near(r.base,x.base_edge_mm)
    near(r.added,x.volume_delta_cm3);near(r.hit_s,x.first_impact_s)
    corners++
  }
  rows.push(r)
}
assert.equal(corners,32)
assert.equal(rows.length,243)
const range=k=>[Math.min(...rows.map(r=>r[k])),Math.max(...rows.map(r=>r[k]))]
const summary={cases:rows.length,matched_endpoint_cases:corners,prior_adverse:prior,travel_mm:range('travel'),
    stop_edge_mm:range('edge'),base_edge_mm:range('base'),added_cm3:range('added'),first_impact_s:range('hit_s')}
writeFileSync(join(dir,'grid.json'),JSON.stringify({summary,rows},null,2),{flag:'wx'})
console.log(dir,summary)
