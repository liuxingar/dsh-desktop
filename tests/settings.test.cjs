const { test } = require('node:test');
const assert = require('node:assert/strict');
const vm = require('node:vm');
const fs = require('node:fs');
const script = fs.readFileSync('ui/app.js', 'utf8');

// Exercise the actual form handlers with a fake local IPC transport, never a live NAS.
async function settings(site = 'https://auth.test:8443') {
  const elements = new Map();
  const element = () => ({ value: '', append() {}, setAttribute() {}, replaceChildren() {}, focus() {} });
  function get(id) {
    if (!elements.has(id)) elements.set(id, element());
    return elements.get(id);
  }
  const calls = [];
  const config = { servers: [], auto: null, tray: true, startup: false };
  async function invoke(command, args) {
    calls.push([command, args]);
    if (command === 'save') return { ...config, servers: [{...args.input, id: 'new-id'}] };
    if (command === 'list') return config;
    if (command === 'probe') return 'OK';
    if (command === 'account_site') return site;
  }
  vm.runInNewContext(script, {
    document: {getElementById: get, querySelector: get, querySelectorAll: () => [], createElement: element},
    window: {__TAURI__: {core: {invoke}}}, URL, setTimeout() {}
  });
  await new Promise(resolve => setImmediate(resolve));
  return {get, calls};
}

test('local title bar places settings before minimize and handles window actions', async () => {
  const html = fs.readFileSync('ui/titlebar.html','utf8');
  assert.deepEqual([...html.matchAll(/<button id="(\w+)"/g)].map(m=>m[1]), ['update','settings','minimize','maximize','close']);
  const calls = [];
  const elements = new Map();
  function get(id) {
    if (!elements.has(id)) elements.set(id, {setAttribute(){}});
    return elements.get(id);
  }
  const window = {__TAURI__:{core:{invoke:async (cmd,{name})=>{
    assert.equal(cmd,'titlebar_action'); calls.push(name);
    if(name==='init') return ['家庭NAS · DSH Desktop',null,false];
  }}}};
  vm.runInNewContext(fs.readFileSync('ui/titlebar.js','utf8'),{window,document:{getElementById:get}});
  await new Promise(resolve=>setImmediate(resolve));
  assert.equal(get('title').textContent,'家庭NAS · DSH Desktop');
  assert.equal(get('update').hidden,true);
  window.__dshDesktopVersion('1.4.0');
  assert.equal(get('update').hidden,false);
  window.__dshMaximized(true);
  assert.equal(get('maximize').title,'还原');
  get('drag').onmousedown({button:0,detail:2});
  for(const id of ['settings','update','minimize','maximize','close']) get(id).onclick();
  assert.deepEqual(calls,['init','maximize','settings','update','minimize','maximize','close']);
});

test('startup URL is split; the credential never reaches save', async () => {
  const {get, calls} = await settings();
  get('name').value = 'Home';
  get('url').onpaste({clipboardData: {getData: () => 'https://nas.test/ui/?token=a%2Bb%26c'}, preventDefault() {}});
  assert.equal(get('url').value, 'https://nas.test/ui/');
  await get('test').onclick();
  await get('form').onsubmit({submitter: get('connect'), preventDefault() {}});
  assert.deepEqual(calls.slice(-3).map(c => c[0]), ['probe', 'save', 'connect']);
  assert.equal(calls.at(-1)[1].token, 'a+b&c');
  assert.equal(calls.at(-1)[1].id, 'new-id');
  assert.equal(calls.at(-2)[1].input.url, 'https://nas.test/ui/');
  assert.equal('token' in calls.at(-2)[1].input, false);
  assert.equal(calls.at(-2)[1].input.auth.mode, 'token');
  assert.equal(get('token').value, '');
});

