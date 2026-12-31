// Offline, single-wall toolpath audit. Test output only. Never send this to a printer.
import { readFileSync, writeFileSync, mkdirSync, existsSync } from 'node:fs';
import { resolve, join } from 'node:path';
import { spawnSync } from 'node:child_process';
import assert from 'node:assert/strict';

const [cli, prusa, orca, folder] = process.argv.slice(2,6).map(p => resolve(p));
assert(folder && !existsSync(folder), 'Use CLI, PrusaSlicer console, OrcaSlicer and a fresh output folder');
mkdirSync(folder);
const first = process.argv[6]==='--shift-bracket' ? 0.24 : 0.2;
const models = first>0.2 ? ['angled-bracket'] : ['elbow-plate', 'angled-bracket', 'mounting-block', 'contour-wheel', 'spiral-fin'];
const env = { ...process.env, APPDATA: join(folder,'profile'), LOCALAPPDATA: join(folder,'local') };
for(const p of [env.APPDATA,env.LOCALAPPDATA]) mkdirSync(p);
const save = (p, v) => writeFileSync(p, typeof v === 'string' ? v : JSON.stringify(v,null,2), {flag:'wx'});
function run(cwd, name, exe, args) {
    const {status, stdout, stderr, error} = spawnSync(exe,args,{cwd,env,windowsHide:true,timeout:120000,encoding:'utf8'});
    save(join(cwd,name+'.log'), (stdout || '') + (stderr || ''));
    if(error) throw error;
    assert.equal(status,0,name+' exited '+status+' '+stderr);
}
const ini = join(folder,'prusa.ini');
save(ini,`bed_shape = 0x0,256x0,256x256,0x256
layer_height = 0.2
first_layer_height = ${first}
nozzle_diameter = 0.4
filament_diameter = 1.75
perimeters = 1
perimeter_generator = classic
fill_density = 0%
top_solid_layers = 0
bottom_solid_layers = 0
skirts = 0
brim_width = 0
support_material = 0
elefant_foot_compensation = 0
extrusion_width = 0.4
first_layer_extrusion_width = 0.4
external_perimeter_extrusion_width = 0.4
perimeter_extrusion_width = 0.4
use_relative_e_distances = 1
layer_gcode = G92 E0
`);
const machine = join(folder,'machine.json'), processFile=join(folder,'process.json');
save(machine,{
    type:'machine', name:'Axiom validation', from:'User', printer_settings_id:'Axiom',
    layer_change_gcode:'G92 E0', use_relative_e_distances:'1', nozzle_diameter:['0.4'],
    printable_area:['0x0','256x0','256x256','0x256'], printable_height:'250'
});
save(processFile,{
    type:'process',name:'Axiom slicing',from:'User',print_settings_id:'Axiom 0.2',
    layer_height:'0.2',initial_layer_print_height:String(first),enable_support:'0',wall_loops:'1',
    line_width:'0.4',outer_wall_line_width:'0.4',initial_layer_line_width:'0.4',skirt_loops:'0',
    sparse_infill_density:'0%',top_shell_layers:'0',bottom_shell_layers:'0',brim_type:'no_brim',
    elefant_foot_compensation:'0',enable_arc_fitting:'0',wall_generator:'classic'
});
for(const model of models){
    const dir=join(folder,model), stl=join(dir,model+'.stl');
    mkdirSync(dir);
    run(dir,'export',cli,['export',resolve('examples',model+'.ax'),'--out',stl,'--json']);
    run(dir,'prusa',prusa,['--datadir',join(folder,'prusa-profile'),'--load',ini,'--center','128,128',
        '--export-gcode','--output',join(dir,'prusa.gcode'),stl]);
    run(dir,'orca',orca,['--slice','0','--outputdir',dir,'--load-settings',machine+';'+processFile,stl]);
    console.log('Sliced',model);
}
// STL coordinates are in mm, Z up. The reference section is the actual
// triangle intersection at the center of a nominal 0.2 mm layer.
function surface(stl) {
    const data=readFileSync(stl), count=data.readUInt32LE(80);
    assert.equal(84+50*count,data.length);
    const lo=[Infinity,Infinity,Infinity], hi=lo.map(x=>-x);
    const faces=Array.from({length:count},(_,i)=>Array.from({length:3},(_,j)=>
        lo.map((_,k)=>{
            const v=data.readFloatLE(96+50*i+12*j+4*k);
            lo[k]=Math.min(lo[k],v); hi[k]=Math.max(hi[k],v);
            return v;
        })));
    const x0=128-(hi[0]+lo[0])/2, y0=128-(hi[1]+lo[1])/2;
    const layers=Array.from({length:1+Math.floor((hi[2]-lo[2]-first)/0.2+0.5+1e-6)},()=>[]);
    // A section grazing the bottom of a hole can meet the same edge
    // twice with both adjacent faces above it. Cancel only exact opposite
    // copies of that on-plane edge. Retain them for the unfiltered audit.
    const levels=layers.map(()=>new Map());
    const grazing=layers.map(()=>[]);
    // Construct the nominal planes in integer micrometres before division.
    // Decimal accumulation would put 7.5 mm just above a tangent edge.
    const zHeights=layers.map((_,i)=>i===0 ? first/2 : (first*1000+200*i-100)/1000);
    function lower(z) {
        let l=0, r=zHeights.length;
        while(l<r){
            const m=(l+r)>>1;
            if(zHeights[m]<z) l=m+1;
            else r=m;
        }
        return l;
    }
    for(const tri of faces){
        const zs=tri.map(p=>p[2]-lo[2]);
        const end=lower(Math.max(...zs));
        for(let i=lower(Math.min(...zs));i<end;i++){
            const z=zHeights[i];
            const hits=[];
            for(let j=0;j<3;j++){
                const k=(j+1)%3;
                if((zs[j]<=z)===(zs[k]<=z)) continue;
                const t=(z-zs[j])/(zs[k]-zs[j]);
                hits.push([x0+tri[j][0]*(1-t)+tri[k][0]*t, y0+tri[j][1]*(1-t)+tri[k][1]*t]);
            }
            assert.equal(hits.length,2);
            if(hits[0][0]===hits[1][0] && hits[0][1]===hits[1][1]) continue;
            const j=zs.findIndex((v,k)=>v===z && zs[(k+1)%3]===z);
            if(j<0) { layers[i].push(hits.flat()); continue; }
            const a=tri[j].join(','), b=tri[(j+1)%3].join(',');
            const reverse=b+'|'+a;
            if(levels[i].has(reverse)){
                grazing[i].push(levels[i].get(reverse),hits.flat());
                levels[i].delete(reverse);
            }else{
                assert(!levels[i].has(a+'|'+b));
                levels[i].set(a+'|'+b,hits.flat());
            }
        }
    }
    for(const [i,edges] of levels.entries()) layers[i].push(...edges.values());
    return {layers,grazing};
}

