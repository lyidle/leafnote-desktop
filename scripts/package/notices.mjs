// Generate a compact, offline notice file from the locked crates used by
// the native applications. Versions and license texts, never registry paths,
// are distributed. Regenerate after changing Cargo.lock or Cargo features.
import {execFileSync} from 'node:child_process';
import {readFileSync, readdirSync, writeFileSync, existsSync} from 'node:fs';
import {dirname, join, resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import {brotliCompressSync,brotliDecompressSync,constants} from 'node:zlib';
import assert from 'node:assert/strict';

const root=resolve(dirname(fileURLToPath(import.meta.url)),'../..');
const artifact=join(root,'assets','THIRD-PARTY.txt.br');
if(process.argv.includes('--print')){
  process.stdout.write(brotliDecompressSync(readFileSync(artifact)));
  process.exit(0);
}
const deps=new Map();
for(const platform of ['x86_64-pc-windows-msvc','i686-pc-windows-msvc','aarch64-pc-windows-msvc','aarch64-apple-darwin','x86_64-apple-darwin','x86_64-unknown-linux-gnu','aarch64-unknown-linux-gnu']){
  const metadata=JSON.parse(execFileSync('cargo',['metadata','--format-version','1','--locked','--offline','--filter-platform',platform],
    {cwd:root,windowsHide:true,maxBuffer:64*1024*1024,encoding:'utf8'}));
  const packages=new Map(metadata.packages.map(p=>[p.id,p]));
  const nodes=new Map(metadata.resolve.nodes.map(n=>[n.id,n]));
  const done=new Set();
  function visit(id){
    if(done.has(id))return;
    done.add(id);
    const pkg=packages.get(id);
    if(id!==metadata.resolve.root)deps.set(pkg.name+' '+pkg.version,pkg);
    for(const dep of nodes.get(id).deps)if(dep.dep_kinds.some(kind=>kind.kind===null))visit(dep.pkg);
  }
  visit(metadata.resolve.root);
}
const texts=new Map();
const groups=[];
const missing=[];
function store(file){
  return put(readFileSync(file,'utf8').replace(/\r\n/g,'\n').trim());
}
function put(raw){
  if(!raw||raw.length>160000||raw.includes('\u0000'))return;
  if(!texts.has(raw))texts.set(raw,texts.size+1);
  return texts.get(raw);
}
const project=store(join(root,'LICENSE'));
assert.equal(project,1);
for(const [key,p] of [...deps].sort(([a],[b])=>a<b?-1:a>b?1:0)){
  const dir=dirname(p.manifest_path);
  const files=readdirSync(dir,{withFileTypes:true})
    .filter(e=>e.isFile()&&/^(?:licen[cs]e|copyright|copying|notice|unlicense)(?:[-._]|$)/i.test(e.name))
    .map(e=>join(dir,e.name)).sort();
  if(p.license_file && existsSync(p.license_file))files.push(p.license_file);
  const ids=[...new Set(files.map(store).filter(Boolean))];
  if(!ids.length){
    const fixture=name=>join(root,'assets/notices/'+name+'.txt');
    if(p.name==='harfrust')ids.push(store(fixture('harfrust')));
    else if(p.name==='taffy')ids.push(store(fixture('taffy')));
    else if(p.name==='alloc-stdlib')ids.push(store(fixture('rust-alloc')));
    else if(p.name.startsWith('rust-i18n-'))ids.push(store(fixture('rust-i18n')));
    else if(p.license.includes('Apache-2.0'))ids.push(store(fixture('Apache-2.0')));
    else if(p.license==='MIT'){
      // Some published crates declare MIT in Cargo metadata but do not
      // contain a copyright file. Preserve the published attribution.
      const names=p.authors.map(a=>a.split('<')[0].trim()).filter(Boolean).join(', ')
        || (p.repository==='https://github.com/madsmtm/objc2' ? 'objc2 contributors' : '');
      assert(names, 'Missing MIT attribution for '+key);
      const body=readFileSync(fixture('rust-i18n'),'utf8').replace(/\r\n/g,'\n').trim();
      ids.push(put(['MIT License','Crate authors: '+names,p.repository,'',body.slice(body.indexOf('Permission is hereby granted'))].join('\n')));
    }
  }
  if(p.repository==='https://github.com/madsmtm/objc2')ids.push(store(join(root,'assets/notices/objc2.txt')));
  if(p.name==='libsqlite3-sys'){
    const src = readFileSync(join(dir,'sqlite3/sqlite3.c'),'utf8');
    const version = src.match(/^#define SQLITE_VERSION\s+"([\d.]+)"/m)[1];
    const dedication = src.match(/\*\* The author disclaims copyright[\s\S]+?never taking more than you give\./)[0];
    const ref = put(dedication.replace(/^\*\* ?/gm,''));
    groups.push('SQLite '+version+' (libsqlite3-sys)  ·  Public domain  ·  ['+ref+']');
  }
  if(!ids.length)missing.push(key+' · '+p.license);
  groups.push(key+'  ·  '+(p.license||'see included license')+'  ·  '+ids.map(n=>'['+n+']').join(' '));
}
const heading=['LeafNote · GPL-3.0-only  [1]','','第三方组件与许可','Rust / Windows x64, ARM64 & x86 + macOS arm64 & x86_64 + Linux arm64 & x86_64','根据锁定的正常依赖汇总，可能包含仅用于构建的宏或被链接器移除的模块。',''];
const output=[...heading,...groups,'','Lucide Icons',readFileSync(join(root,'assets/LICENSE-LUCIDE'),'utf8').trim(),
  '', 'LXGW WenKai Regular 1.530 · SIL OFL 1.1',readFileSync(join(root,'assets/OFL-LXGW.txt'),'utf8').trim(),
  '', 'Mochi Mono Regular 1.000 · SIL OFL 1.1',readFileSync(join(root,'assets/OFL-Mochi.txt'),'utf8').trim(),
  ...[...texts].flatMap(([txt,n])=>['','['+n+']',txt]),''].join('\n').replace(/\r\n/g,'\n');
assert(!/[A-Za-z]:[\\/]Users[\\/]|registry[\\/]src[\\/]index\.crates/.test(output));
console.log('components',groups.length,'license texts',texts.size,'bytes',Buffer.byteLength(output),'no root license file',missing.length);
if(missing.length)console.log(missing.join('\n'));
if(process.argv.includes('--check')){
  assert.equal(missing.length,0,'Review the missing license files before distribution');
  assert.equal(brotliDecompressSync(readFileSync(artifact)).toString('utf8'),output,'Regenerate the notices for the locked dependencies');
  console.log('Verified project GPLv3, icons and dependency notices');
}else if(!process.argv.includes('--list')){
  assert.equal(missing.length,0,'Review the missing license files before distribution');
  const compressed=brotliCompressSync(output,{params:{[constants.BROTLI_PARAM_QUALITY]:11}});
  assert.equal(brotliDecompressSync(compressed).toString('utf8'),output);
  writeFileSync(artifact,compressed);
  console.log('Packed notices',compressed.length,'bytes');
}
