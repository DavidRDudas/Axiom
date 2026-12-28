// Compare independent physical constants, geometry, stepped and continuous results.
import assert from 'node:assert/strict';
import {mkdtempSync,readFileSync,writeFileSync} from 'node:fs';
import {spawnSync} from 'node:child_process';
import {createHash} from 'node:crypto';
const dir=mkdtempSync("target/dynamics-");
function run(args,status=0){
    const p=spawnSync('target/release/axiom',['--json',...args.split(' ')],{encoding:'utf8',maxBuffer:16<<20});
    assert.equal(p.status,status,p.stdout.slice(0,400));
    return JSON.parse(p.stdout);
}
const base='artifacts/m9/dynamics';
const repeat={};
for(const [cmd,scene,plan,clip] of [['ik','sprig','ik','sprig'],['simulate','shuttle','physics','rebound'],['simulate','meridian','physics','pendulum'],['flight','carom','flight','carom']]){
    const result=run(`${cmd} examples/${scene}.ax --plan examples/${scene}.${plan}.json --out ${dir}/${clip}.json`);
    const bytes=readFileSync(`${dir}/${clip}.json`), baseline=readFileSync(`${base}/${clip}.json`);
    const exact=bytes.equals(baseline);
    repeat[clip]={bytes:result.output.bytes,duration_s:result.duration_s,exact};
    if(clip==='pendulum' && !exact){
        // The pre-Press and Press Windows GNU executables both produce this
        // second encoding. Keep checking bytes as well as the historical keys.
        const digest=createHash('sha256').update(bytes).digest('hex');
        assert.equal(digest,'e658331215f9f0f8258045bda35cd0b21a5d52ad09c416002713317ea5d20be4');
        const a=JSON.parse(bytes),b=JSON.parse(baseline);
        let max_angle_deg=0;
        for(const [i,[t,q]] of a.tracks[0].keys.entries()){
            const [time,angle]=b.tracks[0].keys[i];
            assert.equal(time,t);
            max_angle_deg=Math.max(max_angle_deg,Math.abs(q-angle));
            a.tracks[0].keys[i][1]=angle;
        }
        assert.deepEqual(a,b);
        assert(max_angle_deg<3e-15);
        repeat[clip]={...repeat[clip],max_angle_deg,digest};
    }else assert(exact,clip);
    if(cmd==='ik')assert.ok(result.report.every(p=>p.residual_m<=1e-7));
    if(cmd==='flight'){
        const r=result.report;
        assert.ok(Math.abs(r.events[0].time_s-0.26/0.64)<1e-12);
        assert.ok(Math.abs(r.initial_energy_j-r.final_energy_j)<1e-12);
    }
}
let period=[];
const sim=JSON.parse(readFileSync('examples/meridian.physics.json'));
for(const hz of [60,120,240,480]){
    sim.hz=hz;sim.steps=2*hz;
    writeFileSync(`${dir}/plan${hz}.json`,JSON.stringify(sim),{flag:'wx'});
    const [body]=run(`simulate examples/meridian.ax --plan ${dir}/plan${hz}.json --out ${dir}/p${hz}.json`).report;
    const ref=2*Math.PI*Math.sqrt(body.pivot_inertia_kg_m2/(-9.81*body.mass_kg*body.center_relative_m[1]));
    const err=Math.abs(body.measured_period_s-ref);
    if(period.length){
        const last=period.at(-1);
        assert.ok(err<last.error_s*0.32&&body.peak_energy_change_j<last.peak_energy_change_j*0.32);
    }
    period.push({hz,reference_s:ref,measured_s:body.measured_period_s,error_s:err,peak_energy_change_j:body.peak_energy_change_j});
}
const sweep='sweep examples/shuttle.ax --motion examples/shuttle.json --pair saddle:stop';
const hit=run(sweep,1).sweep;
assert.ok(Math.abs(hit.first_contact_s-76/115)<1e-10);
assert.equal(run(sweep+' --set lift=50mm').status,'clear');
const raised=run(`simulate examples/shuttle.ax --set lift=50mm --plan examples/shuttle.physics.json --out ${dir}/lifted.json`);
assert.equal(raised.report[0].effective_limits[1],0.23);
const poses=[];
for(let i=0;i<=24;++i){
    const t=i/4;
    const r=run(`validate examples/sprig.ax --motion ${dir}/sprig.json --time ${t}`);
    assert.equal(r.status,'passed_screen');
    poses.push(t);
}
console.log(JSON.stringify({repeat,pendulum:period,first_contact_s:hit.first_contact_s,raised_slider_limits_m:raised.report[0].effective_limits,sprig_solid_checks_s:poses},null,2));
