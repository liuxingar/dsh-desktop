#![cfg_attr(not(windows), allow(dead_code))]
use ed25519_dalek::{pkcs8::DecodePublicKey, Signature, VerifyingKey};
use semver::Version;

fn stable(tag: &str) -> Result<Version, String> {
    let v =
        Version::parse(tag.strip_prefix('v').ok_or("版本标签无效")?).map_err(|_| "版本格式无效")?;
    if !v.pre.is_empty() || !v.build.is_empty() {
        return Err("不是稳定版本".into());
    }
    Ok(v)
}

fn newer(tag: &str) -> Result<Option<Version>, String> {
    let v = stable(tag)?;
    Ok((v > Version::parse(env!("CARGO_PKG_VERSION")).unwrap()).then_some(v))
}

fn verify(key: &VerifyingKey, name: &str, bytes: &[u8], sig: &[u8]) -> Result<(), String> {
    let signature = Signature::from_slice(sig).map_err(|_| "签名格式错误")?;
    let message = [name.as_bytes(), b"\n", bytes].concat();
    key.verify_strict(&message, &signature)
        .map_err(|_| "更新签名不匹配，已停止安装".into())
}

fn public_key() -> Result<VerifyingKey, String> {
    VerifyingKey::from_public_key_pem(include_str!("../update-public.pem"))
        .map_err(|_| "更新公钥无效".into())
}

#[cfg(windows)]
pub use windows::{available, check, manual, schedule, test_proxy};

