#![cfg_attr(not(windows), allow(dead_code))]
use serde::{Deserialize, Serialize};
use std::{io::Write, path::Path};
use url::Url;
use uuid::Uuid;

pub type Outcome<T> = Result<T, String>;

pub fn external_link(url: &Url) -> bool {
    matches!(url.scheme(), "https" | "http")
        && url
            .host_str()
            .is_some_and(|host| !matches!(host, "tauri.localhost" | "ipc.localhost"))
        && url.username().is_empty()
        && url.password().is_none()
        && !url.query_pairs().any(|(key, _)| {
            key.eq_ignore_ascii_case("token") || key.eq_ignore_ascii_case("access_token")
        })
}

#[derive(Clone, Default, Serialize, Deserialize, Debug, PartialEq)]
#[serde(tag = "mode", rename_all = "lowercase")]
pub enum Auth {
    #[default]
    Token,
    Account {
        origin: String,
    },
}
impl Auth {
    pub fn validate(&self) -> Outcome<()> {
        if let Self::Account { origin } = self {
            if endpoint(origin)?.origin().ascii_serialization() != *origin {
                return Err("请填写登录站点的 HTTPS 域名和端口，不含路径".into());
            }
        }
        Ok(())
    }
    pub fn allows(&self, root: &Url, target: &Url) -> bool {
        target.scheme() == "https"
            && target.username().is_empty()
            && target.password().is_none()
            && (target.origin() == root.origin()
                || matches!(self,Self::Account{origin} if *origin==target.origin().ascii_serialization()))
    }
    pub fn check_token(&self, token: &str) -> Outcome<()> {
        if !token.is_empty() && !matches!(self, Self::Token) {
            return Err("账号登录不能同时发送 Token".into());
        }
        Ok(())
    }
}

