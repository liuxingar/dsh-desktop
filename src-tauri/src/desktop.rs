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
    if let Some(w) = app.get_webview_window(label) {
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
            if let Some(w) = app.get_webview_window(&label) {
                let _ = w.clear_all_browsing_data();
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
    Ok(window.state::<Desktop>().message.lock().unwrap().clone())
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
fn preferences(window: WebviewWindow, tray: bool, startup: bool) -> Outcome<()> {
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

// A probe has no WebView cookies. Never follow redirects with credentials or expose request errors containing URLs.
async fn request(url: url::Url) -> Outcome<reqwest::Response> {
    let client = reqwest::Client::builder()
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
    let remote = WebviewWindowBuilder::new(app, &label, WebviewUrl::External(url))
        .title(format!("{} · DSH Desktop", s.name))
        .inner_size(1240., 820.)
        .min_inner_size(640., 480.)
        .data_directory(path)
        .incognito(!s.remember)
        .disable_drag_drop_handler()
        .on_navigation(move |u| auth.allows(&root, u))
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .build()
        .map_err(|_| "无法打开远程窗口，请检查 WebView2 Runtime")?;
    let old = state.active.lock().unwrap().replace((s.clone(), label));
    if let Some((_, old)) = old {
        if let Some(w) = app.get_webview_window(&old) {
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
    let quit = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;
    TrayIconBuilder::new()
        .icon(app.default_window_icon().unwrap().clone())
        .tooltip("DSH Desktop")
        .menu(&Menu::with_items(app, &[&open, &settings, &quit])?)
        .show_menu_on_left_click(false)
        .on_menu_event(|a, e| match e.id.as_ref() {
            "open" => wake(a),
            "settings" => show(a, "settings"),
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
            account_site,
            probe,
            connect,
            status
        ])
        .run(tauri::generate_context!())
        .expect("DSH Desktop 启动失败");
}