#[cfg(windows)]
mod windows {
    use super::*;
    use crate::model::UpdateProxy;
    use reqwest::Client;
    use std::{sync::Mutex, time::Duration};
    use tauri::AppHandle;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, IDYES, MB_DEFBUTTON2, MB_ICONERROR, MB_SETFOREGROUND, MB_YESNO,
    };

    const REPO: &str = "liuxingar/dsh-desktop";
    static ACTIVE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    static AVAILABLE: Mutex<Option<Version>> = Mutex::new(None);

    pub fn available() -> Option<String> {
        AVAILABLE.lock().unwrap().as_ref().map(ToString::to_string)
    }

    pub fn manual(app: AppHandle) {
        tauri::async_runtime::spawn(async move {
            match check(app, false).await {
                Ok(message) if message.starts_with("当前") => {
                    let _ = dialog(message, 0).await;
                }
                Err(error) => {
                    let _ = dialog(error, MB_ICONERROR).await;
                }
                _ => (),
            }
        });
    }

    async fn dialog(text: String, flags: u32) -> Result<bool, String> {
        tauri::async_runtime::spawn_blocking(move || {
            let message: Vec<u16> = text.encode_utf16().chain([0]).collect();
            let title: Vec<u16> = "DSH Desktop · 软件更新\0".encode_utf16().collect();
            // Both buffers remain NUL-terminated and alive until MessageBoxW returns.
            unsafe {
                MessageBoxW(
                    std::ptr::null_mut(),
                    message.as_ptr(),
                    title.as_ptr(),
                    flags | MB_SETFOREGROUND,
                ) == IDYES
            }
        })
        .await
        .map_err(|_| "无法显示更新提示".into())
    }

    fn client(proxy: &UpdateProxy) -> Result<Client, String> {
        proxy.validate()?;
        let builder = Client::builder();
        let builder = match proxy.mode.as_str() {
            "system" => builder,
            "direct" => builder.no_proxy(),
            "http" | "socks5" => {
                let scheme = if proxy.mode == "http" {
                    "http"
                } else {
                    "socks5h"
                };
                let address = format!("{scheme}://{}", proxy.authority()?);
                builder
                    .no_proxy()
                    .proxy(reqwest::Proxy::all(address).map_err(|_| "更新代理地址无效")?)
            }
            _ => return Err("未知的更新代理模式".into()),
        };
        builder
            .https_only(true)
            .user_agent("DSH-Desktop")
            .connect_timeout(Duration::from_secs(15))
            .redirect(reqwest::redirect::Policy::custom(|a| {
                if a.previous().len() < 5
                    && a.url().scheme() == "https"
                    && matches!(
                        a.url().host_str(),
                        Some(
                            "github.com"
                                | "release-assets.githubusercontent.com"
                                | "objects.githubusercontent.com"
                        )
                    )
                {
                    a.follow()
                } else {
                    a.stop()
                }
            }))
            .build()
            .map_err(|_| "无法初始化更新检查".into())
    }

    async fn fetch(
        client: &Client,
        stage: &str,
        url: String,
        limit: usize,
    ) -> Result<Vec<u8>, String> {
        let mut response = client
            .get(url)
            .timeout(Duration::from_secs(if limit > 1024 * 1024 {
                180
            } else {
                25
            }))
            .send()
            .await
            .map_err(|e| {
                // Never include a redirect URL or proxy credentials in the UI.
                let reason = if e.is_timeout() {
                    "请求超时"
                } else if e.is_connect() {
                    "连接失败，请检查网络和更新代理"
                } else {
                    "请求失败，请检查更新代理"
                };
                format!("{stage}：{reason}")
            })?;
        if response.status().as_u16() != 200 {
            return Err(format!("{stage}失败：HTTP {}", response.status()));
        }
        let mut data = Vec::new();
        while let Some(part) = response
            .chunk()
            .await
            .map_err(|_| format!("{stage}：传输中断"))?
        {
            if data.len() + part.len() > limit {
                return Err(format!("{stage}：文件过大"));
            }
            data.extend_from_slice(&part);
        }
        Ok(data)
    }

    async fn latest_tag(client: &Client) -> Result<String, String> {
        #[derive(serde::Deserialize)]
        struct Release {
            tag_name: String,
            draft: bool,
            prerelease: bool,
        }
        let data = fetch(
            client,
            "查询 GitHub API",
            format!("https://api.github.com/repos/{REPO}/releases/latest"),
            512 * 1024,
        )
        .await?;
        let info: Release = serde_json::from_slice(&data).map_err(|_| "版本信息无效")?;
        if info.draft || info.prerelease {
            return Err("未找到稳定版".into());
        }
        Ok(info.tag_name)
    }

    fn installer_url(v: &Version) -> (String, String) {
        let name = format!("DSH-Desktop-{v}-x64-Setup.exe");
        let url = format!("https://github.com/{REPO}/releases/download/v{v}/{name}");
        (name, url)
    }

    async fn signature(client: &Client, url: &str) -> Result<Vec<u8>, String> {
        let sig = fetch(client, "下载签名文件", format!("{url}.sig"), 64).await?;
        if sig.len() != 64 {
            return Err("下载签名文件：长度无效".into());
        }
        Ok(sig)
    }

    pub async fn test_proxy(proxy: UpdateProxy) -> Result<String, String> {
        let client = client(&proxy)?;
        let version = stable(&latest_tag(&client).await?)?;
        let (_, url) = installer_url(&version);
        signature(&client, &url).await?;
        Ok(format!("GitHub API 和 v{version} 签名文件下载测试通过"))
    }

    pub async fn check(app: AppHandle, automatic: bool) -> Result<String, String> {
        let _guard = ACTIVE.try_lock().map_err(|_| "更新检查或安装正在进行")?;
        let client = client(&crate::desktop::update_proxy(&app))?;
        let latest = newer(&latest_tag(&client).await?)?;
        *AVAILABLE.lock().unwrap() = latest.clone();
        crate::desktop::refresh_badges(&app);
        let Some(v) = latest else {
            return Ok("当前已是最新版本。".into());
        };
        if automatic {
            return Ok(String::new());
        }
        if !dialog(format!("发现新版本 v{v}。现在下载并验证安装包吗？\n\n验证通过后将退出客户端并启动安装向导。请先保存工作。便携版将转为安装版，原便携文件不会被替换。"),MB_YESNO|MB_DEFBUTTON2).await? {
            return Ok("已推迟更新，稍后可手动检查。".into())
        }
        install(&client, &v)
            .await
            .map_err(|e| format!("更新失败：{e}。当前版本未更改。"))?;
        app.exit(0);
        Ok("安装程序已启动".into())
    }

    async fn install(client: &Client, v: &Version) -> Result<(), String> {
        let (name, url) = installer_url(v);
        let sig = signature(client, &url).await?;
        let bytes = fetch(client, "下载安装包", url, 64 * 1024 * 1024).await?;
        verify(&public_key()?, &name, &bytes, &sig)?;
        let dir = tempfile::Builder::new()
            .prefix("dsh-update-")
            .tempdir()
            .map_err(|_| "无法创建临时目录")?;
        let path = dir.path().join(name);
        std::fs::write(&path, bytes).map_err(|_| "无法保存安装包")?;
        std::process::Command::new(path)
            .current_dir(dir.path())
            .spawn()
            .map_err(|_| "无法启动安装程序")?;
        let _ = dir.keep();
        Ok(())
    }

    pub fn schedule(app: AppHandle) {
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_secs(30)).await;
            loop {
                let _ = check(app.clone(), true).await;
                tokio::time::sleep(Duration::from_secs(12 * 3600)).await;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    #[test]
    fn only_newer_stable_tags() {
        assert!(newer("v1.10.0").unwrap().is_some());
        assert!(newer(concat!("v", env!("CARGO_PKG_VERSION")))
            .unwrap()
            .is_none());
        assert!(newer("v1.0.0").unwrap().is_none());
        for tag in [
            "v9.0.0-beta.1",
            "v9.0.0+abc",
            "v../x",
            "https://example.org",
        ] {
            assert!(newer(tag).is_err())
        }
    }
    #[test]
    fn binds_installer_and_version() {
        let signing = SigningKey::from_bytes(&[7; 32]);
        let key = signing.verifying_key();
        let s = signing.sign(b"setup-2.exe\nMZtest").to_bytes();
        assert!(verify(&key, "setup-2.exe", b"MZtest", &s).is_ok());
        assert!(verify(&key, "setup-3.exe", b"MZtest", &s).is_err());
        assert!(verify(&key, "setup-2.exe", b"MZbad", &s).is_err());
        assert!(verify(&public_key().unwrap(), "setup-2.exe", b"MZtest", &s).is_err());
        assert!(verify(&key, "setup-2.exe", b"MZtest", &s[..63]).is_err());
    }
}
