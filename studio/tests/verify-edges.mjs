// Independent checks on the TwinIndex fixture. Static CLI contact queries
// operate on the whole assembly. The analytic distance uses both sections.
import {readFileSync,writeFileSync,mkdtempSync} from 'node:fs'
import {resolve,join} from 'node:path'
import {spawnSync} from 'node:child_process'
import assert from 'node:assert/strict'

assert(process.argv[2],'Pass a Studio test build')
const build=resolve(process.argv[2]),dir=mkdtempSync(resolve('target/edge-audit-'))
const read=name=>readFileSync(join(build,'checks',name),'utf8')
const data=name=>JSON.parse(read(name+'.json'))
const write=(name,body)=>{
  const path=join(dir,name)
  writeFileSync(path,typeof body==='string'?body:JSON.stringify(body,null,2),{flag:'wx'})
  return path
}
const original=readFileSync(join(build,'Examples','TwinIndex.ax'),'utf8')
const repaired=read('twin-repair.ax'),report=data('twin-repair'),phase=report.phase_repair
const spec=ax=>JSON.parse(ax.split('\n')[0].slice('# @studio-physics '.length))
const plan=spec(original)
const [slide,,west,east]=plan.bodies
const close=(a,b,eps=1e-9)=>assert(Math.abs(a-b)<eps,a+' != '+b)
const rad=x=>x*Math.PI/180
const spin=([x,z],a)=>[x*Math.cos(a)+z*Math.sin(a),z*Math.cos(a)-x*Math.sin(a)]
const sub=(a,b)=>a.map((x,i)=>x-b[i])
const dot=(a,b)=>a.reduce((s,x,i)=>s+x*b[i],0)
const cross=([x,y,z],[a,b,c])=>[y*c-z*b,z*a-x*c,x*b-y*a]
function cli(...args){
  const p=spawnSync(join(build,'axiom.exe'),[...args,'--json'],{encoding:'utf8',maxBuffer:16<<20})
  assert.equal(p.status,0,p.stderr||p.stdout.slice(0,500))
  return JSON.parse(p.stdout)
}
function prism(part){
  const binding=original.split('\n').find(line=>line.startsWith(part+' = extrude('))
  const [height,...xy]=binding.split('extrude(')[1].split(')')[0].split(',').map(parseFloat)
  const path=[]
  for(let i=0;i<xy.length;i+=2)path.push([xy[i],-xy[i+1]])
  const [x,y,z]=binding.split('translate(')[1].split(')')[0].split(',').map(parseFloat)
  return {path,x,y,z,height}
}
const wide=prism('wideArm'),tall=prism('tallArm')
assert.equal(wide.z,tall.z)
assert(wide.y>tall.y&&wide.y+wide.height<tall.y+tall.height)
assert.deepEqual(spec(repaired),plan)
assert.equal(west.rack_deg_per_mm,1.5)
assert.equal(east.rack_deg_per_mm,1.5)
assert.equal(report.status,'verified')
assert.equal(report.continuous.status,'verified')
assert.equal(report.continuous.moving_fixed_pairs,50)
assert.equal(report.continuous.moving_moving_pairs,36)
assert.deepEqual(report.indexed_parts,['tallArm'])
assert.equal(report.locked_parts.length,13)
assert.equal(report.manufacturing.cases.length,32)
assert(report.manufacturing.cases.every(row=>row.status==='passed'&&row.max_vertex_error_m<1e-10))
assert.equal(phase.selected_deg,75)
assert(repaired.includes('rotate(0deg,75deg,0deg)'))
assert.deepEqual(phase.attempts.map(a=>a.angle_deg),[15,-15,30,-30,45,-45,60,-60,75])
assert(phase.attempts.slice(0,-1).every(a=>a.nominal_code==='ANGULAR_CONFLICT'))
assert.equal(phase.attempts.at(-1).status,'verified')

// Pose all moving parts independently of Studio. The input to solve is an
// ordinary static source with the simulation comment removed.
function atTravel(name,ax,travel,stopShift,westZero=0,eastZero=0){
  ax=ax.slice(ax.indexOf('\n')+1)
  const mm=x=>x.toFixed(12)+'mm'
  function append(part,operation){
    const re=new RegExp('^'+part+' = .+$','m')
    assert(re.test(ax))
    ax=ax.replace(re,line=>line+' | '+operation)
  }
  for(const part of slide.members)append(part,'translate('+mm(travel)+',0,0)')
  for(const [group,arm] of [[west,wide],[east,tall]]){
    const deg=(group.rack_deg_per_mm*travel+(group===west?westZero:eastZero)).toFixed(12)
    for(const part of group.members)
      append(part,'translate('+mm(-arm.x)+',0,'+mm(-arm.z)+') | rotate(0deg,'+deg+'deg,0deg) | translate('+mm(arm.x)+',0,'+mm(arm.z)+')')
  }
  if(stopShift)append('stop','translate('+mm(stopShift)+',0,0)')
  const {contacts}=cli('solve',write(name+'.ax',ax),'--contacts')
  assert(contacts.complete&&contacts.pairs.length===105)
  const query=contacts.pairs.find(({a,b})=>[a,b].sort().join(',')==='tallArm,wideArm').query
  return {travel_mm:travel,pairs:contacts.pairs.length,surfaces_meet:query.surfaces_meet,distance_mm:1000*query.solid_distance_m}
}

