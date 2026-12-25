"use strict";
const $ = id => document.getElementById(id);
const invoke = (...args) => window.__TAURI__.core.invoke(...args);
const dialog = document.querySelector('dialog');
const form = document.querySelector('form');
let config = {servers: [], auto: null};
let selected = null;
let busy = false;
let account = false;

function setMode(enabled) {
  account = enabled;
  $('tokenPanel').hidden = enabled;
  $('accountPanel').hidden = !enabled;
  $('accountMode').setAttribute('aria-pressed', String(enabled));
  $('tokenMode').setAttribute('aria-pressed', String(!enabled));
  $('token').value = '';
  $('site').value = '';
  notice();
}
$('accountMode').onclick = () => { if (!account) setMode(true); };
$('tokenMode').onclick = () => { if (account) setMode(false); };

async function identify(url) {
  const origin = await invoke('account_site', {url});
  const external = origin !== new URL(url).origin;
  if (external || !$('site').value.trim()) $('site').value = origin;
  notice(external ? `网关将跳转至 ${origin}。确认这是你的登录站点后，再点「保存并连接」。` : '网关可达，连接后在远程窗口完成登录。', 'ok');
  return external;
}

function trustedOrigin(value) {
  const site = new URL(value);
  if (site.protocol !== 'https:' || site.username || site.password || site.pathname !== '/' || site.search || site.hash) {
    throw new Error('登录站点只需填写 HTTPS 地址和端口，不含路径、账号或参数。');
  }
  return site.origin;
}