function paths(file) {
    const layers=[];
    let wall=false, relative=false, x=0, y=0;
    for(const line of readFileSync(file,'utf8').split(/\r?\n/)){
        if(line.startsWith(';Z:')){
            layers.push([]);
            assert(Math.abs(+line.slice(3)-first-0.2*(layers.length-1))<1e-5);
        }
        if(line.startsWith(';TYPE:')) wall=/^;TYPE:(Outer wall|External perimeter|Overhang (wall|perimeter))$/.test(line);
        if(/^M8[23]\b/.test(line)) relative=line.startsWith('M83');
        assert(!/^G(?:2|3|91)\b/.test(line),'expected linear, absolute XY moves');
        if(!/^G[01] /.test(line)) continue;
        const move={};
        for(const m of line.split(';')[0].matchAll(/ ([XYE])([-.\d]+)/g)) move[m[1]]=+m[2];
        const x1=move.X??x, y1=move.Y??y;
        if(wall && move.E>0 && (x1!==x || y1!==y)){
            assert(relative && layers.length);
            layers.at(-1).push([x,y,x1,y1]);
        }
        x=x1; y=y1;
    }
    return layers;
}

// Report both directions. Seams, corners and overhang compensation can
// change the toolpath even on a geometrically exact layer.
function distances(from,to){
    let max=0, sum=0, samples=0;
    for(const [x,y,u,v] of from) for(const t of [0,0.5,1]){
        const px=x+t*(u-x),py=y+t*(v-y);
        let best=Infinity;
        for(let j=0;j<to.length;j++){
            const p=to[j],dx=p[2]-p[0],dy=p[3]-p[1];
            const a=px-p[0],b=py-p[1];
            const r=Math.max(0,Math.min(1,(a*dx+b*dy)/(dx*dx+dy*dy)));
            const dd=(a-r*dx)**2+(b-r*dy)**2;
            if(dd<best) best=dd;
        }
        const d=Math.abs(Math.sqrt(best)-0.2);
        assert(Number.isFinite(d));
        max=Math.max(max,d); sum+=d; samples++;
    }
    return {max,mean:sum/samples,samples};
}

