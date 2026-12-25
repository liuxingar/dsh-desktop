'use strict';
const action = name => window.__TAURI__.core.invoke('titlebar_action', {name});
const byId = id => document.getElementById(id);
for (const name of ['settings','update','minimize','maximize','close']) {
  byId(name).onclick = () => action(name);
}
byId('drag').onmousedown = e => {
  if (e.button === 0) action(e.detail === 2 ? 'maximize' : 'drag');
};
byId('drag').oncontextmenu = e => e.preventDefault();
window.__dshDesktopVersion = version => {
  const button = byId('update');
  button.hidden = !version;
  button.title = version ? `发现新版本 v${version}，点击更新` : '检查更新';
  button.setAttribute('aria-label', button.title);
};
window.__dshMaximized = maximized => {
  const button = byId('maximize');
  button.title = maximized ? '还原' : '最大化';
  button.setAttribute('aria-label',button.title);
  byId('box').setAttribute('d',maximized ? 'M2 5h9v9H2zM5 5V2h9v9h-3' : 'M3 3h10v10H3z');
};
action('init').then(([title,version,maximized]) => {
  byId('title').textContent = title;
  window.__dshDesktopVersion(version);
  window.__dshMaximized(maximized);
});
