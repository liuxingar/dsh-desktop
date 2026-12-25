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