// Only identify the login origin. WebView2 must initiate its own redirect chain with its own cookies.
pub fn login_origin(root: &Url, status: u16, location: Option<&str>) -> Outcome<String> {
    let target = match status {
        200..=299 | 401 => root.clone(),
        301 | 302 | 303 | 307 | 308 => root
            .join(location.ok_or("登录跳转缺少地址")?)
            .map_err(|_| "登录跳转地址无效")?,
        403 => return Err("网关拒绝访问，请核对入口地址和访问规则".into()),
        n => return Err(format!("网关返回 HTTP {n}")),
    };
    if target.scheme() != "https" || !target.username().is_empty() || target.password().is_some() {
        return Err("已阻止不安全的登录跳转".into());
    }
    let origin = target.origin().ascii_serialization();
    endpoint(&origin)?;
    Ok(origin)
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Server {
    #[serde(default)]
    pub auth: Auth,
    pub id: String,
    pub name: String,
    pub url: String,
    pub remember: bool,
    // Never use a user-supplied name or hostname as a directory.
    #[serde(skip_serializing_if = "String::is_empty", default)]
    pub profile: String,
}
#[derive(Deserialize)]
pub struct Input {
    #[serde(default)]
    pub auth: Auth,
    pub id: Option<String>,
    pub name: String,
    pub url: String,
    pub remember: bool,
    pub auto: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct UpdateProxy {
    pub mode: String,
    pub host: String,
    pub port: u16,
}
impl Default for UpdateProxy {
    fn default() -> Self {
        Self {
            mode: "system".into(),
            host: String::new(),
            port: 0,
        }
    }
}
impl UpdateProxy {
    pub fn validate(&self) -> Outcome<()> {
        match self.mode.as_str() {
            "system" | "direct" if self.host.is_empty() => return Ok(()),
            "system" | "direct" => (),
            "http" | "socks5" if self.port == 0 => return Err("代理端口应为 1–65535".into()),
            "http" | "socks5" => (),
            _ => return Err("未知的更新代理模式".into()),
        }
        self.authority().map(|_| ())
    }

    pub fn authority(&self) -> Outcome<String> {
        let host = &self.host;
        if let Ok(ip) = host.parse::<std::net::Ipv6Addr>() {
            return Ok(format!("[{ip}]:{}", self.port));
        }
        if let Some(ip) = host
            .strip_prefix('[')
            .and_then(|s| s.strip_suffix(']'))
            .and_then(|s| s.parse::<std::net::Ipv6Addr>().ok())
        {
            return Ok(format!("[{ip}]:{}", self.port));
        }
        if host.len() > 253
            || host.split('.').any(|label| {
                label.is_empty()
                    || label.len() > 63
                    || label.starts_with('-')
                    || label.ends_with('-')
                    || !label
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            })
            || url::Host::parse(host).is_err()
        {
            return Err("请填写代理主机名或 IP，不含协议、端口、路径或账号".into());
        }
        Ok(format!("{host}:{}", self.port))
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub update_proxy: UpdateProxy,
    pub servers: Vec<Server>,
    pub auto: Option<String>,
    pub tray: bool,
    #[serde(default = "enabled")]
    pub notifications: bool,
    #[serde(skip)]
    pub startup: bool,
}
fn enabled() -> bool {
    true
}
impl Default for Config {
    fn default() -> Self {
        Self {
            servers: vec![],
            update_proxy: UpdateProxy::default(),
            auto: None,
            tray: true,
            notifications: true,
            startup: false,
        }
    }
}

pub fn endpoint(value: &str) -> Outcome<Url> {
    let mut u = Url::parse(value.trim()).map_err(|_| "请输入完整的 HTTPS 网关地址")?;
    if u.scheme() != "https"
        || !u.has_host()
        || !u.username().is_empty()
        || u.password().is_some()
        || u.query().is_some()
        || u.fragment().is_some()
        || matches!(
            u.host_str(),
            Some("tauri.localhost" | "ipc.localhost" | "asset.localhost")
        )
    {
        return Err("仅支持 HTTPS 网关根地址，请勿包含账号、参数或片段".into());
    }
    if !u.path().ends_with('/') {
        u.path_segments_mut().map_err(|_| "无效路径")?.push("");
    }
    Ok(u)
}
pub fn launch(mut url: Url, token: &str) -> Url {
    if !token.trim().is_empty() {
        url.query_pairs_mut().append_pair("token", token.trim());
    }
    url
}
impl Config {
    pub fn load(path: &Path) -> Outcome<Self> {
        let data = match std::fs::read(path) {
            Ok(d) => d,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(_) => return Err("无法读取配置".into()),
        };
        let cfg: Self = serde_json::from_slice(&data).map_err(|_| "配置格式错误，未覆盖原文件")?;
        for s in &cfg.servers {
            s.auth.validate()?;
            if Uuid::parse_str(&s.profile).is_err()
                || Uuid::parse_str(&s.id).is_err()
                || endpoint(&s.url)?.as_str() != s.url
            {
                return Err("配置包含无效连接".into());
            }
        }
        Ok(cfg)
    }
    pub fn write(&self, path: &Path) -> Outcome<()> {
        self.update_proxy.validate()?;
        let dir = path.parent().ok_or("配置目录无效")?;
        let write = || -> std::io::Result<()> {
            std::fs::create_dir_all(dir)?;
            let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
            serde_json::to_writer_pretty(&mut tmp, self)?;
            tmp.flush()?;
            tmp.as_file().sync_all()?;
            tmp.persist(path)?;
            Ok(())
        };
        write().map_err(|_| "保存配置失败，请检查目录权限".into())
    }
    pub fn get(&self, id: &str) -> Outcome<Server> {
        self.servers
            .iter()
            .find(|s| s.id == id)
            .cloned()
            .ok_or_else(|| "网关不存在".into())
    }
    pub fn save(&mut self, i: Input) -> Outcome<()> {
        let name = i.name.trim().to_owned();
        if name.is_empty() || name.chars().count() > 64 || name.chars().any(char::is_control) {
            return Err("连接名称应为 1–64 个字符".into());
        }
        let url = endpoint(&i.url)?.to_string();
        i.auth.validate()?;
        let id = i.id.unwrap_or_else(|| Uuid::new_v4().to_string());
        let profile = match self.get(&id) {
            Ok(s) if s.url == url && s.remember == i.remember && s.auth == i.auth => s.profile,
            _ => Uuid::new_v4().to_string(),
        };
        if Uuid::parse_str(&id).is_err() {
            return Err("连接 ID 无效".into());
        }
        let s = Server {
            auth: i.auth,
            id: id.clone(),
            name,
            url,
            remember: i.remember,
            profile,
        };
        if let Some(old) = self.servers.iter_mut().find(|s| s.id == id) {
            *old = s;
        } else {
            self.servers.push(s);
        }
        if i.auto {
            self.auto = Some(id)
        } else if self.auto.as_ref() == Some(&id) {
            self.auto = None
        }
        Ok(())
    }
    pub fn remove(&mut self, id: &str) -> Outcome<()> {
        self.get(id)?;
        self.servers.retain(|s| s.id != id);
        if self.auto.as_deref() == Some(id) {
            self.auto = None
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn input() -> Input {
        Input {
            auth: Auth::Token,
            id: None,
            name: "NAS".into(),
            url: "https://nas.test:36200/ui".into(),
            remember: true,
            auto: true,
        }
    }
    #[test]
    fn update_proxy_defaults_and_validates() {
        let old: Config = serde_json::from_str(r#"{"servers":[],"tray":true}"#).unwrap();
        assert_eq!(old.update_proxy.mode, "system");
        old.update_proxy.validate().unwrap();
        let mut proxy = UpdateProxy {
            mode: "socks5".into(),
            host: "::1".into(),
            port: 7890,
        };
        assert_eq!(proxy.authority().unwrap(), "[::1]:7890");
        for host in ["[::1]", "127.0.0.1", "proxy.test", "localhost"] {
            proxy.host = host.into();
            proxy.validate().unwrap();
        }
        for host in [
            "",
            "bad host",
            "u:p@host",
            "host:88",
            "https://host",
            "host/path",
            "host#fragment",
            "host?token=q",
            "[127.0.0.1]",
        ] {
            proxy.host = host.into();
            assert!(proxy.validate().is_err());
        }
        proxy.host = "localhost".into();
        proxy.port = 0;
        assert!(proxy.validate().is_err());
        proxy.mode = "direct".into();
        proxy.validate().unwrap();
        proxy.mode = "unknown".into();
        assert!(proxy.validate().is_err());
    }
    #[test]
    fn gateway_redirects_are_scoped() {
        let root = endpoint("https://nas.test:36200/").unwrap();
        let origin = login_origin(
            &root,
            302,
            Some("https://auth.test:8443/?rd=https%3A%2F%2Fnas.test"),
        )
        .unwrap();
        assert_eq!(origin, "https://auth.test:8443");
        let auth = Auth::Account { origin };
        assert!(auth.allows(&root, &root));
        let login = Url::parse("https://auth.test:8443/login").unwrap();
        assert!(auth.allows(&root, &login));
        assert!(!Auth::Token.allows(&root, &login));
        assert!(auth.check_token("secret").is_err());
        for value in [
            "https://auth.test/",
            "https://auth.test.evil:8443/",
            "http://auth.test:8443/",
            "https://user@auth.test:8443/",
        ] {
            assert!(!auth.allows(&root, &Url::parse(value).unwrap()));
        }
        for value in [
            "http://auth.test/",
            "https://tauri.localhost/",
            "javascript:alert(1)",
            "https://user@auth.test/",
        ] {
            assert!(login_origin(&root, 303, Some(value)).is_err());
        }
        assert_eq!(
            login_origin(&root, 307, Some("/login")).unwrap(),
            "https://nas.test:36200"
        );
        assert!(login_origin(&root, 403, None).is_err());
    }
    #[test]
    fn legacy_token_and_account_profiles_are_separate() {
        let mut cfg = Config::default();
        cfg.save(input()).unwrap();
        let original = cfg.servers[0].clone();
        let mut json = serde_json::to_value(&original).unwrap();
        json.as_object_mut().unwrap().remove("auth");
        assert_eq!(
            serde_json::from_value::<Server>(json).unwrap().auth,
            Auth::Token
        );
        let auth = Auth::Account {
            origin: "https://auth.test".into(),
        };
        cfg.save(Input {
            auth: auth.clone(),
            id: Some(original.id),
            ..input()
        })
        .unwrap();
        assert_ne!(cfg.servers[0].profile, original.profile);
        let saved: Config = serde_json::from_slice(&serde_json::to_vec(&cfg).unwrap()).unwrap();
        assert_eq!(saved.servers[0].auth, auth);
    }
    #[test]
    fn rejects_unsafe_urls() {
        for url in [
            "http://nas/",
            "file:///a",
            "https://a:b@nas/",
            "https://nas/?token=secret",
            "https://nas/#x",
            "https://tauri.localhost/",
        ] {
            assert!(endpoint(url).is_err(), "{url}");
        }
    }
    #[test]
    fn external_browser_only_accepts_web_links_without_credentials() {
        for link in ["https://github.com/liuxingar/dsh-desktop/releases/download/v1.3.0/DSH-Desktop-1.3.0-x64-Setup.exe", "http://example.org/?a=1&b=2#section"] {
            assert!(external_link(&Url::parse(link).unwrap()));
        }
        for link in [
            "file:///C:/test",
            "javascript:alert(1)",
            "about:blank",
            "ms-settings:privacy",
            "https://user:pass@example.org",
            "https://tauri.localhost/",
            "https://ipc.localhost/",
            "https://nas/?%74oken=secret",
            "https://nas/?ACCESS_TOKEN=secret",
        ] {
            assert!(!external_link(&Url::parse(link).unwrap()), "{link}");
        }
    }
    #[test]
    fn encodes_launch_token() {
        let root = endpoint("https://nas:36200/work%20space").unwrap();
        assert_eq!(
            launch(root.clone(), "a&b+c").as_str(),
            "https://nas:36200/work%20space/?token=a%26b%2Bc"
        );
        assert_eq!(launch(root.clone(), ""), root);
    }
    #[test]
    fn profiles_follow_trust_boundaries() {
        let mut c = Config::default();
        c.save(input()).unwrap();
        let id = c.auto.clone().unwrap();
        let first = c.get(&id).unwrap();
        c.save(Input {
            id: Some(id.clone()),
            name: "Office".into(),
            ..input()
        })
        .unwrap();
        assert_eq!(first.profile, c.get(&id).unwrap().profile);
        c.save(Input {
            id: Some(id.clone()),
            url: "https://other/".into(),
            ..input()
        })
        .unwrap();
        assert_ne!(first.profile, c.get(&id).unwrap().profile);
        c.remove(&id).unwrap();
        assert!(c.auto.is_none());
    }
    #[test]
    fn roundtrip() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("config.json");
        let mut c = Config::load(&path).unwrap();
        c.save(input()).unwrap();
        c.write(&path).unwrap();
        c.save(input()).unwrap();
        c.write(&path).unwrap();
        let loaded = Config::load(&path).unwrap();
        assert_eq!(loaded.servers.len(), 2);
        assert_ne!(loaded.servers[0].profile, loaded.servers[1].profile);
        assert_eq!(loaded.auto, c.auto);
    }
}
