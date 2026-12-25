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
}
