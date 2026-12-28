// Generate a conservative inventory for the Windows GNU package, including build
// and test dependencies. Run from the workspace root after fetching the lockfile.
import {execFileSync} from 'node:child_process';
import {dirname, join} from 'node:path';
import {readdirSync, readFileSync, writeFileSync} from 'node:fs';

const args = ['metadata', '--locked', '--format-version', '1', '--filter-platform', 'x86_64-pc-windows-gnu'];
const metadata = JSON.parse(execFileSync('cargo', args, {maxBuffer:16*1024*1024}));
const packages = metadata.packages.filter(p=>p.source);
const files = new Map(), list = [];
const read = f=>readFileSync(f,'utf8').replace(/^\uFEFF/,'').replaceAll('\r\n','\n').replace(/[ \t]+$/gm,'').trim();
const apache = read(join(dirname(packages.find(p=>p.name==='winit').manifest_path), 'LICENSE'));
if(!apache.includes('Apache License')) throw Error('missing Apache 2.0 license');
for(const pkg of packages){
    const dir = dirname(pkg.manifest_path);
    const notices = readdirSync(dir).filter(n=>/^(licen[cs]e|copying|copyright|notice|unlicense)/i.test(n));
    const name = pkg.name+' '+pkg.version;
    const link = 'https://crates.io/crates/'+pkg.name+'/'+pkg.version;
    const record = (text,file)=>{
        if (!files.has(text)) files.set(text,[]);
        files.get(text).push(name+' / '+file);
    };
    list.push(name+'  ['+pkg.license+']  '+link);
    if(!notices.length){
        if (pkg.license.includes('Apache-2.0')) record(apache,'Apache-2.0');
        else if(pkg.license==='CC0-1.0') record('https://creativecommons.org/publicdomain/zero/1.0/legalcode','CC0-1.0');
        else throw Error('No bundled notice for '+name);
    }
    for (const file of notices) record(read(join(dir,file)),file);
}
const output = [
    'Axiom Studio | Windows x64 | Rust dependency notices',
    'The inventory includes build and test dependencies. License expressions are',
    'from Cargo metadata. Identical texts are grouped. See THIRD_PARTY.md for',
    'Axiom example data, attributions and access to unmodified dependency sources.',
    '', ...list,
];
for (const [body, sources] of files) output.push('', '-'.repeat(78), ...sources,'',body);
writeFileSync('THIRD_PARTY_LICENSES.txt',output.join('\n')+'\n');
