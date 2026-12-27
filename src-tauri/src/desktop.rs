use crate::activity::Activity;
use crate::model::*;
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Mutex,
    },
    time::Duration,
};
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    webview::NewWindowResponse,
    AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use tauri_plugin_window_state::StateFlags;
use uuid::Uuid;

struct Desktop {
    file: PathBuf,
    config: Mutex<Config>,
    message: Mutex<String>,
    attempt: AtomicUsize,
    active: Mutex<Option<(Server, String)>>,
    activity: Mutex<Option<Activity>>,
    // Becomes true after the gateway has exposed a usable session snapshot.
    // Account login can legitimately return 401 while the user is still on
    // the login page, so it must not be treated as an expired session yet.
    authenticated: std::sync::atomic::AtomicBool,
    last_alert: Mutex<Option<std::time::Instant>>,
}
impl Desktop {
    fn say(&self, text: impl Into<String>) {
        *self.message.lock().unwrap() = text.into()
    }
    fn change(&self, f: impl FnOnce(&mut Config) -> Outcome<()>) -> Outcome<Config> {
        let mut guard = self.config.lock().unwrap();
        let mut next = guard.clone();
        f(&mut next)?;
        next.write(&self.file)?;
        *guard = next.clone();
        Ok(next)
    }
}
fn local(w: &WebviewWindow) -> Outcome<()> {
    if w.label() == "settings" {
        Ok(())
    } else {
        Err("仅允许本地设置窗口调用".into())
    }
}
fn show(app: &AppHandle, label: &str) {
    if let Some(w) = app.get_window(label) {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}
fn wake(app: &AppHandle) {
    let active = app.state::<Desktop>().active.lock().unwrap().clone();
    show(
        app,
        active.as_ref().map(|a| a.1.as_str()).unwrap_or("settings"),
    );
}
fn invalidate(app: &AppHandle, config: &Config) {
    let state = app.state::<Desktop>();
    state.attempt.fetch_add(1, Ordering::SeqCst);
    let current = state.active.lock().unwrap().clone();
    if let Some((s, label)) = current {
        if !config.servers.iter().any(|item| item.profile == s.profile) {
            state.active.lock().unwrap().take();
            update_activity(app, None, false);
            if let Some(w) = app.get_window(&label) {
                if let Some(view) = app.get_webview(&label) {
                    let _ = view.clear_all_browsing_data();
                }
                let _ = w.destroy();
            }
            state.say("连接配置已变更，请重新连接");
        }
    }
}
#[tauri::command]
fn list(window: WebviewWindow) -> Outcome<Config> {
    local(&window)?;
    Ok(window.state::<Desktop>().config.lock().unwrap().clone())
}
#[tauri::command]
fn status(window: WebviewWindow) -> Outcome<String> {
    local(&window)?;
    let state = window.state::<Desktop>();
    let mut text = state.message.lock().unwrap().clone();
    if let Some(activity) = *state.activity.lock().unwrap() {
        text.push_str(&format!(" · {}", activity.summary()));
    } else if state.active.lock().unwrap().is_some() {
        text.push_str(" · 等待会话状态");
    }
    Ok(text)
}
#[tauri::command]
async fn save(window: WebviewWindow, input: Input) -> Outcome<Config> {
    local(&window)?;
    let cfg = window.state::<Desktop>().change(|c| c.save(input))?;
    invalidate(window.app_handle(), &cfg);
    Ok(cfg)
}
#[tauri::command]
async fn remove(window: WebviewWindow, id: String) -> Outcome<()> {
    local(&window)?;
    let cfg = window.state::<Desktop>().change(|c| c.remove(&id))?;
    invalidate(window.app_handle(), &cfg);
    Ok(())
}
#[tauri::command]
fn preferences(
    window: WebviewWindow,
    tray: bool,
    startup: bool,
    notifications: bool,
) -> Outcome<()> {
    local(&window)?;
    let launcher = window.autolaunch();
    let previous = launcher.is_enabled().map_err(|_| "无法读取启动项")?;
    let apply = |enabled| {
        if enabled {
            launcher.enable()
        } else {
            launcher.disable()
        }
    };
    if previous != startup {
        apply(startup).map_err(|_| "无法更新启动项")?;
    }
    if let Err(e) = window.state::<Desktop>().change(|c| {
        c.tray = tray;
        c.notifications = notifications;
        c.startup = startup;
        Ok(())
    }) {
        if previous != startup {
            let _ = apply(previous);
        }
        return Err(e);
    }
    Ok(())
}

const APP_ID: &str = "com.liuxingar.dshdesktop";
fn toast(app: &AppHandle, body: &'static str) -> Outcome<()> {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(format!(r"Software\Classes\AppUserModelId\{APP_ID}"))
        .map_err(|_| "无法注册 Windows 通知标识")?;
    key.set_value("DisplayName", &"DSH Desktop")
        .map_err(|_| "无法注册通知名称")?;
    let a = app.clone();
    tauri_winrt_notification::Toast::new(APP_ID)
        .title("DSH Desktop")
        .text1(body)
        .on_activated(move |_| {
            wake(&a);
            Ok(())
        })
        .show()
        .map_err(|_| "无法发送通知，请检查 Windows 通知设置".into())
}
#[tauri::command]
fn test_notification(window: WebviewWindow) -> Outcome<()> {
    local(&window)?;
    toast(window.app_handle(), "桌面提醒测试。点击此通知可唤醒窗口。")
}
#[tauri::command]
async fn check_update(window: WebviewWindow) -> Outcome<String> {
    local(&window)?;
    crate::updater::check(window.app_handle().clone(), false).await
}
#[tauri::command]
fn open_releases(window: WebviewWindow) -> Outcome<()> {
    local(&window)?;
    let explorer = std::env::var_os("WINDIR").ok_or("找不到 Windows 目录")?;
    std::process::Command::new(PathBuf::from(explorer).join("explorer.exe"))
        .arg("https://github.com/liuxingar/dsh-desktop/releases")
        .spawn()
        .map_err(|_| "无法打开发布页")?;
    Ok(())
}
fn update_activity(app: &AppHandle, next: Option<Activity>, background: bool) {
    let state = app.state::<Desktop>();
    let old = {
        let mut last = state.activity.lock().unwrap();
        if *last == next {
            return;
        }
        std::mem::replace(&mut *last, next)
    };
    if let Some(tray) = app.tray_by_id("main") {
        let summary = next
            .map(|a| format!("DSH Desktop · {}", a.summary()))
            .unwrap_or_else(|| "DSH Desktop".into());
        let _ = tray.set_tooltip(Some(summary));
        if let Some(icon) = app.default_window_icon() {
            let mut bytes = icon.rgba().to_vec();
            let w = icon.width();
            let h = icon.height();
            if let Some(item) = next.filter(|x| x.unread > 0 || x.pending > 0) {
                let color = if item.pending > 0 {
                    [255, 155, 20, 255]
                } else {
                    [240, 45, 73, 255]
                };
                for y in 0..h {
                    for x in 0..w {
                        let dx = x as i64 - (w * 4 / 5) as i64;
                        let dy = y as i64 - (h / 5) as i64;
                        if dx * dx + dy * dy <= (w as i64 / 5).pow(2) {
                            let i = ((y * w + x) * 4) as usize;
                            bytes[i..i + 4].copy_from_slice(&color);
                        }
                    }
                }
            }
            let _ = tray.set_icon(Some(tauri::image::Image::new_owned(bytes, w, h)));
        }
    }
    if background && state.config.lock().unwrap().notifications {
        if let Some(body) = next.and_then(|n| n.alert(old)) {
            let mut last = state.last_alert.lock().unwrap();
            if last.is_some_and(|t| t.elapsed() < Duration::from_secs(5)) {
                return;
            }
            *last = Some(std::time::Instant::now());
            drop(last);
            if let Err(e) = toast(app, body) {
                state.say(e)
            }
        }
    }
}
fn expire_session(app: &AppHandle, label: &str) {
    let state = app.state::<Desktop>();
    let is_current = state
        .active
        .lock()
        .unwrap()
        .as_ref()
        .is_some_and(|(_, current)| current == label);
    if !is_current {
        return;
    }
    state.active.lock().unwrap().take();
    state.authenticated.store(false, Ordering::SeqCst);
    update_activity(app, None, false);
    if let Some(w) = app.get_window(label) {
        let _ = w.destroy();
    }
    state.say("登录已过期，请重新登录");
    show(app, "settings");
}
fn monitor(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(3)).await;
            let active = app.state::<Desktop>().active.lock().unwrap().clone();
            let Some((s, label)) = active else { continue };
            let Some(w) = app.get_webview(&label) else {
                continue;
            };
            let Ok(root) = endpoint(&s.url) else { continue };
            let script = format!(
                "JSON.stringify({{expired: location.origin !== {:?} || window.__dshDesktopAuth?.() === true, activity: location.origin === {:?} ? window.__dshDesktopActivity?.() ?? null : null}})",
                root.origin().ascii_serialization(),
                root.origin().ascii_serialization()
            );
            let a = app.clone();
            let current_label = label.clone();
            let _ = w.eval_with_callback(script, move |data| {
                let state = a.state::<Desktop>();
                if !state.active.lock().unwrap().as_ref().is_some_and(|(_, l)| l == &current_label) {
                    return;
                }
                let payload = if data.len() < 2048 {
                    serde_json::from_str::<serde_json::Value>(&data).ok()
                } else {
                    None
                };
                let expired = payload
                    .as_ref()
                    .and_then(|value| value.get("expired"))
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false);
                if expired && state.authenticated.load(Ordering::SeqCst) {
                    expire_session(&a, &current_label);
                    return;
                }
                let next = payload
                    .and_then(|value| value.get("activity").cloned())
                    .and_then(|value| serde_json::from_value::<Activity>(value).ok());
                if next.is_some() {
                    state.authenticated.store(true, Ordering::SeqCst);
                }
                let background = a.get_window(&current_label).is_some_and(|w| {
                    !w.is_visible().unwrap_or(true) || !w.is_focused().unwrap_or(true)
                });
                update_activity(&a, next, background);
            });
        }
    });
}

