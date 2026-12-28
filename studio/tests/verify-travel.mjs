// Replay Studio's carriage outputs using a separate linear probe, explicit pair
// queries, face bounds, OBJ positions and a closed-form first-impact time.
import assert from 'node:assert/strict'
import {spawnSync} from 'node:child_process'
import {readFileSync, writeFileSync, mkdtempSync} from 'node:fs'
import {join, resolve} from 'node:path'

assert(process.argv[2], 'Pass a fresh Studio test build directory under target/')
const build = resolve(process.argv[2]), root = join(build, 'checks')
const dir = mkdtempSync(resolve('target/travel-replay-'))
const input = name => join(root, name)
const read = file => readFileSync(file, 'utf8')
function write(name, data) {
  const path = join(dir, name)
  writeFileSync(path, JSON.stringify(data, null, 2), {flag:'wx'})
  return path
}
function run(...args) {
  const p = spawnSync(join(build, 'axiom.exe'), [...args, '--json'], {encoding:'utf8', maxBuffer: 16<<20})
  if (!p.stdout) throw p.error ?? new Error(p.stderr)
  const result = JSON.parse(p.stdout)
  assert.equal(p.status, args[0]==='sweep' && result.status==='contact' ? 1 : 0, p.stderr || p.stdout.slice(0,300))
  return result
}
function near(a,b,tol=1e-10) {
  assert(Math.abs(a-b)<=tol, 'Expected '+b+', found '+a)
}
const toleranced=process.argv[3]==='--toleranced'
const mounted=toleranced||process.argv[3]==='--mounted'
const model=toleranced?'toleranced.ax':mounted?'mounted.ax':'after.ax'
const nominal=toleranced ? .12005 : .12
const increase=toleranced?5.3:mounted?5:0
const report = JSON.parse(read(input(toleranced?'tolerance.json':mounted?'mount.json':'redesign.json')))
const plan = JSON.parse(read(input('plan.json')))
const [b] = plan.bodies
const {name, kind, pivot_part, members, axis} = b
assert.deepEqual(axis,[1,0,0])
assert.equal(plan.bodies.length,1)
assert.equal(b.initial,0)
assert.deepEqual(b.obstacles,['stop'])
assert.deepEqual(b.limits,[0,.13])
const probe = write('probe.json', {name:'Check',tracks:[{name,kind,pivot_part,members,axis,keys:[[0,0],[1,.13]]}]})
// Use the face-independent position stream to compare every original vertex
// with its rest and impact locations. The UI checks triangle corners separately.
function positions(file) {
  const result = new Map()
  let vertices
  for(const line of read(file).split(/\r?\n/)) {
    if(line.startsWith('o ')) result.set(line.slice(2),vertices=[])
    if(line.startsWith('v ')) vertices.push(line.slice(2).split(' ').map(Number))
  }
  assert.equal(result.size,27)
  return result
}
// These particular rectangular contact faces have four vertices each.
// Measure them directly from the exported mesh, independently of Studio's clipping.
function contact(vertices,foot,support){
  function rectangle(name,limit){
    const v=vertices.get(name)
    const y=limit(...v.map(p=>p[1]))
    const face=v.filter(p=>Math.abs(p[1]-y)<1e-12)
    assert.equal(face.length,4)
    const axes=[0,2].map(j=>[...new Set(face.map(p=>p[j]*1000))].sort((a,b)=>a-b))
    for(const a of axes)assert.equal(a.length,2)
    for(const x of axes[0])for(const z of axes[1])assert(face.some(p=>p[0]*1000===x&&p[2]*1000===z))
    return {y,axes}
  }
  const f=rectangle(foot,Math.min),s=rectangle(support,Math.max)
  near(f.y,s.y)
  const margin=Math.min(...f.axes.flatMap(([a,b],j)=>[a-s.axes[j][0],s.axes[j][1]-b]))
  assert(margin>0)
  return {edge_margin_mm:margin,bearing_mm2:f.axes.reduce((area,[a,b])=>area*(b-a),1)}
}
const posed=positions(input(toleranced?'toleranced-hit.obj':mounted?'mounted-hit.obj':'redesign-hit.obj'))
let original, vertexCount=0, maxRestError=0, maxImpactError=0
const summaries = []
for (const [file, goal] of [['before.ax',.0955],[model,nominal]]) {
  const src = input(file)
  assert.deepEqual(JSON.parse(read(src).split('\n')[0].replace(/^# @studio-physics /,'')),plan)
  const mesh=join(dir,file+'.obj')
  run('export',src,'--out',mesh)
  const vertices=positions(mesh)
  if(!original) original=vertices
  else for(const [part,points] of original){
    const rest=vertices.get(part), hit=posed.get(part)
    assert.equal(rest.length,points.length)
    assert.equal(hit.length,points.length)
    vertexCount+=points.length
    for(const [i,p] of points.entries()){
      const delta=part==='stop' ? nominal-.0955 : 0
      const growth=mounted&&part==='railBed' ? Math.sign(p[2])*increase/2000 : 0
      const stroke=members.includes(part)?nominal:0
      maxRestError=Math.max(maxRestError,Math.hypot(...p.map((v,j)=>rest[i][j]-v-(j===0?delta:j===2?growth:0))))
      maxImpactError=Math.max(maxImpactError,Math.hypot(...p.map((v,j)=>hit[i][j]-v-(j===0?delta+stroke:j===2?growth:0))))
    }
  }
  const {parts,contacts} = run('solve',src,'--contacts')
  assert(contacts.complete && contacts.pairs.length===351)
  const bounds = Object.fromEntries(parts.map(p=>[p.name,p.bounds]))
  near(bounds.stop.min[0]-bounds.saddle.max[0],goal)
  const fixed = parts.map(p=>p.name).filter(p=>!members.includes(p))
  const hits = []
  let pairs = 0
  for(const mover of members) for(const part of fixed) {
    if(file==='before.ax' && part!=='stop') continue
    const {sweep:q,status} = run('sweep',src,'--motion',probe,'--pair',mover+':'+part)
    assert(!q.initial_overlap_or_touch && q.segments_tested===1)
    assert.equal(status,q.first_contact_s===null?'clear':'contact')
    pairs++
    if(q.first_contact_s!==null) hits.push({mover,part,contact_m:.13*q.first_contact_s})
  }
  hits.sort((a,b)=>a.contact_m-b.contact_m)
  assert.equal(hits[0].part,'stop')
  assert.equal(hits[0].mover,'saddle')
  near(hits[0].contact_m,goal)
  assert(hits.every(h=>h.part==='stop'||h.contact_m>goal+1e-8))
  assert.equal(pairs,file===model?182:13)
  const seat=contact(vertices,'stop','railBed')
  const base=contact(vertices,'railBed','base')
  const claimed=file===model?report.candidate_mount:report.original_mount
  near(seat.bearing_mm2,121)
  near(seat.edge_margin_mm,file===model?3.5+increase/2:3.5)
  near(claimed.bearing_mm2,seat.bearing_mm2)
  near(claimed.edge_margin_mm,seat.edge_margin_mm)
  const [ax,az,bx,bz]=claimed.edge_span_local_xz_mm
  near(Math.hypot(ax-bx,az-bz),seat.edge_margin_mm)
  const summary={file,pairs,hits,seat,base}
  if(mounted&&file===model){
    near(base.edge_margin_mm,7)
    near(base.bearing_mm2,300*(120+increase))
    near(report.foundation_mount.edge_margin_mm,base.edge_margin_mm)
    near(report.foundation_mount.bearing_mm2,base.bearing_mm2)
    // A central slice loses four right triangles of side 2 mm to the bevel.
    summary.added_volume_cm3=(304*6-4*2*2/2)*increase/1000
    near(report.added_volume_cm3,summary.added_volume_cm3)
    assert(summary.added_volume_cm3<=report.volume_budget_cm3)
    assert.equal(report.locked_parts.length,25)
  }
  summaries.push(summary)
}
near(report.original_travel_m,summaries[0].hits[0].contact_m)
near(report.verified_travel_m,summaries[1].hits[0].contact_m)

// No horizontal gravity or drive. Up to contact, solve m*x'' + c*x' + k*(x-e)=0.
assert(!b.drive && !plan.gravity[0])
const a=b.damping/(2*b.mass_kg), w=Math.sqrt(b.spring/b.mass_kg-a*a)
const x=t=>b.equilibrium+Math.exp(-a*t)*(-b.equilibrium*Math.cos(w*t)+
  (b.velocity-a*b.equilibrium)*Math.sin(w*t)/w)
let lo=0, hi=.5
assert(x(lo)<nominal && x(hi)>nominal)
for(let i=0;i<64;i++){
  const mid=(lo+hi)*.5
  if(x(mid)<nominal)lo=mid
  else hi=mid
}
const trials=[]
for(const factor of [1,2,4]){
  const hz=plan.hz*factor
  const spec=write(hz+'.json',{...plan,hz,steps:plan.steps*factor})
  const clip=join(dir,hz+'-clip.json')
  const result=run('simulate',input(model),'--plan',spec,'--out',clip)
  const impact=result.report[0].impacts[0]
  assert.equal(impact.obstacle,'stop')
  near(impact.position,nominal)
  near(impact.outgoing,-b.restitution*impact.incoming)
  if(factor===1){
    near(report.first_stop_impact.time_s,impact.time_s)
    assert.deepEqual(JSON.parse(read(input(toleranced?'toleranced-clip.json':mounted?'mounted-clip.json':'after-clip.json'))),JSON.parse(read(clip)))
  }
  trials.push({hz,first_impact_s:impact.time_s,absolute_error_s:Math.abs(impact.time_s-hi)})
}
assert(trials[2].absolute_error_s<trials[0].absolute_error_s && trials[0].absolute_error_s<.0001)
assert(vertexCount>0&&maxRestError<1e-10&&maxImpactError<1e-8)
// The independent GLB reader checks that each corner equals its rounded OBJ counterpart.
const rounded=new Map([...posed].map(([part,points])=>[part,points.map(p=>p.map(Math.fround))]))
const glb={seat:contact(rounded,'stop','railBed'),base:contact(rounded,'railBed','base')}
for(const part of ['seat','base']){
  near(glb[part].edge_margin_mm,summaries[1][part].edge_margin_mm,2e-5)
  near(glb[part].bearing_mm2,summaries[1][part].bearing_mm2,.02)
}
const summary={summaries,glb,vertexCount,maxRestError,maxImpactError,analytic_first_impact_s:hi,trials}
write('result.json',summary)
console.log(dir,JSON.stringify(summary,null,2))