test('changing address clears token and plaintext HTTP cannot be probed', async () => {
  const {get, calls} = await settings();
  get('token').value = 'dummy';
  get('url').value = 'http://elsewhere.test/';
  get('url').oninput();
  assert.equal(get('token').value, '');
  await get('test').onclick();
  assert.equal(get('notice').className, 'error');
  assert.ok(!calls.some(([cmd]) => cmd === 'probe'));
});

test('Authelia origin needs confirmation before saving and never gets a token', async () => {
  const {get, calls} = await settings();
  get('name').value = 'Home';
  get('url').value = 'https://nas.test:36200/';
  get('token').value = 'old-token';
  get('accountMode').onclick();
  assert.equal(get('token').value, '');
  const submit = () => get('form').onsubmit({submitter:get('connect'),preventDefault(){}});
  await submit();
  assert.equal(get('site').value, 'https://auth.test:8443');
  assert.equal(calls.at(-1)[0], 'account_site');
  assert.ok(!calls.some(([cmd]) => cmd === 'save' || cmd === 'connect'));
  await submit();
  assert.equal(calls.at(-2)[1].input.auth.origin, 'https://auth.test:8443');
  assert.equal(calls.at(-2)[1].input.auth.mode, 'account');
  assert.equal(calls.at(-1)[1].token, '');
  assert.ok(!JSON.stringify(calls).includes('old-token'));
  assert.equal(get('tokenPanel').hidden, true);
  get('url').oninput();
  assert.equal(get('site').value, '');
});

test('same-origin account login works directly; token links are rejected', async () => {
  const {get,calls} = await settings('https://nas.test');
  get('accountMode').onclick();
  get('name').value = 'Office';
  get('url').value = 'https://nas.test/?token=old';
  await get('test').onclick();
  assert.equal(get('notice').className, 'error');
  get('url').value = 'https://nas.test/';
  await get('form').onsubmit({submitter:get('connect'),preventDefault(){}});
  assert.deepEqual(calls.slice(-3).map(c => c[0]), ['account_site','save','connect']);
  assert.equal(calls.at(-2)[1].input.auth.origin,'https://nas.test');
});

test('notification preference and local commands do not include gateway credentials', async () => {
  const {get, calls} = await settings();
  get('token').value = 'dummy-secret';
  get('notifications').checked = false;
  await get('notifications').onchange();
  assert.equal(calls.at(-1)[1].notifications, false);
  await get('testNotification').onclick();
  await get('update').onclick();
  assert.deepEqual(calls.slice(-2).map(c=>c[0]), ['test_notification','check_update']);
  assert.ok(!JSON.stringify(calls).includes('dummy-secret'));
});

