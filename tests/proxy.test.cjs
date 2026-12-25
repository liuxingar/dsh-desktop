const {test} = require('node:test');
const assert = require('node:assert/strict');
const vm = require('node:vm');
const fs = require('node:fs');
const script = fs.readFileSync('ui/app.js', 'utf8');

async function setup(proxy, fail = false) {
  const elements = new Map(), calls = [];
  const node = () => ({value:'', setAttribute(){}, replaceChildren(){}, append(){},
    showModal(){ this.open = true; }, close(){ this.open = false; }});
  const get = id => {
    if (!elements.has(id)) elements.set(id, node());
    return elements.get(id);
  };
  async function invoke(command, args) {
    if (command === 'list') return {servers:[], update_proxy:proxy};
    if (command === 'status') return '';
    calls.push([command, JSON.parse(JSON.stringify(args))]);
    if (fail) throw Error('无法连接 GitHub');
    return command === 'test_update_proxy' ? '连接成功' : '已保存，下次请求生效';
  }
  vm.runInNewContext(script, {URL, setTimeout(){}, window:{__TAURI__:{core:{invoke}}},
    document:{getElementById:get, querySelector:get, querySelectorAll:()=>[], createElement:node}});
  await new Promise(resolve => setImmediate(resolve));
  get('token').value = 'gateway-secret';
  get('proxyOpen').onclick();
  return {get, calls, save:()=>get('proxyForm').onsubmit({preventDefault(){}})};
}

test('legacy config uses system mode, custom test does not persist or include gateway data', async () => {
  const {get,calls,save} = await setup();
  assert.equal(get('proxyMode').value,'system');
  assert.equal(get('proxyFields').hidden,true);
  get('proxyMode').value = 'http';
  get('proxyMode').onchange();
  assert.equal(get('proxyFields').hidden,false);
  get('proxyPort').value = '7890';
  await get('proxyTest').onclick();
  assert.equal(get('proxyResult').textContent,'连接成功');
  get('proxyCancel').onclick(); get('proxyOpen').onclick();
  assert.equal(get('proxyMode').value,'system');
  await save();
  assert.deepEqual(calls,[['test_update_proxy',{proxy:{mode:'http',host:'127.0.0.1',port:7890}}],
    ['save_update_proxy',{proxy:{mode:'system',host:'',port:0}}]]);
  assert.equal(get('token').value,'gateway-secret');
});

test('custom SOCKS5 survives reopening, direct mode discards custom fields', async () => {
  const {get,calls,save} = await setup({mode:'socks5',host:'localhost',port:1080});
  assert.equal(get('proxyPort').value,'1080');
  get('proxyHost').value = ' proxy.local ';
  await save();
  assert.equal(get('proxyDialog').open,false);
  get('proxyOpen').onclick();
  assert.equal(get('proxyHost').value,'proxy.local');
  get('proxyMode').value = 'direct';
  get('proxyMode').onchange();
  await save();
  assert.deepEqual(calls,[['save_update_proxy',{proxy:{mode:'socks5',host:'proxy.local',port:1080}}],
    ['save_update_proxy',{proxy:{mode:'direct',host:'',port:0}}]]);
});

test('invalid inputs never reach IPC, failed save keeps the dialog editable', async () => {
  const {get,calls,save} = await setup({mode:'http',host:'localhost',port:1234},true);
  for(const host of ['','http://localhost','user:pass@host','host:8080']) {
    get('proxyHost').value = host; await save();
  }
  get('proxyHost').value='localhost';
  for(const port of ['','0','1e4','65536']) {
    get('proxyPort').value = port; await save();
  }
  assert.equal(calls.length,0);
  get('proxyPort').value = '8080'; await save();
  assert.equal(calls.length,1);
  assert.equal(get('proxyDialog').open,true);
  assert.equal(get('proxyResult').className,'error');
  assert.equal(get('proxyResult').textContent,'无法连接 GitHub');
});