// A probe has no WebView cookies. Never follow redirects with credentials or expose request errors containing URLs.
async fn request(url: url::Url) -> Outcome<reqwest::Response> {
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(8))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| "网络初始化失败")?;
    let r = client
        .get(url)
        .header(reqwest::header::ACCEPT, "text/html,application/xhtml+xml")
        .send()
        .await
        .map_err(|e| {
            if e.is_timeout() {
                "连接超时"
            } else {
                "无法连接，请检查网络、地址和 TLS 证书"
            }
        })?;
    Ok(r)
}
async fn discover(url: &str) -> Outcome<String> {
    let root = endpoint(url)?;
    let r = request(root.clone()).await?;
    login_origin(
        &root,
        r.status().as_u16(),
        r.headers()
            .get(reqwest::header::LOCATION)
            .and_then(|v| v.to_str().ok()),
    )
}
#[tauri::command]
async fn account_site(window: WebviewWindow, url: String) -> Outcome<String> {
    local(&window)?;
    discover(&url).await
}
async fn check(url: &str, token: &str) -> Outcome<String> {
    let r = request(launch(endpoint(url)?, token)).await?;
    match r.status().as_u16() {
        303 if !token.is_empty() && r.headers().contains_key("set-cookie") => {
            Ok("网关已签发会话，请点击连接完成登录".into())
        }
        401 if token.is_empty() => Ok("网关可达，需要启动令牌或已保存的会话".into()),
        401 => Err("认证失败，请检查启动令牌".into()),
        403 => Err("访问被拒绝，请检查代理和 trusted-host".into()),
        200..=299 if token.is_empty() => Ok("HTTPS 可达，尚未验证会话或 WebSocket".into()),
        200..=399 => Err("未收到预期的 DSH 登录响应，请检查网关根路径".into()),
        code => Err(format!("网关返回 HTTP {code}")),
    }
}
#[tauri::command]
async fn probe(window: WebviewWindow, url: String, token: String) -> Outcome<String> {
    local(&window)?;
    check(&url, &token).await
}

