// Runs only in the top-level gateway document, never on a separate login origin.
(() => {
  if (window !== window.top) return;
  // The desktop monitor uses this small, side-effect-free signal to detect a
  // redirect back to a login page after a session was already established.
  Object.defineProperty(window, '__dshDesktopAuth', {value: () => {
    if (location.origin === __GATEWAY__ && '__ModuleLoader__' in window) return false;
    const doc = typeof document === 'undefined' ? null : document;
    const text = doc?.body?.innerText?.toLowerCase?.() || '';
    return !!doc?.querySelector('input[type="password"], form[action*="login" i]')
      || /sign in|log in|登录|重新登录|认证/.test(text);
  }});
  if (location.origin !== __GATEWAY__ || '__ModuleLoader__' in window) return;
  // The workspace plugin is loaded with all three stores available.
  const moduleId = '@deepseek-ai/dsh-client-ui-workspace';
  let read = () => null;
  Object.defineProperty(window, '__dshDesktopActivity', {value: () => read()});

  function observe(ctx) {
    const service = ctx.get('uiSession:sessionStatus');
    const sessions = ctx.get('sessions').list;
    const workspaces = ctx.get('workspaces').list;
    let previous = null, snapshot = null;
    const events = {done:0, failed:0, waiting:0};
    function update() {
      try {
        const list = sessions.getSnapshot();
        const registry = workspaces.getSnapshot();
        if (!service.readingReady.getSnapshot() || list.phase !== 'ready' || registry.phase !== 'ready') {
          previous = snapshot = null;
          return;
        }
        const archived = new Set(registry.archivedSessionIds);
        const current = service.getSnapshot();
        let unread = 0, pending = 0, running = 0;
        // Use the full sidebar catalog, not rendered rows or retained reading records.
        for (const id of list.ids) {
          const row = list.byId[id];
          if (!row || archived.has(id) || row.blank || row.origin === 'subagent' || row.origin === 'side') continue;
          const item = current.get(id);
          if (!item) continue;
          if (item.running) running++;
          if (item.completionUnread) unread++;
          if (item.pendingInteraction) pending++;
          const before = previous?.get(id);
          if (previous && item.pendingInteraction && before?.pendingInteraction !== item.pendingInteraction) events.waiting++;
          if (previous && item.completionUnread && !item.running && (!before?.completionUnread || before.running)) {
            if (item.completionFailed) events.failed++; else events.done++;
          }
        }
        // Track hidden states too so restoring a session doesn't replay old alerts.
        previous = new Map(current);
        // Only numeric totals cross the WebView boundary; no identifiers or message text.
        snapshot = {unread, pending, running, ...events};
      } catch { snapshot = previous = null; }
    }
    for (const store of [service, service.readingReady, sessions, workspaces]) {
      const unsubscribe = store.subscribe(update);
      if (typeof unsubscribe === 'function') ctx.on?.('dispose', unsubscribe);
    }
    update();
    read = () => snapshot;
  }

  // DSH 0.4 registers bundles through a queue, then assigns the live load function.
  // Preserve the original loader and service implementation, observing just this module.
  function wrap(load) {
    return function(registration, ...rest) {
      if (registration?.id === moduleId && typeof registration.factory === 'function') {
        const factory = registration.factory;
        registration = {...registration, factory(...args) {
          const api = factory.apply(this, args);
          const apply = api?.apply;
          if (typeof apply === 'function') {
            try {
              api.apply = function(ctx, ...args) {
                const result = apply.call(this, ctx, ...args);
                try { observe(ctx); } catch {}
                return result;
              };
            } catch {}
          }
          return api;
        }};
      }
      return load.call(this, registration, ...rest);
    };
  }
  Object.defineProperty(window,'__ModuleLoader__', {configurable:true, set(loader) {
    Object.defineProperty(window,'__ModuleLoader__',{value:loader, writable:true, configurable:true, enumerable:true});
    try {
      let load = wrap(loader.load);
      Object.defineProperty(loader,'load',{enumerable:true, configurable:true,
        get:()=>load, set:fn=>{load=wrap(fn);} });
    } catch {}
  }});
})();
