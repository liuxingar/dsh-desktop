// Runs only in the top-level gateway document, never on a separate login origin.
(() => {
  if (window !== window.top || location.origin !== __GATEWAY__ || '__ModuleLoader__' in window) return;
  const moduleId = '@deepseek-ai/dsh-client-ui-session-status';
  let read = () => null;
  Object.defineProperty(window, '__dshDesktopActivity', {value: () => read()});

  function observe(service) {
    if (!service?.subscribe || !service?.getSnapshot) return;
    let previous = null, snapshot = null;
    const events = {done:0, failed:0, waiting:0};
    function update() {
      try {
        if (!service.readingReady.getSnapshot()) {
          previous = snapshot = null;
          return;
        }
        const current = new Map();
        let unread = 0, pending = 0, running = 0;
        for (const [id, item] of service.getSnapshot()) {
          if (item.running) running++;
          if (item.completionUnread) unread++;
          if (item.pendingInteraction) pending++;
          const before = previous?.get(id);
          if (previous && item.pendingInteraction && before?.pendingInteraction !== item.pendingInteraction) events.waiting++;
          if (previous && item.completionUnread && !item.running && (!before?.completionUnread || before.running)) {
            if (item.completionFailed) events.failed++; else events.done++;
          }
          current.set(id, item);
        }
        previous = current;
        // Only numeric totals cross the WebView boundary; no identifiers or message text.
        snapshot = {unread, pending, running, ...events};
      } catch { snapshot = previous = null; }
    }
    service.subscribe(update);
    service.readingReady.subscribe(update);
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
                try { observe(ctx.get?.('uiSession:sessionStatus', false) ?? ctx.uiSession.sessionStatus); } catch {}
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