fn request_browser(url: url::Url) {
    use std::sync::atomic::AtomicBool;
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::*};
    // WebView2 can also receive scripted popups. Never launch them silently.
    static PROMPT: AtomicBool = AtomicBool::new(false);
    if !external_link(&url) || PROMPT.swap(true, Ordering::AcqRel) {
        return;
    }
    tauri::async_runtime::spawn_blocking(move || {
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<_>>();
        let title = wide("DSH Desktop · 外部链接");
        let prompt = wide(&format!("使用系统默认浏览器打开以下链接？\n\n{url}"));
        let target = wide(url.as_str());
        let null = std::ptr::null();
        let hwnd = std::ptr::null_mut();
        // NUL-terminated buffers live through the calls. Pass the URL as a
        // separate shell target, never as command-line text or arguments.
        unsafe {
            if MessageBoxW(
                hwnd,
                prompt.as_ptr(),
                title.as_ptr(),
                MB_YESNO | MB_DEFBUTTON2 | MB_SETFOREGROUND,
            ) == IDYES
                && ShellExecuteW(
                    hwnd,
                    windows_sys::core::w!("open"),
                    target.as_ptr(),
                    null,
                    null,
                    SW_SHOWNORMAL,
                ) as isize
                    <= 32
            {
                MessageBoxW(
                    hwnd,
                    wide("无法打开链接，请检查 Windows 默认浏览器设置。").as_ptr(),
                    title.as_ptr(),
                    MB_ICONERROR,
                );
            }
        }
        PROMPT.store(false, Ordering::Release);
    });
}