function bounds(lines) {
    const X=lines.flatMap(p=>[p[0],p[2]]), Y=lines.flatMap(p=>[p[1],p[3]]);
    return [Math.min(...X),Math.min(...Y),Math.max(...X),Math.max(...Y)];
}
function size([x,y,u,v]) {return [u-x,v-y];}
function midpoint([x,y,u,v]) {return [(x+u)/2,(y+v)/2];}

const summary=[];
for(const model of models){
    const dir=join(folder,model);
    const {layers:reference,grazing}=surface(join(dir,model+'.stl'));
    for(const [app,file] of [['PrusaSlicer','prusa.gcode'],['OrcaSlicer','plate_1.gcode']]){
        const tool=paths(join(dir,file));
        assert.equal(tool.length,reference.length,model+' '+app);
        // Use one translation for the entire print, measured only on
        // the first layer. Preserve raw deviations and unscaled sizes.
        const start=midpoint(bounds(reference[0]));
        const [dx,dy]=midpoint(bounds(tool[0])).map((x,j)=>x-start[j]);
        const layers=tool.map((segments,i)=>{
            const shape=reference[i];
            assert(shape.length && segments.length,'missing layer');
            const bb=size(bounds(segments)), ref=size(bounds(shape));
            const local=segments.map(([x,y,u,v])=>[x-dx,y-dy,u-dx,v-dy]);
            const tangent=grazing[i].length ? distances(shape.concat(grazing[i]),local).max : null;
            return {z:(first*1000+i*200)/1000, tangent, dims:bb.map((s,j)=>s+0.4-ref[j]),
                rawToolToContour:distances(segments,shape), rawContourToTool:distances(shape,segments),
                toolToContour:distances(local,shape), contourToTool:distances(shape,local)};
        });
        save(join(dir,app+'.json'),layers);
        const peak=f=>Math.max(...layers.map(f));
        const maximum=peak(l=>l.contourToTool.max);
        const record={model,app,first,layers:tool.length,dx,dy,
            x:peak(l=>Math.abs(l.dims[0])),y:peak(l=>Math.abs(l.dims[1])),
            rawForward:peak(l=>l.rawToolToContour.max),rawBack:peak(l=>l.rawContourToTool.max),
            forward:peak(l=>l.toolToContour.max),back:maximum,
            grazing:layers.filter(l=>l.tangent!==null).map(l=>[l.z,l.tangent]),
            worstZ:layers.find(l=>l.contourToTool.max===maximum).z,
            over025:layers.filter(l=>l.contourToTool.max>0.25).map(l=>l.z)};
        summary.push(record);
        assert(Math.abs(dx)<1 && Math.abs(dy)<1, 'check slicer placement');
        console.log(model,app,tool.length,'layers',record.over025.length,'reverse deviations over 0.25 mm');
    }
}
save(join(folder,'summary.json'),summary);
// Regression limits for these five parts and profiles, in mm.
for(const r of summary) {
    assert(r.forward<0.1 && r.back<0.25 && Math.max(r.x,r.y)<0.2, r.app+' '+r.model);
}
