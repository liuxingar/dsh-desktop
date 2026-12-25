// Inject only in the top-level gateway. No Tauri IPC access for remote pages.
(() => {
  if (window !== window.top || location.origin !== __GATEWAY__) return;
  const open = window.open.bind(window);
  const action = __ACTION__;
  let version = __VERSION__;
  const controls = document.createElement('span');
  controls.style.cssText = 'display:inline-flex;align-items:center;gap:4px;pointer-events:auto';
  function button(name, label, path) {
    const b = document.createElement('button');
    b.type = 'button';
    b.title = label;
    b.setAttribute('aria-label', label);
    b.style.cssText = 'display:grid;place-items:center;width:30px;height:30px;padding:0;border:0;border-radius:7px;background:transparent;color:inherit;cursor:pointer';
    b.onmouseenter = () => b.style.background = 'rgba(128,128,128,.16)';
    b.onmouseleave = () => b.style.background = 'transparent';
    const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    const glyph = document.createElementNS(svg.namespaceURI, 'path');
    for (const [attr, value] of Object.entries({width:19,height:19,viewBox:'0 0 24 24',fill:'none',stroke:'currentColor','stroke-width':1.8,'stroke-linecap':'round','stroke-linejoin':'round'})) svg.setAttribute(attr,value);
    glyph.setAttribute('d',path);
    svg.append(glyph);
    b.append(svg);
    b.onclick = e => {
      if (e.isTrusted) open(action + name, '_blank', 'noopener,noreferrer');
    };
    controls.append(b);
    return b;
  }
  const update = button('update','检查更新','M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0M12 6v11m-5-5 5 5 5-5');
  update.style.color = '#3685f5';
  button('settings','网关设置','M10 2h4l.6 2.6 2 .9 2.3-1.3 2.8 3-1.4 2.3.7 2.1 2 .5v3.3l-2.7.6-1.1 1.8.9 2.2-3.2 2-2-1.7-2.1.4L12 23H9l-.6-2.7-2-.9-2.3 1.2-2.4-3 1.5-2.1-.6-2.1L1 13V10l2.5-.6 1-2-1-2.1 3-2 2.1 1.4L10 4z M16 12a4 4 0 1 1-8 0 4 4 0 1 1 8 0');
  function render(next) {
    version = next;
    update.style.display = version ? 'grid' : 'none';
    update.title = version ? `发现新版本 v${version}，点击更新` : '检查更新';
    update.setAttribute('aria-label',update.title);
  }
  Object.defineProperty(window,'__dshDesktopVersion',{value:render});
  render(version);
  function mount() {
    const corner = document.querySelector('[data-conversation-header-corner]');
    if (corner && controls.parentNode !== corner) corner.append(controls);
  }
  document.addEventListener('DOMContentLoaded', () => {
    mount();
    new MutationObserver(() => { if (!controls.isConnected) mount(); })
      .observe(document.body, {childList:true,subtree:true});
  }, {once:true});
})();