pub fn update_proxy(app: &AppHandle) -> UpdateProxy {
    app.state::<Desktop>()
        .config
        .lock()
        .unwrap()
        .update_proxy
        .clone()
}

#[tauri::command]
fn save_update_proxy(window: WebviewWindow, proxy: UpdateProxy) -> Outcome<String> {
    local(&window)?;
    proxy.validate()?;
    window.state::<Desktop>().change(|c| {
        c.update_proxy = proxy;
        Ok(())
    })?;
    Ok("更新代理已保存，下次检查更新时生效。".into())
}

#[tauri::command]
async fn test_update_proxy(window: WebviewWindow, proxy: UpdateProxy) -> Outcome<String> {
    local(&window)?;
    crate::updater::test_proxy(proxy).await
}

#[tauri::command]
fn titlebar_action(
    webview: tauri::Webview,
    name: String,
) -> Outcome<Option<(String, Option<String>, bool)>> {
    let w = webview.window();
    if !w.label().starts_with("remote-") || webview.label() != format!("bar-{}", w.label()) {
        return Err("仅允许本地标题栏操作".into());
    }
    match name.as_str() {
        "init" => {
            return Ok(Some((
                w.title().unwrap_or_default(),
                crate::updater::available(),
                w.is_maximized().unwrap_or(false),
            )))
        }
        "settings" => {
            show(w.app_handle(), "settings");
            return Ok(None);
        }
        "update" => {
            crate::updater::manual(w.app_handle().clone());
            return Ok(None);
        }
        "drag" => w.start_dragging(),
        "minimize" => w.minimize(),
        "maximize" if w.is_maximized().unwrap_or(false) => w.unmaximize(),
        "maximize" => w.maximize(),
        "close" => w.close(),
        _ => return Err("未知窗口操作".into()),
    }
    .map_err(|_| "窗口操作失败")?;
    Ok(None)
}

fn layout(w: &tauri::Window) -> tauri::Result<(tauri::Rect, tauri::Rect)> {
    let size = w.inner_size()?;
    let height = (36.0 * w.scale_factor()?).round() as u32;
    let rect = |y: u32, h: u32| tauri::Rect {
        position: tauri::PhysicalPosition::new(0, y as i32).into(),
        size: tauri::PhysicalSize::new(size.width.max(1), h.max(1)).into(),
    };
    Ok((
        rect(0, height),
        rect(height, size.height.saturating_sub(height)),
    ))
}

fn attach_views(
    w: &tauri::Window,
    web: tauri::webview::WebviewBuilder<tauri::Wry>,
) -> tauri::Result<()> {
    let (top, body) = layout(w)?;
    let bar = tauri::webview::WebviewBuilder::new(
        format!("bar-{}", w.label()),
        WebviewUrl::App("titlebar.html".into()),
    )
    .focused(false)
    .disable_drag_drop_handler()
    .on_navigation(|u| {
        u.host_str() == Some("tauri.localhost")
            && matches!(u.scheme(), "https" | "http")
            && u.path() == "/titlebar.html"
    })
    .on_new_window(|_, _| NewWindowResponse::Deny);
    w.add_child(bar, top.position, top.size)?;
    w.add_child(web, body.position, body.size)?;
    resize_views(w);
    Ok(())
}

