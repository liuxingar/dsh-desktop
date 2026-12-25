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

test('gateway toolbar shows updates only when available and survives header replacement', () => {
  const src = fs.readFileSync('src-tauri/src/toolbar.js','utf8');
  const opened = [];
  const window = {open: url => opened.push(url)};
  window.top = window;
  const element = () => ({style:{},children:[],setAttribute(){},append(child){this.children.push(child);child.parentNode=this;}});
  let corner = element(), refresh;
  const document = {createElement:element,createElementNS:element,querySelector:()=>corner,addEventListener(_,fn){fn();}};
  const context = {window,document,location:{origin:'https://auth.test'},__GATEWAY__:'https://nas.test',__ACTION__:'https://desktop.invalid/id/',__VERSION__:null,
    MutationObserver:class {constructor(fn){refresh=fn;} observe(){}}};
  vm.runInNewContext(src,context);
  assert.equal(corner.children.length,0);
  context.location.origin=context.__GATEWAY__;
  vm.runInNewContext(src,context);
  const [update,gear]=corner.children[0].children;
  assert.equal(update.style.display,'none');
  window.__dshDesktopVersion('1.4.0');
  assert.equal(update.style.display,'grid');
  assert.match(update.title,/1\.4\.0/);
  gear.onclick({isTrusted:false});
  gear.onclick({isTrusted:true});
  update.onclick({isTrusted:true});
  assert.deepEqual(opened,['https://desktop.invalid/id/settings','https://desktop.invalid/id/update']);
  corner=element(); refresh(); refresh();
  assert.equal(corner.children.length,1);
  window.__dshDesktopVersion(null);
  assert.equal(update.style.display,'none');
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

const observer = fs.readFileSync('src-tauri/src/activity.js','utf8').replace('__GATEWAY__','"https://nas.test"');
function page(origin = 'https://nas.test') {
  const window = {location:{origin}};window.top = window;window.window = window;
  vm.runInNewContext(observer,window);
  return window;
}
test('login pages never install the DSH observer', () => {
  const login=page('https://auth.test');
  assert.equal('__ModuleLoader__' in login,false);
  assert.equal('__dshDesktopActivity' in login,false);
});
test('DSH status stream: baseline, rebind, approval, completed and failed turns', () => {
  const win=page();const callbacks=[];let ready=false;
  const rows=new Map([['private-id',{completionUnread:true}]]);
  const status={subscribe:fn=>callbacks.push(fn),getSnapshot:()=>rows,
    readingReady:{subscribe:fn=>callbacks.push(fn),getSnapshot:()=>ready}};
  const ctx={get:name=>name==='uiSession:sessionStatus'?status:null};
  const loader={load(){throw Error('queue should have switched')}};
  win.__ModuleLoader__=loader;
  let module;
  loader.load = item => {module=item.factory()};
  loader.load({id:'@deepseek-ai/dsh-client-ui-session-status',factory:()=>({apply:()=>42})});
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
