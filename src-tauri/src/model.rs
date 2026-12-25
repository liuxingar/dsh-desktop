#![cfg_attr(not(windows), allow(dead_code))]
use serde::{Deserialize, Serialize};
use std::{io::Write, path::Path};
use url::Url;
use uuid::Uuid;

pub type Outcome<T> = Result<T, String>;
#[derive(Clone, Serialize, Deserialize)]
pub struct Server {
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
    pub id: Option<String>,
    pub name: String,
    pub url: String,
    pub remember: bool,
    pub auto: bool,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Config {
    pub servers: Vec<Server>,
    pub auto: Option<String>,
    pub tray: bool,
    #[serde(skip)]
    pub startup: bool,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            servers: vec![],
            auto: None,
            tray: true,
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
        let id = i.id.unwrap_or_else(|| Uuid::new_v4().to_string());
        let profile = match self.get(&id) {
            Ok(s) if s.url == url && s.remember == i.remember => s.profile,
            _ => Uuid::new_v4().to_string(),
        };
        if Uuid::parse_str(&id).is_err() {
            return Err("连接 ID 无效".into());
        }
        let s = Server {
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
            id: None,
            name: "NAS".into(),
            url: "https://nas.test:36200/ui".into(),
            remember: true,
            auto: true,
        }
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