fn resize_views(w: &tauri::Window) {
    let Ok((top, body)) = layout(w) else { return };
    if let Some(bar) = w.get_webview(&format!("bar-{}", w.label())) {
        let _ = bar.set_bounds(top);
        let _ = bar.eval(format!(
            "window.__dshMaximized?.({})",
            w.is_maximized().unwrap_or(false)
        ));
    }
    if let Some(view) = w.get_webview(w.label()) {
        let _ = view.set_bounds(body);
    }
}

pub fn refresh_badges(app: &AppHandle) {
    let version = serde_json::to_string(&crate::updater::available()).unwrap();
    for window in app
        .webviews()
        .values()
        .filter(|w| w.label() == "settings" || w.label().starts_with("bar-remote-"))
    {
        let _ = window.eval(format!("window.__dshDesktopVersion?.({version})"));
    }
}

fn open(app: &AppHandle, s: Server, token: &str) -> Outcome<()> {
    let state = app.state::<Desktop>();
    let root = endpoint(&s.url)?;
    let label = format!("remote-{}", Uuid::new_v4());
    let path = app
        .path()
        .app_local_data_dir()
        .map_err(|_| "无法定位用户目录")?
        .join("profiles")
        .join(&s.profile);
    let url = launch(root.clone(), token);
    let auth = s.auth.clone();
    let observer = include_str!("activity.js").replace(
        "__GATEWAY__",
        &format!("{:?}", root.origin().ascii_serialization()),
    );
    let web = tauri::webview::WebviewBuilder::new(&label, WebviewUrl::External(url))
        .initialization_script(observer)
        .data_directory(path)
        .incognito(!s.remember)
        .disable_drag_drop_handler()
        .on_navigation(move |u| auth.allows(&root, u))
        .on_new_window(|url, _| {
            request_browser(url);
            NewWindowResponse::Deny
        });
    let remote = tauri::window::WindowBuilder::new(app, &label)
        .title(format!("{} · DSH Desktop", s.name))
        .decorations(false)
        .visible(false)
        .inner_size(1240., 820.)
        .min_inner_size(640., 480.)
        .build()
        .map_err(|_| "无法创建网关窗口")?;
    if attach_views(&remote, web).is_err() {
        let _ = remote.destroy();
        return Err("无法打开远程窗口，请检查 WebView2 Runtime".into());
    }
    let _ = remote.show();
    let old = state.active.lock().unwrap().replace((s.clone(), label));
    state.authenticated.store(false, Ordering::SeqCst);
    update_activity(app, None, false);
    if let Some((_, old)) = old {
        if let Some(w) = app.get_window(&old) {
            let _ = w.destroy();
        }
    }
    if let Some(w) = app.get_webview_window("settings") {
        let _ = w.hide();
    }
    let _ = remote.set_focus();
    state.say(format!("已打开 · {}", s.name));
    Ok(())
}
async fn start(app: AppHandle, id: String, token: String) -> Outcome<()> {
    let state = app.state::<Desktop>();
    let s = state.config.lock().unwrap().get(&id)?;
    s.auth.check_token(&token)?;
    let attempt = state.attempt.fetch_add(1, Ordering::SeqCst) + 1;
    state.say("正在连接…");
    // Retry transport failures before opening a window. Once open, DSH handles its own WebSocket reconnects.
    for delay in [0, 2, 5, 10] {
        tokio::time::sleep(Duration::from_secs(delay)).await;
        if state.attempt.load(Ordering::SeqCst) != attempt {
            return Ok(());
        }
        let response = match &s.auth {
            Auth::Token => check(&s.url, "").await,
            Auth::Account { origin } => discover(&s.url).await.and_then(|site| {
                if site == *origin || site == endpoint(&s.url)?.origin().ascii_serialization() {
                    Ok(site)
                } else {
                    Err("登录站点与已保存的地址不同，请测试连接并核对新地址".into())
                }
            }),
        };
        if state.attempt.load(Ordering::SeqCst) != attempt {
            return Ok(());
        }
        match response {
            Ok(_) => return open(&app, s, &token),
            Err(e)
                if delay < 10
                    && (e.starts_with("无法连接")
                        || e == "连接超时"
                        || e.starts_with("网关返回 HTTP 5")) =>
            {
                state.say(format!("{e}，准备重试…"))
            }
            Err(e) => {
                state.say(format!("连接失败：{e}"));
                return Err(e);
            }
        }
    }
    Err("连接失败".into())
}
#[tauri::command]
async fn connect(window: WebviewWindow, id: String, token: String) -> Outcome<()> {
    local(&window)?;
    start(window.app_handle().clone(), id, token).await
}

fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let file = app.path().app_config_dir()?.join("config.json");
    let mut config = Config::load(&file)?;
    config.startup = app.autolaunch().is_enabled().unwrap_or(false);
    let auto = config.auto.clone();
    app.manage(Desktop {
        file,
        config: Mutex::new(config),
        message: Mutex::new(String::new()),
        attempt: AtomicUsize::new(0),
        active: Mutex::new(None),
        activity: Mutex::new(None),
        authenticated: std::sync::atomic::AtomicBool::new(false),
        last_alert: Mutex::new(None),
    });
    WebviewWindowBuilder::new(app, "settings", WebviewUrl::App("index.html".into()))
        .title("DSH Desktop · 连接管理")
        .inner_size(980., 700.)
        .min_inner_size(740., 560.)
        .on_navigation(|u| {
            u.host_str() == Some("tauri.localhost") && matches!(u.scheme(), "http" | "https")
        })
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .build()?;
    let open = MenuItem::with_id(app, "open", "显示窗口", true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "网关设置", true, None::<&str>)?;
    let update = MenuItem::with_id(app, "update", "检查更新", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;
    TrayIconBuilder::with_id("main")
        .icon(app.default_window_icon().unwrap().clone())
        .tooltip("DSH Desktop")
        .menu(&Menu::with_items(app, &[&open, &settings, &update, &quit])?)
        .show_menu_on_left_click(false)
        .on_menu_event(|a, e| match e.id.as_ref() {
            "open" => wake(a),
            "settings" => show(a, "settings"),
            "update" => crate::updater::manual(a.clone()),
            "quit" => a.exit(0),
            _ => (),
        })
        .on_tray_icon_event(|tray, e| {
            if matches!(
                e,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            ) {
                wake(tray.app_handle())
            }
        })
        .build(app)?;
    monitor(app.handle().clone());
    crate::updater::schedule(app.handle().clone());
    if app
        .global_shortcut()
        .on_shortcut("Ctrl+Alt+D", |a, _, e| {
            if e.state() == ShortcutState::Pressed {
                wake(a)
            }
        })
        .is_err()
    {
        app.state::<Desktop>().say("快捷键注册失败，可通过托盘唤醒");
    }
    if let Some(id) = auto {
        let a = app.handle().clone();
        tauri::async_runtime::spawn(async move {
            if let Err(e) = start(a.clone(), id, String::new()).await {
                a.state::<Desktop>().say(format!("自动连接失败：{e}"));
                show(&a, "settings");
            }
        });
    }
    Ok(())
}
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|a, _, _| wake(a)))
        .plugin(tauri_plugin_autostart::Builder::new().build())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED)
                .map_label(|l| {
                    if l.starts_with("remote-") {
                        "remote"
                    } else {
                        l
                    }
                })
                .build(),
        )
        .setup(setup)
        .on_window_event(|w, e| {
            if w.label().starts_with("remote-")
                && matches!(
                    e,
                    WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. }
                )
            {
                resize_views(w);
            }
            if let WindowEvent::CloseRequested { api, .. } = e {
                api.prevent_close();
                let st = w.state::<Desktop>();
                let tray = st.config.lock().unwrap().tray;
                if tray || (w.label() == "settings" && st.active.lock().unwrap().is_some()) {
                    let _ = w.hide();
                } else {
                    w.app_handle().exit(0)
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            list,
            save,
            remove,
            preferences,
            test_notification,
            check_update,
            save_update_proxy,
            test_update_proxy,
            titlebar_action,
            open_releases,
            account_site,
            probe,
            connect,
            status
        ])
        .run(tauri::generate_context!())
        .expect("DSH Desktop 启动失败");
}
