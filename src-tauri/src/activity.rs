#![cfg_attr(not(windows), allow(dead_code))]
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Activity {
    pub unread: u32,
    pub pending: u32,
    pub running: u32,
    done: u32,
    failed: u32,
    waiting: u32,
}
impl Activity {
    pub fn summary(self) -> String {
        format!(
            "运行 {} · 未读 {} · 待处理 {}",
            self.running, self.unread, self.pending
        )
    }
    pub fn alert(self, old: Option<Self>) -> Option<&'static str> {
        let old = old?;
        if self.waiting > old.waiting && self.pending > 0 {
            Some("有会话需要你授权、回答或审核计划。")
        } else if self.failed > old.failed && self.unread > 0 {
            Some("有任务执行失败，请查看会话。")
        } else if self.done > old.done && self.unread > 0 {
            Some("有新的未读结果，请查看会话。")
        } else {
            None
        }
    }
}

pub fn release_message(tag: &str) -> Result<String, String> {
    let version = semver::Version::parse(tag.strip_prefix('v').unwrap_or(tag))
        .map_err(|_| "发布版本格式无效")?;
    let current = semver::Version::parse(env!("CARGO_PKG_VERSION")).unwrap();
    if !version.pre.is_empty() || !version.build.is_empty() {
        return Err("未找到稳定版本".into());
    }
    if version > current {
        Ok(format!(
            "发现新版 {version}，请前往 GitHub Releases 核对并下载。"
        ))
    } else {
        Ok("当前已是最新版本。".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn suppress_baseline_and_duplicates() {
        let a = Activity {
            done: 1,
            unread: 3,
            ..Default::default()
        };
        assert_eq!(a.alert(None), None);
        assert_eq!(a.alert(Some(a)), None);
        assert!(a.alert(Some(Activity::default())).is_some());
        assert_eq!(
            Activity { unread: 0, ..a }.alert(Some(Activity::default())),
            None
        );
        assert!(Activity {
            pending: 1,
            waiting: 1,
            ..a
        }
        .alert(Some(a))
        .unwrap()
        .contains("授权"));
    }
    #[test]
    fn stable_versions_only() {
        assert!(release_message("v1.10.0").unwrap().contains("发现新版"));
        assert!(release_message("v1.1.0").unwrap().contains("最新"));
        assert!(release_message("v9.0.0-beta.1").is_err());
        assert!(release_message("https://example.org").is_err());
    }
}