const observer = fs.readFileSync('src-tauri/src/activity.js','utf8').replaceAll('__GATEWAY__','"https://nas.test"');
function page(origin = 'https://nas.test', document = {body:{innerText:''}, querySelector:()=>null}) {
  const window = {location:{origin}, document};window.top = window;window.window = window;
  vm.runInNewContext(observer,window);
  return window;
}
test('login pages never install the DSH observer', () => {
  const login=page('https://auth.test', {body:{innerText:'Please sign in'}, querySelector:selector => selector.includes('password') ? {} : null});
  assert.equal('__ModuleLoader__' in login,false);
  assert.equal('__dshDesktopActivity' in login,false);
  assert.equal(login.__dshDesktopAuth(), true);
});
test('gateway pages expose a non-expired auth signal', () => {
  const win=page();
  assert.equal(win.__dshDesktopAuth(), false);
});
test('DSH status stream: baseline, rebind, approval, completed and failed turns', () => {
  const win=page();const callbacks=[];let ready=false;
  const rows=new Map([['private-id',{completionUnread:true}]]);
  const status={subscribe:fn=>callbacks.push(fn),getSnapshot:()=>rows,
    readingReady:{subscribe:fn=>callbacks.push(fn),getSnapshot:()=>ready}};
  const list = snapshot => ({list:{subscribe:fn=>callbacks.push(fn),getSnapshot:snapshot}});
  const stores = {
    'uiSession:sessionStatus':status,
    sessions:list(()=>({phase:'ready',ids:[...rows.keys()],byId:Object.fromEntries([...rows.keys()].map(id=>[id,{id}]))})),
    workspaces:list(()=>({phase:'ready',archivedSessionIds:[]}))
  };
  const ctx={get:name=>stores[name]};
  const loader={load(){throw Error('queue should have switched')}};
  win.__ModuleLoader__=loader;
  let module;
  loader.load = item => {module=item.factory()};
  loader.load({id:'@deepseek-ai/dsh-client-ui-workspace',factory:()=>({apply:()=>42})});
  assert.equal(module.apply(ctx),42);
  const read=()=>JSON.parse(JSON.stringify(win.__dshDesktopActivity()));
  assert.equal(read(),null);
  const notify=()=>callbacks.forEach(fn=>fn());
  ready=true;notify();
  assert.deepEqual(read(),{unread:1,pending:0,running:0,done:0,failed:0,waiting:0});
  rows.set('another',{running:true,pendingInteraction:'approval'});notify();notify();
  assert.equal(read().waiting,1);assert.equal(read().pending,1);
  rows.set('another',{completionUnread:true});notify();
  assert.equal(read().done,1);assert.equal(read().unread,2);
  rows.set('another',{running:true});notify();
  rows.set('another',{completionUnread:true,completionFailed:true});notify();
  assert.equal(read().failed,1);
  ready=false;notify();ready=true;notify();
  assert.equal(read().failed,1);
  assert.ok(!JSON.stringify(read()).includes('private-id'));
});

test('sidebar scope excludes retained, archived and internal sessions without replaying alerts', () => {
  const win = page();
  function store(value) {
    const listeners = [];
    return {getSnapshot:()=>value, subscribe:fn=>listeners.push(fn), notify:()=>listeners.forEach(fn=>fn())};
  }
  const byId = {normal:{}, scheduled:{origin:'schedule'}, archived:{}, child:{origin:'subagent'},
    hidden:{origin:'side'}, draft:{blank:true}};
  const catalog = {phase:'ready',ids:Object.keys(byId),byId};
  const registry = {phase:'loading',archivedSessionIds:['archived'],items:[
    {sessionIds:['normal']},{sessionIds:['scheduled','archived'],expanded:false}
  ]};
  const rows = new Map([...catalog.ids,'deleted'].map(id=>[id,{}]));
  const status = Object.assign(store(rows),{readingReady:store(true)});
  const sessions = {list:store(catalog)}, workspaces = {list:store(registry)};
  const stores = {'uiSession:sessionStatus':status,sessions,workspaces};
  win.__ModuleLoader__ = {load:entry=>entry.factory().apply({get:name=>stores[name]})};
  win.__ModuleLoader__.load({id:'@deepseek-ai/dsh-client-ui-workspace',factory:()=>({apply(){}})});
  const read = ()=>JSON.parse(JSON.stringify(win.__dshDesktopActivity()));
  assert.equal(read(),null);
  registry.phase='ready'; workspaces.list.notify();
  for (const id of rows.keys()) rows.set(id,{completionUnread:true,pendingInteraction:'approval',completionFailed:true});
  rows.set('normal',{running:true});
  status.notify();
  assert.deepEqual(read(),{running:1,unread:1,pending:1,done:0,failed:1,waiting:1});
  registry.archivedSessionIds.push('scheduled'); workspaces.list.notify();
  assert.deepEqual(read(),{running:1,unread:0,pending:0,done:0,failed:1,waiting:1});
  registry.archivedSessionIds=[]; workspaces.list.notify();
  assert.deepEqual(read(),{running:1,unread:2,pending:2,done:0,failed:1,waiting:1});
  catalog.ids=['normal']; sessions.list.notify();
  assert.deepEqual(read(),{running:1,unread:0,pending:0,done:0,failed:1,waiting:1});
});
