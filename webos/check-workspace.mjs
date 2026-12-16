// Offline component test. Lightweight DOM and Files ports use the exact production WASM library.
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {createHash} from 'node:crypto';
import {pathToFileURL} from 'node:url';
import {resolve} from 'node:path';

assert.equal(process.argv.length, 3, 'Pass the directory created by webos/package.py');
const dir = resolve(process.argv[2]);
const hash = b => createHash('sha256').update(b).digest('hex');
for (const name of ['app.mjs', 'view.mjs', 'worker.mjs', 'workspace.css']) {
  const packaged = name === 'app.mjs' ? 'index.mjs' : 'webos/' + name;
  assert.deepEqual(readFileSync(dir + '/' + packaged), readFileSync(new URL(name, import.meta.url)));
}
const {mount, editMessage} = await import(pathToFileURL(dir + '/index.mjs'));

// Supply only the DOM features the controls need. Browser QA covers painting and hit testing.
class Element {
  constructor(tag){Object.assign(this,{tag,children:[],attributes:{},listeners:{},value:'',clientWidth:326,clientHeight:tag==='canvas'?0:324})}
  get valueAsNumber(){return this.value===''?NaN:Number(this.value)}
  get options(){return this.children}
  setAttribute(name,value){
    this.attributes[name]=value;
    if(name==='viewBox'){
      const [x,y,width,height]=value.split(' ').map(Number);
      this.viewBox={baseVal:{x,y,width,height}};
    }
  }
  append(...nodes){this.children.push(...nodes);for(const n of nodes)if(typeof n==='object')n.parent=this}
  replaceChildren(...nodes){this.children=[];this.append(...nodes);if(this.tag==='select')this.value=nodes[0]?.value||''}
  remove(){this.parent.children=this.parent.children.filter(x=>x!==this)}
  addEventListener(name,handler){this.listeners[name]=handler}
  *all(){yield this;for(const child of this.children)if(typeof child==='object')yield* child.all()}
  find(fn){return Array.from(this.all()).find(fn)}
  querySelector(sel){return this.find(n=>n.attributes.class===sel.slice(1))}
  focus(){this.focused=true}
  getScreenCTM(){return {inverse:()=>null}}
}
globalThis.document={createElement:tag=>new Element(tag),createElementNS:(_,tag)=>new Element(tag)};
globalThis.DOMPoint=class {constructor(x,y){this.x=x;this.y=y}matrixTransform(){return this}};
globalThis.ResizeObserver=class {observe(){} disconnect(){}};
// Route the real worker messages in process. Refuse any network access.
const wasm = pathToFileURL(dir + '/webos/native/fashioncraft_bg.wasm');
globalThis.fetch = async url => {
  assert.equal(String(url), wasm.href);
  return new Response(readFileSync(wasm), {headers:{'content-type':'application/wasm'}});
};
let request, response;
globalThis.self = {
  performance: globalThis.performance, crypto: globalThis.crypto,
  addEventListener(type, handler) { assert.equal(type, 'message'); request=handler; },
  postMessage(data) { queueMicrotask(() => response({data})); },
};
await import(pathToFileURL(dir + '/webos/worker.mjs'));
globalThis.Worker = class {
  addEventListener(type, handler) { if (type==='message') response=handler; }
  terminate() {}
  postMessage(data) { void request({data}); }
};

