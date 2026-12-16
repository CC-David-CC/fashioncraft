import {drawBoard, drawDrape, markPoints} from './webos/view.mjs';

const hashPattern = /^[a-f0-9]{64}$/;
const extension = '.fashioncraft.json';
const maxBytes = 2 * 1024 * 1024;
const decoder = new TextDecoder('utf-8', {fatal:true});

function element(tag, text = '', properties = {}) {
  const node = Object.assign(document.createElement(tag), properties);
  node.textContent = text;
  return node;
}

function pathName(value) {
  const path = String(value).replace(/^\//,'');
  if (!path || path.split('/').some(part => !part || part === '.' || part === '..' || /[\\\x00-\x1f]/.test(part))) {
    throw Error('Choose a file in your Files workspace.');
  }
  return path;
}

// The editor reports seam lengths in metres. Keep editing units consistent with the inputs.
export function editMessage(message, kind) {
  const match = /^Seam (.+) has unequal lengths \(([\d.]+), ([\d.]+) m\); set allow_ease explicitly$/.exec(message);
  if (!match) return message;
  const [, seam, a, b] = match;
  const mm = length => (Number(length)*1000).toFixed(1);
  const sizes = `Seam ${seam} would join ${mm(a)} mm and ${mm(b)} mm.`;
  return sizes + (kind === 'sew'
    ? ' Choose matching edges or select Allow unequal edges for this new seam.'
    : ' Adjust the pattern so both edges match.');
}

export function mount(host) {
  const session = host.session(), owner = host.storage.workspaceOwner();
  const abort = new AbortController(), {signal} = abort;
  const app = element('section','',{className:'window-content fashioncraft-app'});
  const style = element('link','',{rel:'stylesheet',href:new URL('./webos/workspace.css',import.meta.url).href});
  const header = element('div','',{className:'fashioncraft-toolbar'}), controls = element('div','',{className:'fashioncraft-controls'});
  const status = element('div','Opening FashionCraft…',{className:'fashioncraft-status'});
  status.setAttribute('role','status');
  const files = element('details','',{className:'fashioncraft-files'});
  const filesLabel = element('summary');
  const filesHelp = element('div');
  files.append(filesLabel,filesHelp);
  function projectFiles(relative, template = false) {
    filesLabel.textContent = relative ? 'Linked avatar · keep both files together' : 'Saving and exporting';
    filesHelp.replaceChildren();
    if (relative) filesHelp.append(element('code',relative),' is the avatar path from the project folder. ');
    else if (template) filesHelp.append('Save keeps the template format. ');
    else filesHelp.append('Save creates an editable project and its avatar OBJ. ');
    filesHelp.append('Use Save as to put a project and its avatar together in another folder. Export drape OBJ writes only the cloth mesh.');
  }
  projectFiles();
  const patternArea = element('section','',{className:'fashioncraft-pattern'});
  const drapeArea = element('section','',{className:'fashioncraft-drape'});
  const views = element('div','',{className:'fashioncraft-views'});
  const board = document.createElementNS('http://www.w3.org/2000/svg','svg');
  board.setAttribute('aria-label','Pattern board');
  const canvas = element('canvas');
  canvas.setAttribute('aria-label','Garment drape preview');
  const metrics = element('output','Physical time 0 s');
  const worker = new Worker(new URL('./webos/worker.mjs',import.meta.url),{type:'module'});
  const pendingMessages = new Map(), buttons = [];
  let requestId = 0, view, avatar, selected, ctx, binding, pending, unregister, paused = false, dirty = false;
  let templateFormat = null, avatarChanged = false;
  let alive = true, initialized = false, playing = false, timer;

  function check() {
    if (signal.aborted || session !== host.session() || owner !== host.storage.workspaceOwner() || (ctx && !ctx.valid())) {
      throw new DOMException('This Files session ended.', 'AbortError');
    }
    if (paused) throw Error('Files are being transferred.');
  }

  function ask(op,value) {
    check();
    if (!alive) return Promise.reject(Error('The FashionCraft worker stopped. Reopen the editor to restart it.'));
    return new Promise((resolve,reject) => {
      const id = ++requestId;
      pendingMessages.set(id,{resolve,reject});
      worker.postMessage({id,op,value});
    });
  }
  worker.addEventListener('message', ({data:{id,data,error}}) => {
    const request = pendingMessages.get(id);
    if (!request) return;
    pendingMessages.delete(id);
    if (error) request.reject(Error(error));
    else request.resolve(data);
  });
  worker.addEventListener('error', () => {
    alive = false;
    for (const request of pendingMessages.values()) request.reject(Error('The FashionCraft worker stopped.'));
    pendingMessages.clear();
  });

  function text(text) { status.textContent = text; }
  function button(parent,label,fn) {
    const b=element('button',label,{type:'button',disabled:true});
    b.addEventListener('click',fn,{signal});
    buttons.push(b);
    parent.append(b);
    return b;
  }
  function field(parent,label,input) {
    const node=element('label',label);
    input.setAttribute('aria-label',label);
    node.append(input); parent.append(node); return input;
  }
  const number = (value, step = '1') => element('input','',{type:'number',value:String(value),step});
  function options(select, pairs, value) {
    select.replaceChildren(...pairs.map(([key,label]) => element('option',label,{value:key})));
    if (pairs.some(([key]) => key === value)) select.value=value;
  }
  function stateButtons() {
    for (const b of buttons) b.disabled = !initialized || !!pending || paused;
    if (view) {
      undo.disabled ||= !view.canUndo;
      redo.disabled ||= !view.canRedo;
      sew.disabled ||= !edgeA.options.length || !edgeB.options.length;
      unsew.disabled ||= view.seams.length===0;
      anchorButton.disabled ||= !anchor.options.length;
    }
    play.textContent=playing ? 'Pause' : 'Simulate';
  }
  function pause() { playing=false; clearTimeout(timer); stateButtons(); }
  function run(operation) {
    if (pending) return pending;
    pause();
    const work = Promise.resolve().then(operation);
    pending=work;
    stateButtons();
    return work.catch(error => text(error.status===409 ? 'File changed in Files. Use Save as to keep this revision.' : error.message))
      .finally(() => { pending=null; stateButtons(); });
  }
  async function edit(value) {
    let result;
    try {
      result=await ask('edit',value);
    } catch (error) {
      throw Error(editMessage(error.message,value.kind));
    }
    dirty=true;
    setView(result.view,result.selected ?? selected);
    text('Unsaved garment changes');
  }

  button(header,'Open',() => run(open));
  button(header,'Save',() => run(() => save(false)));
  button(header,'Save as',() => run(() => save(true)));
  button(header,'Open avatar OBJ',() => run(async () => {
    const picked = await host.storage.pickWorkspaceFile({extensions:['.obj'],signal});
    if (!picked) return;
    await loadAvatar(pathName(picked));
  }));
  button(header,'Export drape OBJ',() => run(async () => {
    const folder = await host.storage.pickWorkspaceFile({foldersOnly:true,signal});
    if (!folder) return;
    const chosen = await host.ui.prompt('File name',{title:'Export draped mesh',value:'Drape.obj',confirmLabel:'Export',signal});
    if (chosen == null) return;
    const name = chosen.trim();
    if (!name || name.includes('/') || name.includes('\\')) throw Error('Enter one mesh file name.');
    const path = pathName((folder==='/'?'':folder+'/') + (/\.obj$/i.test(name) ? name : name+'.obj'));
    const mesh = await ask('export');
    check();
    await ctx.files.write(path,new Blob([mesh],{type:'text/plain'}),null,{signal});
    check();
    text('Exported '+path.split('/').at(-1));
  }));
  const template=field(header,'Template',element('select'));
  options(template,[['tshirt','T-shirt'],['dress','Dress']],'tshirt');
  button(header,'New garment',() => run(async () => {
    if (!(await discard())) return;
    const result=await ask('new',template.value);
    binding=null; templateFormat=null; avatarChanged=false;
    host.desktop.updateAccountFileBinding(host.w,{owner,path:null,sha256:null});
    projectFiles(); dirty=false; setView(result.view); text('New garment');
  }));
  const undo=button(header,'Undo',() => run(() => history('undo')));
  const redo=button(header,'Redo',() => run(() => history('redo')));
  async function history(op) {
    const result=await ask(op);
    dirty=true; setView(result.view,selected); text('Unsaved garment changes');
  }

  const play=button(drapeArea,'Simulate',() => {
    if (playing) { pause(); return; }
    playing=true; stateButtons();
    void loop();
  });
  button(drapeArea,'Step simulation',() => run(step));
  button(drapeArea,'Reset simulation',() => run(async () => {
    const result=await ask('reset'); setView(result.view,selected);
  }));
  const yaw=field(drapeArea,'Rotate view',element('input','',{type:'range',min:'-180',max:'180',value:'17'}));
  yaw.addEventListener('input', renderDrape, {signal});
  drapeArea.append(metrics, canvas);

  const panelSelect=field(patternArea,'Pattern piece',element('select'));
  panelSelect.addEventListener('change',() => choose(panelSelect.value),{signal});
  patternArea.append(board);
  function group(label) {
    const section=element('div','',{className:'fashioncraft-group'});
    section.setAttribute('role','group');
    section.setAttribute('aria-label',label);
    controls.append(section);
    return section;
  }
  const layout=group('Pattern layout');
  const boardX=field(layout,'Board X (mm)',number(0));
  const boardY=field(layout,'Board Y (mm)',number(0));
  const rotation=field(layout,'Board angle (°)',number(0));
  button(layout,'Apply layout',() => run(() => edit({
    kind:'layout',panel:selected,x:boardX.valueAsNumber/1000,y:boardY.valueAsNumber/1000,rotation:rotation.valueAsNumber,
  })));
  const placement=group('Mannequin placement');
  const placeX=field(placement,'Placement X (mm)',number(0));
  const placeY=field(placement,'Placement Y (mm)',number(0));
  const placeZ=field(placement,'Placement Z (mm)',number(0));
  button(placement,'Apply placement',() => run(() => edit({
    kind:'place',panel:selected,x:placeX.valueAsNumber/1000,y:placeY.valueAsNumber/1000,z:placeZ.valueAsNumber/1000,
  })));
  const points=group('Contour point edit');
  const anchor=field(points,'Contour point',element('select'));
  const anchorX=field(points,'Point X (mm)',number(0));
  const anchorY=field(points,'Point Y (mm)',number(0));
  anchor.addEventListener('change',showAnchor,{signal});
  const anchorButton=button(points,'Move point',() => run(async () => {
    const panel=selected, index=Number(anchor.value);
    const [x,y]=[anchorX.valueAsNumber,anchorY.valueAsNumber];
    try {
      if (!Number.isFinite(x) || !Number.isFinite(y)) throw Error('Enter both coordinates in millimetres.');
      await edit({kind:'move_anchor',panel,anchor:index,x:x/1000,y:y/1000});
    } catch (error) {
      if (panel!==selected || index!==Number(anchor.value)) throw error;
      showAnchor();
      text(`Point ${index+1} stayed at X ${anchorX.value}, Y ${anchorY.value} mm. ${error.message}`);
    }
  }));
  const pieces=group('Pattern pieces');
  const newWidth=field(pieces,'New width (mm)',number(180));
  const newHeight=field(pieces,'New height (mm)',number(260));
  button(pieces,'Add rectangle',() => run(() => edit({
    kind:'add_rectangle',x:0,y:0,width:newWidth.valueAsNumber/1000,height:newHeight.valueAsNumber/1000,
  })));
  button(pieces,'Remove piece',() => run(async () => {
    if (await host.ui.confirm('Remove the selected pattern piece?',{confirmLabel:'Remove',signal})) {
      await edit({kind:'remove_panel',panel:selected});
    }
  }));
  const sewing=group('Seams');
  const edgeA=field(sewing,'Seam edge A',element('select'));
  const edgeB=field(sewing,'Seam edge B',element('select'));
  const reverse=field(sewing,'Reverse seam direction',element('input','',{type:'checkbox',checked:true}));
  const ease=field(sewing,'Allow unequal edges',element('input','',{type:'checkbox'}));
  const sew=button(sewing,'Sew edges',() => run(() => edit({
    kind:'sew',a:JSON.parse(edgeA.value),b:JSON.parse(edgeB.value),reverse:reverse.checked,ease:ease.checked,
  })));
  const seams=field(sewing,'Existing seam',element('select'));
  const unsew=button(sewing,'Remove seam',() => run(() => edit({kind:'remove_seam',seam:seams.value})));
  views.append(patternArea,drapeArea);
  app.append(style,header,status,files,views,controls);
  const resize=new ResizeObserver(renderDrape);
  resize.observe(canvas);
  const boardResize=new ResizeObserver(markSelection);
  boardResize.observe(board);

  async function step() {
    const data=await ask('step');
    view.points=data.points; view.time=data.time;
    if (!templateFormat) dirty=true;
    metrics.textContent='Physical time '+data.time.toFixed(3)+' s · '+data.contacts+' contacts';
    renderDrape();
  }
  async function loop() {
    if (!playing || signal.aborted) return;
    try { await step(); }
    catch (error) { pause(); text(error.message); return; }
    if (playing) timer=setTimeout(loop,0);
  }
  function renderDrape() { if (avatar && view) drawDrape(canvas,avatar,view,Number(yaw.value)); }
  function markSelection() {
    if (!view) return;
    const piece=view.panels.find(panel => panel.id===selected);
    markPoints(board,piece,Number(anchor.value),index => {
      anchor.value=String(index);
      showAnchor();
      anchor.focus({preventScroll:true});
    });
  }
  function showAnchor() {
    const point=view?.panels.find(panel => panel.id===selected)?.anchors[Number(anchor.value)];
    anchorX.disabled=anchorY.disabled=anchor.disabled=!point;
    [anchorX.value,anchorY.value]=point ? point.map(x => (x*1000).toFixed(1)) : ['',''];
    markSelection();
  }
  function choose(id) {
    const panel=view.panels.find(row => row.id===id);
    if (!panel) return;
    selected=id; panelSelect.value=id;
    [boardX.value,boardY.value]=panel.origin.map(x => (x*1000).toFixed(1));
    rotation.value=String(panel.rotation);
    [placeX.value,placeY.value,placeZ.value]=panel.placement.map(x => (x*1000).toFixed(1));
    options(anchor,panel.anchors.map((_,i) => [String(i),'Point '+(i+1)]),anchor.value);
    drawBoard(board,view,selected,choose);
    showAnchor();
    stateButtons();
  }
  function setView(next, selection) {
    view=next;
    options(panelSelect,view.panels.map(panel => [panel.id,panel.name]),selection);
    options(seams,view.seams.map(row => [row.id,row.id]),seams.value);
    const edges=view.panels.flatMap(panel => panel.edges.map(edge => [
      JSON.stringify({panel:panel.id,side:panel.anchors.length?'top':edge.name.toLowerCase(),range:[0,1],
        ...(panel.anchors.length?{edge:edge.name}:{})}),
      panel.name+' / '+edge.name,
    ]));
    options(edgeA,edges,edgeA.value);
    options(edgeB,edges,edgeB.value);
    choose(panelSelect.value);
    metrics.textContent='Physical time '+view.time.toFixed(3)+' s';
    renderDrape();
  }

  function bind(path,sha256) {
    if (!hashPattern.test(sha256)) throw Error('Files did not confirm the saved revision.');
    binding={path,sha256};
    host.desktop.updateAccountFileBinding(host.w,{owner,...binding});
  }
  async function discard() {
    return !dirty || await host.ui.confirm('Discard the current unsaved garment changes?',{confirmLabel:'Discard',signal});
  }
  async function loadAvatar(path,expected) {
    const file = await ctx.files.read(path,{signal});
    check();
    if (expected && file.sha256 !== expected) throw Error('Reopen the current avatar revision.');
    if (file.data.byteLength > 8*1024*1024) throw Error('Choose an OBJ avatar smaller than 8 MiB.');
    const result = await ask('avatar',decoder.decode(file.data));
    avatar = result.avatar;
    dirty=true; avatarChanged=true;
    setView(result.view,selected);
    projectFiles(null,!!templateFormat);
    text('Opened avatar '+path.split('/').at(-1));
  }
  async function load(path,expected) {
    if (/\.obj$/i.test(path)) return loadAvatar(path,expected);
    check();
    const file=await ctx.files.read(path,{signal});
    check();
    if (expected && expected!==file.sha256) throw Error('The garment changed in Files. Reopen its current revision.');
    if (file.data.byteLength > maxBytes) throw Error('This garment exceeds the 2 MiB project limit.');
    const source = decoder.decode(file.data);
    const metadata = JSON.parse(source);
    const fitting = typeof metadata?.avatar_path === 'string';
    let result;
    if (fitting) {
      const relative = metadata.avatar_path;
      if (relative.startsWith('/') || relative.includes(':')) throw Error('The avatar must be a relative OBJ file in My files.');
      const assetPath = pathName(path.slice(0,path.lastIndexOf('/')+1) + relative);
      const asset = await ctx.files.read(assetPath,{signal}).catch(error => {
        if (error.status===404) throw Error(`Missing avatar. Restore ${relative} relative to the project folder and reopen the project.`);
        throw error;
      });
      check();
      if (asset.data.byteLength > 8*1024*1024) throw Error('The linked avatar exceeds 8 MiB.');
      result = await ask('open-fitting',{source,avatar:decoder.decode(asset.data)});
      avatar = result.avatar;
    } else {
      result = await ask('open',source);
    }
    templateFormat = fitting ? null : metadata.format; avatarChanged=false;
    check();
    bind(path,file.sha256);
    projectFiles(fitting ? metadata.avatar_path : null,!fitting);
    setView(result.view); dirty=false;
    text('Opened '+path.split('/').at(-1));
  }
  async function open() {
    if (!(await discard())) return;
    const selectedFile=await host.storage.pickWorkspaceFile({extensions:['.json'],signal});
    if (selectedFile) await load(pathName(selectedFile));
  }
  async function fittingDocument(projectPath) {
    const avatar = new TextEncoder().encode(await ask('avatar-obj'));
    const sha = Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256',avatar)),b=>b.toString(16).padStart(2,'0')).join('');
    const name = 'avatar-'+sha+'.obj';
    const path = projectPath.slice(0,projectPath.lastIndexOf('/')+1)+name;
    const json = await ask('fitting-document',name);
    check();
    try {
      await ctx.files.write(path,new Blob([avatar],{type:'text/plain'}),null,{signal});
    } catch (error) {
      if (error.status !== 409) throw error;
      const current = await ctx.files.read(path,{signal});
      if (current.sha256 !== sha) throw Error('The linked avatar changed. Choose a different folder.');
    }
    return {json,name};
  }
  async function save(as) {
    check();
    let path=binding?.path;
    if (as || !path) {
      const folder=await host.storage.pickWorkspaceFile({foldersOnly:true,signal});
      if (!folder) return;
      let name=await host.ui.prompt('File name',{title:'Save FashionCraft garment',value:'Garment'+extension,confirmLabel:'Save',signal});
      if (name==null) return;
      name=name.trim();
      if (!name || /[/\\\x00-\x1f]/.test(name)) throw Error('Enter one garment file name.');
      if (!/\.(?:clothcraft|fashioncraft)\.json$/i.test(name)) name+=extension;
      path=pathName((folder==='/'?'':folder+'/')+name);
    }
    const templateOnly = templateFormat && path === binding?.path;
    if (templateOnly && avatarChanged) throw Error('Use Save as to keep the replacement avatar in a fitting project.');
    const {json,name} = templateOnly ? {json:await ask('document',templateFormat)} : await fittingDocument(path);
    check();
    const revision=await ctx.files.write(path,new Blob([json],{type:'application/json'}),binding?.path===path?binding.sha256:null,{signal});
    check();
    bind(path,revision.sha256); if (!templateOnly) templateFormat=null; avatarChanged=false; dirty=false;
    projectFiles(name,templateOnly);
    text('Saved '+path.split('/').at(-1));
  }
  const ready=(async () => {
    ctx=await host.storage.workspaceFileContext();
    check();
    if (ctx.owner!==owner) throw Error('This editor belongs to another Files workspace.');
    unregister=ctx.registerFileWriter?.(async () => {
      pause();
      if (pending) await pending;
      if (dirty) throw Error('Save your FashionCraft garment before transferring Files.');
      paused=true; app.inert=true; stateButtons();
      return () => { paused=false; app.inert=false; stateButtons(); };
    });
    const initial=await ask('init');
    avatar=initial.avatar;
    setView(initial.view);
    const file=host.w.launchContext;
    if (file) {
      if (file.storage!=='account' || file.owner!==owner) throw Error('Open a garment from your Files.');
      try {
        await load(pathName(file.path),file.restore?null:file.sha256);
      } catch (error) {
        check();
        host.desktop.updateAccountFileBinding(host.w,{owner,path:null,sha256:null});
        text(error.message);
      }
    } else text('FashionCraft is ready');
    initialized=true; stateButtons();
  })();
  ready.catch(error => text(error.message));
  return {
    element:app,ready,focus:() => panelSelect.focus(),
    inspect:() => ({ready:!!view,path:binding?.path??null,pieces:view?.panels.length??0,time:view?.time??0,dirty}),
    async requestClose() { pause(); if (pending) await pending.catch(() => {}); return discard(); },
    dispose() {
      pause(); unregister?.(); abort.abort(); resize.disconnect(); boardResize.disconnect(); worker.terminate();
      for (const request of pendingMessages.values()) request.reject(new DOMException('FashionCraft closed.','AbortError'));
      pendingMessages.clear();
    },
  };
}