// Recover the intersection from a line-plane solve and positive barycentric
// weights. The vertex test cannot decide this pose, even in both directions.
function confirm(name,j,offset){
  const t=j.rack_mm,angle=rad(j.angle_deg)
  close(j.angle_deg,t*1.5);close(j.other_angle_deg,j.angle_deg)
  const [a,b,c]=j.face_mm,[p,q]=j.edge_mm
  const u=sub(b,a),v=sub(c,a),n=cross(u,v),d=sub(q,p)
  const fraction=dot(n,sub(a,p))/dot(n,d)
  const point=p.map((x,i)=>x+fraction*d[i])
  point.forEach((x,i)=>close(x,j.contact_point_mm[i]))
  const w=sub(point,a),beta=dot(cross(w,v),n)/dot(n,n),gamma=dot(cross(u,w),n)/dot(n,n)
  const bary=[1-beta-gamma,beta,gamma]
  assert(fraction>0&&fraction<1&&bary.every(x=>x>0))
  // All wide-arm vertices miss the tall arm's transverse slab. The tall
  // arm's vertices are above or below the wide arm's vertical range.
  const narrow=Math.max(...tall.path.map(([x])=>Math.abs(x)))
  for(const [x] of wide.path)assert(Math.abs(x+(wide.x-tall.x)*Math.cos(angle))>narrow)
  const solved=atTravel(name,original,t,1000*offset+j.stop_offset_mm[0])
  assert(solved.surfaces_meet&&solved.distance_mm===0)
  return {...solved,angle_deg:j.angle_deg,contained_vertices:0,edge_fraction:fraction,barycentric:bary}
}
const nominal=data('twin-conflict')
const originalHit=confirm('conflict-pose',nominal.continuous.joint_contact,nominal.stop_displacement_m[0])
const toleranceHit=confirm('tolerance-pose',phase.original_conflict.joint_contact,report.stop_displacement_m[0])

// Under equal angular speeds each point difference turns as one vector.
// Its norm is maximized at a vertex pair by convexity. A maximizer aligned
// with the inter-shaft line gives equality in the reverse triangle inequality.
const vectors=wide.path.flatMap(p=>tall.path.map(q=>sub(p,spin(q,rad(phase.selected_deg)))))
const reach=Math.max(...vectors.map(d=>Math.hypot(...d)))
const gap=tall.x-wide.x-reach
assert(gap>0)
const vector=vectors.find(([x,z])=>z>0&&Math.abs(Math.hypot(x,z)-reach)<1e-10)
const travel=Math.atan2(vector[1],vector[0])/rad(west.rack_deg_per_mm)
assert(travel>0&&travel<report.continuous.travel_mm[0])
const closest=atTravel('closest-pose',repaired,travel,0)
assert(!closest.surfaces_meet)
close(closest.distance_mm,gap,1e-7)