// Emulate revision-checked Files writes, including the shared-avatar conflict path.
const blobs=new Map();let prompt='Neckline 95',pick='/',binding;
const files={
 async write(path,blob,etag){
   if((blobs.get(path)?.sha256??null)!==etag)throw Object.assign(Error('conflict'),{status:409});
   const data=await blob.arrayBuffer(),record={data,sha256:hash(Buffer.from(data))};
   blobs.set(path,record);return record;
 },
 async read(path){if(!blobs.has(path))throw Object.assign(Error('missing'),{status:404});return blobs.get(path)}
};
const host={session:()=>null,signal:new AbortController().signal,w:{},storage:{workspaceOwner:()=> 'guest',workspaceFileContext:async()=>({valid:()=>true,owner:'guest',files}),pickWorkspaceFile:async()=>pick},desktop:{updateAccountFileBinding:(_,v)=>binding=v},ui:{prompt:async()=>prompt,confirm:async()=>true}};
const app=mount(host),root=app.element;
await app.ready;
const find=fn=>root.find(fn), field=name=>find(e=>e.attributes['aria-label']===name);
const click=async text=>{const btn=find(e=>e.tag==='button'&&e.textContent===text);assert.ok(btn&&!btn.disabled,text);await btn.listeners.click()};
const status=()=>find(n=>n.className==='fashioncraft-status').textContent;
const label=()=>find(e=>e.tag==='summary').textContent;
const point=()=>field('Contour point'),y=()=>field('Point Y (mm)');
const select=i=>{point().value=String(i);point().listeners.change()};
assert.equal(status(),'FashionCraft is ready');
assert.equal(label(),'Saving and exporting');
assert.equal(find(e=>e.tag==='text').textContent,'1');
assert.equal(Array.from(root.all()).filter(e=>e.attributes['data-point']).length,14);
const layer=root.querySelector('.fashioncraft-points'),dot=layer.children[8];
layer.listeners.click({clientX:dot.attributes.cx,clientY:dot.attributes.cy});
assert.equal(point().value,'8');assert.equal(find(e=>e.tag==='text').textContent,'9');
assert.equal(y().value,'660.0');
for(const v of ['',705]){
 y().value=v;await click('Move point');
 assert.equal(y().value,'660.0');assert.equal(app.inspect().dirty,false);
 assert.match(status(),v===''?/Enter both coordinates/:/Point 9 stayed at X 780.0, Y 660.0 mm. Seam side-right would join 419.3 mm and 374.8 mm/);
 assert.doesNotMatch(status(),/allow_ease|Allow unequal edges/);
}
assert.match(editMessage('Seam A has unequal lengths (0.200000, 0.230000 m); set allow_ease explicitly','sew'),/200.0 mm and 230.0 mm.*Allow unequal edges/);
assert.equal(editMessage('Other condition','layout'),'Other condition');
for(const i of [1,2]){select(i);y().value=95;await click('Move point');assert.equal(y().value,'95.0')}
await click('Undo');assert.equal(y().value,'65.0');await click('Redo');assert.equal(y().value,'95.0');
await click('Step simulation');assert.ok(app.inspect().time>0,status());await click('Save');
assert.match(status(),/^Saved Neckline/);
const project=binding.path;
const readProject=()=>JSON.parse(new TextDecoder().decode(blobs.get(binding.path).data));
const first=readProject(), original=binding.sha256;
const avatar=first.avatar_path;
assert.equal(avatar,'avatar-'+blobs.get(avatar).sha256+'.obj');
assert.equal(find(n=>n.tag==='code').textContent,avatar);
assert.deepEqual(first.template.panels[0].polygon.points.slice(1,3).map(p=>p[1]),[.095,.095]);
assert.equal(first.template.panels[0].polygon.points[8][1],.66);
assert.ok(first.state.time>0);
assert.match(label(),/Linked avatar/);
prompt='Neckline 95.obj';await click('Export drape OBJ');
const mesh=new TextDecoder().decode(blobs.get(prompt).data);
const vertices=mesh.split('\n').filter(row=>row.startsWith('v ')).map(row=>row.split(' ').slice(1).map(Number));
assert.deepEqual(vertices,first.state.x);
assert.ok(mesh.includes('\nf '));
pick='/Second';prompt='Copy';await click('Save as');
assert.equal(binding.path,'Second/Copy.fashioncraft.json');
assert.equal(binding.sha256,original);
assert.equal(blobs.get('Second/'+avatar).sha256,blobs.get(avatar).sha256);
pick=project;await click('Open');assert.equal(binding.path,project);
await click('Step simulation');assert.ok(app.inspect().time>0,status());await click('Save');const second=readProject();
assert.equal(second.avatar_path,avatar);
assert.ok(second.state.time>first.state.time);
assert.notDeepEqual(second.state.x,first.state.x);
const savedRevision=binding.sha256;
await click('New garment');assert.equal(label(),'Saving and exporting');
assert.ok(!find(n=>n.tag==='code'));
const saved=blobs.get(avatar);
blobs.delete(avatar);
await click('Open');assert.match(status(),/Missing avatar/);assert.equal(binding.path,null);
blobs.set(avatar,saved);await click('Open');assert.equal(binding.sha256,savedRevision);
app.dispose();
console.log('PASS 14 markers, selection, invalid point recovery, seam messaging, Undo and Redo, exact project and drape, Save as linked pair, reopen, resave and missing avatar recovery');