function clean(text) {
  let result = String(text).replace(/(token=)[^&#\s]*/gi, '$1***');
  const token = $('token').value.trim();
  if (token) result = result.replaceAll(token, '***');
  return result;
}

function notice(message = '', kind = '') {
  $('notice').textContent = clean(message);
  $('notice').className = kind;
}

function parseLink(text) {
  let url;
  try { url = new URL(text.trim()); }
  catch { throw new Error('请输入完整的网关地址，包括 https://。'); }
  if (url.protocol !== 'https:' || url.username || url.password) {
    throw new Error('请使用不含用户名和密码的 HTTPS 地址。');
  }
  if (url.searchParams.getAll('token').length > 1) throw new Error('启动链接只能包含一个令牌。');
  const token = url.searchParams.get('token');
  url.search = '';
  url.hash = '';
  return {url: url.href, token};
}

function extract(link) {
  if (account && link.token !== null) throw new Error('账号登录请使用不含 Token 的网关地址，或选择 Token 授权。');
  $('url').value = link.url;
  if (link.token !== null) {
    $('token').value = link.token;
    notice('已分离访问令牌。令牌仅用于测试和连接。');
  }
  return link.url;
}

$('url').onpaste = event => {
  const text = event.clipboardData.getData('text');
  if (!/[?&]token=/i.test(text)) return;
  event.preventDefault();
  $('token').value = '';
  try { extract(parseLink(text)); }
  catch (error) { notice(error.message, 'error'); }
};
$('url').oninput = () => {
  $('site').value = '';
  $('token').value = '';
  notice();
};

function child(parent, tag, text) {
  const item = document.createElement(tag);
  item.textContent = text;
  parent.append(item);
  return item;
}

function select(server) {
  selected = server?.id ?? null;
  $('title').textContent = server ? '网关设置' : '新增网关';
  $('delete').hidden = !server;
  $('name').value = server?.name ?? '';
  $('url').value = server?.url ?? '';
  setMode(server?.auth?.mode === 'account');
  if (account) $('site').value = server.auth.origin;
  $('remember').checked = server?.remember ?? true;
  $('auto').checked = !!server && config.auto === selected;
  $('tray').checked = config.tray;
  $('startup').checked = config.startup;
  $('notifications').checked = config.notifications ?? true;
  notice();
  const list = $('servers');
  list.replaceChildren();
  if (!config.servers.length) child(list, 'p', '还没有网关，请添加第一个连接。');
  for (const item of config.servers) {
    const button = child(list, 'button', '');
    button.setAttribute('aria-current', String(item.id === selected));
    button.title = item.name + ' · ' + item.url;
    child(button, 'strong', item.name);
    if (item.id === config.auto) child(button, 'em', '自动');
    child(button, 'small', (item.auth?.mode === 'account' ? '账号 · ' : 'Token · ') + item.url);
    button.onclick = () => select(item);
  }
}

async function run(label, task) {
  if (busy) return;
  busy = true;
  document.querySelectorAll('button,input').forEach(el => el.disabled = true);
  notice(label);
  try { await task(); }
  catch (error) { notice(error?.message || error || '操作失败，请重试。', 'error'); }
  finally {
    busy = false;
    document.querySelectorAll('button,input').forEach(el => el.disabled = false);
  }
}

async function load() {
  config = await invoke('list');
  select(config.servers.find(s => s.id === config.auto) ?? config.servers[0]);
}

$('add').onclick = () => { select(); $('name').focus(); };
$('test').onclick = () => run('正在测试连接…', async () => {
  const url = extract(parseLink($('url').value));
  if (account) return identify(url);
  notice(await invoke('probe', {url, token: $('token').value.trim()}), 'ok');
});

form.onsubmit = event => {
  event.preventDefault();
  const connect = event.submitter === $('connect');
  return run('正在保存…', async () => {
    const name = $('name').value.trim();
    if (!name) throw new Error('请输入网关名称。');
    const url = extract(parseLink($('url').value));
    if (account && !$('site').value.trim() && await identify(url)) return;
    const token = account ? '' : $('token').value.trim();
    const auth = account ? {mode:'account', origin:trustedOrigin($('site').value.trim())} : {mode:'token'};
    const input = {id: selected, name, url, auth, remember: $('remember').checked, auto: $('auto').checked};
    const old = new Set(config.servers.map(s => s.id));
    config = await invoke('save', {input});
    const matches = config.servers.filter(s => selected ? s.id === selected : !old.has(s.id));
    if (matches.length !== 1) {
      select();
      throw new Error('无法确定已保存的网关，请从列表选择后连接。');
    }
    select(matches[0]);
    if (!connect) {
      notice(token ? '网关已保存。访问令牌未保存，连接时请重新输入。' : '网关已保存。', 'ok');
      return;
    }
    notice('已保存，正在连接…');
    try { await invoke('connect', {id: selected, token}); }
    catch (error) {
      $('token').value = token;
      throw error;
    }
    notice('已发起连接。', 'ok');
  });
};

$('delete').onclick = () => {
  const server = config.servers.find(s => s.id === selected);
  $('details').textContent = `将从此设备移除「${server.name}」的连接配置。`;
  dialog.showModal();
};
$('cancel').onclick = () => dialog.close();
$('confirm').onclick = () => {
  dialog.close();
  return run('正在删除…', async () => {
    await invoke('remove', {id: selected});
    select();
    await load();
    notice('网关已删除。', 'ok');
  });
};

$('testNotification').onclick = () => run('正在发送…', async () => {
  await invoke('test_notification');
  notice('已提交通知。未看到横幅时，请检查 Windows 通知设置与勿扰模式。','ok');
});
window.__dshDesktopVersion = version => {
  $('available').hidden = !version;
  $('available').textContent = version ? `↓ 更新到 v${version}` : '';
};
$('available').onclick = $('update').onclick = () => run('正在查询 GitHub Releases…', async () => {
  notice(await invoke('check_update'), 'ok');
});
$('releases').onclick = () => run('正在打开发布页…', async () => {
  await invoke('open_releases'); notice();
});
$('notifications').onchange = $('tray').onchange = $('startup').onchange = () => run('正在保存偏好…', async () => {
  const prefs = {tray: $('tray').checked, startup: $('startup').checked, notifications: $('notifications').checked};
  try {
    await invoke('preferences', prefs);
    Object.assign(config, prefs);
    notice('桌面偏好已保存。', 'ok');
  } finally {
    $('tray').checked = config.tray;
    $('startup').checked = config.startup;
    $('notifications').checked = config.notifications ?? true;
  }
});

async function poll() {
  const state = $('state');
  try {
    const text = clean(await invoke('status') || '尚未连接');
    state.textContent = text;
    state.className = /错误|失败|异常|断开/.test(text) ? 'error' : /已连接/.test(text) ? 'ok' : '';
  } catch {
    state.textContent = '无法读取连接状态';
    state.className = 'error';
  }
  setTimeout(poll, document.hidden ? 6000 : 1800);
}

run('正在读取网关…', load);
poll();