const free=data('edge-shift'),near=data('near-clear')
assert.deepEqual(free.hinge_repair.selected_mm,[-5.29,0,0])
const freeGap=tall.x-wide.x+5.29-Math.max(...wide.path.map(p=>Math.hypot(...p)))-Math.max(...tall.path.map(p=>p[1]))
assert(freeGap>.1&&free.status==='verified')
const nearGap=46.27881-30-16*Math.sin(rad(79.25))-3*Math.cos(rad(79.25))
assert(nearGap>1e-5&&near.status==='verified')
const timeline=data('twin-clip')
const sim=cli('simulate',join(build,'checks','twin-repair.ax'),'--plan',write('plan.json',plan),'--out',join(dir,'rebaked.json'))
assert.deepEqual(JSON.parse(readFileSync(join(dir,'rebaked.json'))),timeline)
const mass=sim.report.slice(2).reduce((sum,r)=>sum+r.pivot_inertia_kg_m2*rad(1500)**2,0)
close(report.reflected_mass_kg,mass,1e-12)
const keys=timeline.tracks[0].keys
let maxError=0,returns=0
for(const track of timeline.tracks.slice(2)){
  assert.equal(track.keys.length,keys.length)
  for(let i=1;i<keys.length;i++){
    const [a,b]=keys.slice(i-1,i+1),[u,v]=track.keys.slice(i-1,i+1)
    assert(a[0]===u[0]&&b[0]===v[0])
    if(a[1]>b[1])returns++
    for(const f of [0,.125,.5,.875,1]){
      const angle=u[1]*(1-f)+v[1]*f,expected=1500*(a[1]*(1-f)+b[1]*f)
      maxError=Math.max(maxError,Math.abs(angle-expected))
    }
  }
}
assert(returns&&maxError<1e-10)
// Now bound independent starting angles. The relative orientation is the
// indexed angle plus east error minus west error. Each squared distance is
// a sinusoid. Test its endpoints and all stationary angles in that range.
const ranged=data('twin-range'),adjusted=read('twin-range.ax'),limit=ranged.continuous.shaft_zero_plus_minus_deg
assert.equal(limit,6)
assert.equal(ranged.phase_repair.selected_deg,90)
assert.equal(ranged.status,'verified')
assert.equal(ranged.continuous.status,'verified')
assert.equal(ranged.manufacturing.cases.length,32)
assert(ranged.manufacturing.cases.every(row=>row.status==='passed'&&row.max_vertex_error_m<1e-10))
assert.deepEqual(spec(adjusted),plan)
assert(adjusted.includes('rotate(0deg,90deg,0deg)'))
const extrema=[]
const start=rad(90-2*limit),end=rad(90+2*limit)
for(const p of wide.path)for(const q of tall.path){
  const theta=Math.atan2(p[0]*q[1]-p[1]*q[0],dot(p,q))
  const candidates=[start,end]
  for(let k=-2;k<=2;k++){
    const angle=theta+k*Math.PI
    if(angle>start&&angle<end)candidates.push(angle)
  }
  for(const angle of candidates){
    const [x,z]=sub(p,spin(q,angle))
    const zero=(90-angle*180/Math.PI)/2
    const driver=(Math.atan2(z,x)*180/Math.PI-zero)/west.rack_deg_per_mm
    extrema.push({radius:Math.hypot(x,z),zero,driver})
  }
}
const maximum=Math.max(...extrema.map(r=>r.radius))
const worst=extrema.find(r=>Math.abs(r.radius-maximum)<1e-10&&r.driver>0&&r.driver<120)
assert(worst&&maximum<tall.x-wide.x)
close(Math.abs(worst.zero),limit)
const rangeGap=tall.x-wide.x-maximum
const worstPose=atTravel('range-closest',adjusted,worst.driver,0,worst.zero,-worst.zero)
close(worstPose.distance_mm,rangeGap,1e-7)
assert(!worstPose.surfaces_meet)
const rangePlan=write('range-plan.json',plan)
cli('simulate',join(build,'checks','twin-range.ax'),'--plan',rangePlan,'--out',join(dir,'range-clip.json'))
assert.deepEqual(JSON.parse(readFileSync(join(dir,'range-clip.json'))),data('twin-range-clip'))
const rejected=ranged.phase_repair.attempts.filter(r=>Math.abs(r.angle_deg)===75)
assert.equal(rejected.length,2)
const rejectedPoses=rejected.map(row=>{
  assert.equal(row.nominal_status,'verified')
  assert.equal(row.code,'ANGULAR_CONFLICT')
  const j=row.joint_contact
  assert(Math.abs(j.zero_deg)<limit&&Math.abs(j.other_zero_deg)<limit)
  close(j.angle_deg,1.5*j.rack_mm+j.zero_deg)
  close(j.other_angle_deg,1.5*j.rack_mm+j.other_zero_deg)
  const trial=repaired.replace('rotate(0deg,75deg,0deg)','rotate(0deg,'+row.angle_deg+'deg,0deg)')
  const pose=atTravel('rejected-'+row.angle_deg,trial,j.rack_mm,j.stop_offset_mm[0],j.zero_deg,j.other_zero_deg)
  assert(pose.surfaces_meet&&pose.distance_mm===0)
  return {...pose,phase_deg:row.angle_deg,west_zero_deg:j.zero_deg,east_zero_deg:j.other_zero_deg}
})
const shaft_range={each_plus_minus_deg:limit,selected_deg:90,relative_deg:[78,102],extrema:extrema.length,
  minimum_gap_mm:rangeGap,west_zero_deg:worst.zero,east_zero_deg:-worst.zero,worstPose,rejectedPoses,rebake_matches:true}
const result={originalHit,toleranceHit,closest,shaft_range,vertex_pairs:vectors.length,minimum_gap_mm:gap,free_gap_lower_bound_mm:freeGap,
  near_gap_mm:nearGap,reflected_mass_kg:mass,keys_per_driven_track:keys.length,return_segments_per_follower:returns/2,
  max_relation_error_deg:maxError,rebake_matches:true}
write('edges.json',result)
console.log(dir,result)
