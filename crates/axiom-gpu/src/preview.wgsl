// Slots match axiom_render::packed. Positions are normalized for f32 precision.
struct Node {lo:vec4f, hi:vec4f}
struct Tri {p:vec4f,u:vec4f,v:vec4f,a:vec4f,b:vec4f,c:vec4f,color:vec4f,tex:vec4f,glass:vec4f,n:vec4f}
struct Hit {id:u32, dist:f32, u:f32, v:f32}
@group(0) @binding(0) var<uniform> data:array<vec4f,20>;
@group(0) @binding(1) var<storage,read> nodes:array<Node>;
@group(0) @binding(2) var<storage,read> tris:array<Tri>;
const MISS=0xffffffffu;
const EPS=0.000003;
@vertex fn vs(@builtin(vertex_index) i:u32)->@builtin(position) vec4f {
    let xy=array(vec2f(-1,-1),vec2f(3,-1),vec2f(-1,3));
    return vec4f(xy[i],0,1);
}
fn trace(o:vec3f,d:vec3f,limit:f32,shadow:bool)->Hit {
    var hit=Hit(MISS,limit,0.,0.);
    let inv=1./select(d,vec3f(1e-18),abs(d)<vec3f(1e-18));
    var stack:array<u32,32>;
    var top=1u;
    stack[0]=0u;
    while top>0u {
        top--;
        let i=stack[top];
        let node=nodes[i];
        let a=(node.lo.xyz-o)*inv;
        let b=(node.hi.xyz-o)*inv;
        let near=min(a,b);
        let far=max(a,b);
        if max(max(near.x,near.y),max(near.z,0.))>min(min(far.x,far.y),min(far.z,hit.dist)){continue;}
        if node.lo.w<0. {
            stack[top]=u32(-node.lo.w);
            stack[top+1u]=i+1u;
            top+=2u;
            continue;
        }
        for(var j=u32(node.lo.w);j<u32(node.hi.w);j++){
            let u=tris[j].u.xyz;
            let v=tris[j].v.xyz;
            let h=cross(d,v);
            let det=dot(u,h);
            if abs(det)<1e-15 {continue;}
            let s=o-tris[j].p.xyz;
            let x=dot(s,h)/det;
            if x<0. || x>1. {continue;}
            let q=cross(s,u);
            let y=dot(d,q)/det;
            if y<0. || x+y>1. {continue;}
            let dist=dot(v,q)/det;
            if dist>EPS*0.25 && dist<hit.dist {
                hit=Hit(j,dist,x,y);
                if shadow {return hit;}
            }
        }
    }
    return hit;
}
fn hash(p:vec3i)->f32{
    let k=vec3u(p)*vec3u(1597334677u,3812015801u,2798796415u);
    var h=k.x^k.y^k.z;
    h=(h^(h>>16u))*2246822519u;
    return f32((h^(h>>13u))&65535u)/65535.;
}
fn noise(p:vec3f)->f32{
    let b=vec3i(floor(p));
    let t=smoothstep(vec3f(0),vec3f(1),fract(p));
    let x=vec3i(1,0,0);
    let y=vec3i(0,1,0);
    let z=vec3i(0,0,1);
    let lo=mix(mix(hash(b),hash(b+x),t.x),mix(hash(b+y),hash(b+y+x),t.x),t.y);
    let hi=mix(mix(hash(b+z),hash(b+z+x),t.x),mix(hash(b+z+y),hash(b+z+y+x),t.x),t.y);
    return mix(lo,hi,t.z);
}
fn fbm(p:vec3f)->f32 {
    return 0.57*noise(p)+0.26*noise(p*2.07)+0.12*noise(p*4.17)+0.05*noise(p*8.39);
}
fn pattern(t:Tri,pos:vec3f)->vec3f{
    if t.color.w==0. {return t.color.xyz;}
    let p=(pos*data[1].w+data[1].xyz)/t.tex.w;
    var k=0.;
    switch u32(t.color.w) {
        case 1u:{
            let warp=fbm(p*vec3f(0.13,1,1));
            k=0.18+0.54*abs(sin((p.y*0.62+p.z+0.72*warp)*6.2831853))+0.26*noise(p*vec3f(0.8,12,12));
        }
        case 2u:{k=pow(abs(sin(p.x*1.6+p.z+5.2*fbm(p))),8.);}
        case 3u:{k=saturate(fbm(p)*1.45-0.22);}
        default:{k=2.*fract(0.5*dot(floor(p),vec3f(1)));}
    }
    return mix(t.color.xyz,t.tex.xyz,k);
}
fn srgb(x:vec3f)->vec3f{
    return select(1.055*pow(max(x,vec3f(0)),vec3f(1./2.4))-0.055,12.92*x,x<=vec3f(0.0031308));
}
fn id_rgb(n:u32)->vec3f{
    return vec3f(vec3u(n,n>>8u,n>>16u)&vec3u(255))/255.;
}
fn env(d:vec3f)->vec3f {
    let card=select(0.,3.,abs(d.x)>0.75 && abs(d.z)<0.32 && d.y>0.);
    return (vec3f(0.56,0.62,0.73)*(0.64+0.34*d.y)+card)*data[2].z;
}
fn occlusion(p:vec3f,n:vec3f)->f32 {
    let tangent=normalize(cross(n,select(vec3f(0,1,0),vec3f(1,0,0),abs(n.y)>0.95)));
    let bitangent=cross(tangent,n);
    var ao=0.;
    for (var i=0;i<8;i++) {
        let angle=f32(i)*2.39996;
        let k=(f32(i)+0.5)/8.;
        let dir=n*sqrt(1.-k)+sqrt(k)*(tangent*cos(angle)+bitangent*sin(angle));
        ao+=select(0.,0.125,trace(p+n*EPS,dir,0.16,true).id==MISS);
    }
    return ao;
}
fn direct(p:vec3f,n:vec3f,v:vec3f,base:vec3f,r:f32,m:f32)->vec3f{
    let f0=mix(vec3f(0.04),base,m);
    let nv=max(0.001,dot(v,n));
    let fresnel=f0+(1.-f0)*pow(1.-saturate(nv),5.);
    let rough=max(0.14,r);
    let a2=pow(rough,4.);
    let k=(rough+1.)*(rough+1.)/8.;
    var color=base*(1.-m)*(0.21+0.09*n.y)*data[2].z+env(reflect(-v,n))*fresnel*(1.-0.7*r);
    for(var i=0;i<2;i++){
        let l=normalize(select(vec3f(-0.85,1,0.65),vec3f(0.6,0.7,-0.75),i==1));
        let nl=dot(n,l);
        if nl<=0. || trace(p,l,20.,true).id!=MISS {continue;}
        let h=normalize(v+l);
        let nh=saturate(dot(n,h));
        let f=f0+(1.-f0)*pow(1.-saturate(dot(v,h)),5.);
        let denom=nh*nh*(a2-1.)+1.;
        let spec=f*a2/(4.*denom*denom*mix(nl,1.,k)*mix(nv,1.,k));
        let intensity=select(vec3f(0.97,0.88,0.78),vec3f(0.44,0.51,0.64),i==1);
        color+=(base*(1.-m)*(1.-f)+spec)*nl*intensity*data[2].z;
    }
    return color;
}
fn sample_ray(pixel:vec2f,mode:u32)->vec3f{
    var uv=pixel/data[0].xy;
    var i=4u;
    if data[2].w!=0. {
        uv*=2.;
        i+=4u*(u32(uv.x)+2u*u32(uv.y));
        uv=fract(uv);
    }
    var o=data[i].xyz;
    let f=data[i+1u].xyz;
    var d=normalize(f+(2.*uv.x-1.)*data[i+2u].xyz+(1.-2.*uv.y)*data[i+3u].xyz);
    var color=vec3f(0);
    var throughput=vec3f(1);
    var inside=false;
    for(var bounce=0;bounce<10;bounce++){
        var ground=1e20;
        if mode==0u && data[2].y>0. && d.y<0. && o.y>data[2].x {
            ground=(data[2].x-o.y)/d.y;
        }
        let h=trace(o,d,ground,false);
        let p=o+d*h.dist;
        if h.id==MISS {
            if mode!=0u {return vec3f(0);}
            if ground<1e20 {
                return color+throughput*direct(p+vec3f(0,EPS,0),vec3f(0,1,0),-d,vec3f(0.59,0.55,0.47),0.76,0.);
            }
            return color+throughput*env(d);
        }
        let t=tris[h.id];
        let base=pattern(t,p);
        let gn=t.n.xyz;
        switch mode {
            case 1u:{return 0.5*(gn+1.);}
            case 2u:{return base;}
            case 3u:{return vec3f(saturate(0.5-0.78*dot(p,f)));}
            case 4u:{return vec3f(1);}
            case 5u:{return id_rgb(u32(t.p.w));}
            case 6u:{return id_rgb(u32(t.u.w));}
            case 7u:{return vec3f(t.v.w);}
            case 8u:{return p+0.5;}
            case 9u:{return vec3f(occlusion(p,gn));}
            default:{}
        }
        if data[3].x>0. {
            let edge=min(1.-h.u-h.v,min(h.u,h.v));
            return select(0.24+0.5*base,vec3f(0.006,0.01,0.02),edge<0.036);
        }
        let entering=dot(gn,d)<0.;
        let face=select(-gn,gn,entering);
        var n=normalize(t.a.xyz*(1.-h.u-h.v)+t.b.xyz*h.u+t.c.xyz*h.v);
        n=select(-n,n,entering);
        if dot(n,d)>=0. {n=face;}
        let ior=t.c.w;
        if ior==0. {
            return color+throughput*(direct(p+face*EPS,n,-d,base,t.v.w,t.a.w)+base*t.b.w);
        }
        if inside {throughput*=pow(t.glass.xyz,vec3f(h.dist*data[1].w/t.glass.w));}
        let eta=select(ior,1./ior,entering);
        let wt=refract(d,n,eta);
        if dot(wt,wt)<0.1 {
            d=reflect(d,n);
            o=p+face*EPS;
        } else {
            let ratio=(ior-1.)/(ior+1.);
            let fr=mix(ratio*ratio,1.,pow(1.-saturate(dot(-d,n)),5.));
            color+=throughput*env(reflect(d,n))*fr;
            throughput*=1.-fr;
            d=normalize(wt);
            o=p-face*EPS;
            inside=entering;
        }
    }
    return color;
}
@fragment fn fs(@builtin(position) pos:vec4f)->@location(0) vec4f{
    let mode=u32(data[0].z);
    var x=vec3f(0);
    if data[3].z==4. && mode!=5u && mode!=6u {
        for(var i=0;i<4;i++){
            let offset=array(vec2f(-0.375,-0.125),vec2f(0.125,-0.375),vec2f(0.375,0.125),vec2f(-0.125,0.375));
            x+=0.25*sample_ray(pos.xy+offset[i],mode);
        }
    }else{x=sample_ray(pos.xy,mode);}
    if mode==0u {
        x*=exp2(data[0].w);
        x=srgb(saturate((x*(x*2.51+0.03))/(x*(x*2.43+0.59)+0.14)));
    }
    if mode==2u {x=srgb(x);}
    x=saturate(x);
    if data[3].y!=0. {x=select(pow((x+0.055)/1.055,vec3f(2.4)),x/12.92,x<=vec3f(0.04045));}
    return vec4f(x,1);
}
