use serde::{Deserialize, Serialize};
use std::{
    io::Read,
    os::windows::process::CommandExt,
    process::{Command, Stdio},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const RELEASES: &str = "https://github.com/lainksss/Batuss/releases";
const API: &str = "repos/lainksss/Batuss/releases/latest";
const LIMIT: usize = 512 * 1024;
#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub automatic: bool,
    pub last_attempt: Option<u64>,
    pub ignored: Option<String>,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            automatic: crate::startup::auto_default(),
            last_attempt: None,
            ignored: None,
        }
    }
}
impl Preferences {
    pub fn due(&self, now: u64) -> bool {
        self.automatic
            && self
                .last_attempt
                .is_none_or(|old| now.saturating_sub(old) >= 86400)
    }
}
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
#[derive(Debug, PartialEq, Eq)]
pub enum Failure {
    Unavailable,
    Invalid,
}
pub type Outcome = Result<Option<String>, Failure>;
fn version(s: &str) -> Option<[u32; 3]> {
    let mut parts = s.split('.');
    let mut v = [0; 3];
    for n in &mut v {
        let part = parts.next()?;
        *n = part.parse().ok()?;
        if n.to_string() != part {
            return None;
        }
    }
    parts.next().is_none().then_some(v)
}
fn parse(bytes: &[u8], current: &str) -> Outcome {
    use Failure::Invalid;
    if bytes.len() > LIMIT {
        return Err(Invalid);
    }
    let data: serde_json::Value = serde_json::from_slice(bytes).map_err(|_| Invalid)?;
    for k in ["draft", "prerelease"] {
        if data[k].as_bool().ok_or(Invalid)? {
            return Ok(None);
        }
    }
    let tag = data["tag_name"].as_str().ok_or(Invalid)?;
    let remote = version(tag.strip_prefix('v').ok_or(Invalid)?).ok_or(Invalid)?;
    if remote <= version(current).ok_or(Invalid)? {
        return Ok(None);
    }
    let ready = data["assets"].as_array().ok_or(Invalid)?.iter().any(|a| {
        a["name"] == "Batuss-Setup.exe"
            && a["state"] == "uploaded"
            && a["size"].as_u64().unwrap_or(0) > 0
    });
    if !ready {
        return Err(Invalid);
    }
    Ok(Some(tag.to_string()))
}
fn fetch() -> std::io::Result<Vec<u8>> {
    let mut cmd = if cfg!(feature = "public-releases") {
        let mut c = Command::new(
            std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_default())
                .join("System32/curl.exe"),
        );
        c.args([
            "-q",
            "--silent",
            "--fail",
            "--max-time",
            "10",
            "--max-filesize",
            "524288",
            &format!("https://api.github.com/{API}"),
        ]);
        c
    } else {
        let gh = ["ProgramFiles", "LOCALAPPDATA"]
            .into_iter()
            .filter_map(std::env::var_os)
            .map(std::path::PathBuf::from)
            .flat_map(|base| {
                [
                    base.join("GitHub CLI/gh.exe"),
                    base.join("Programs/GitHub CLI/gh.exe"),
                ]
            })
            .find(|p| p.is_file())
            .ok_or(std::io::ErrorKind::NotFound)?;
        let mut c = Command::new(gh);
        c.args(["api", "--hostname", "github.com", API])
            .env("GH_PROMPT_DISABLED", "1")
            .env("GH_NO_UPDATE_NOTIFIER", "1")
            .env_remove("GH_TOKEN")
            .env_remove("GITHUB_TOKEN");
        c
    };
    let mut child = cmd
        .creation_flags(0x08000000)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()?;
    let stdout = child.stdout.take().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let result = stdout
            .take((LIMIT + 1) as u64)
            .read_to_end(&mut buf)
            .map(|_| buf);
        let _ = tx.send(result);
    });
    let end = Instant::now() + Duration::from_secs(10);
    let output = rx.recv_timeout(end.saturating_duration_since(Instant::now()));
    loop {
        if let Ok(Some(status)) = child.try_wait() {
            if !status.success() {
                return Err(std::io::Error::other("Release access failed"));
            }
            return output.map_err(|_| std::io::ErrorKind::TimedOut)?;
        }
        if Instant::now() >= end {
            let _ = child.kill();
            let _ = child.wait();
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}
pub fn check() -> Outcome {
    parse(&fetch().map_err(|_| Failure::Unavailable)?, VERSION)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stable_and_complete_only() {
        let mut data = serde_json::json!({"draft":false,"prerelease":false,"tag_name":"v1.10.0","assets":[{"name":"Batuss-Setup.exe","state":"uploaded","size":12}]});
        let check = |v: &serde_json::Value| parse(&serde_json::to_vec(v).unwrap(), "1.9.0");
        assert_eq!(check(&data), Ok(Some("v1.10.0".into())));
        for tag in ["v1.8.9", "v1.9.0", "v1.09.1", "v1.10.0-rc", "v1.2.3/evil"] {
            data["tag_name"] = tag.into();
            assert!(!matches!(check(&data), Ok(Some(_))))
        }
        data["tag_name"] = "v2.0.0".into();
        data["prerelease"] = true.into();
        assert_eq!(check(&data), Ok(None));
        data["prerelease"] = false.into();
        data["assets"] = serde_json::json!([]);
        assert_eq!(check(&data), Err(Failure::Invalid));
        assert_eq!(parse(&vec![0; LIMIT + 1], VERSION), Err(Failure::Invalid));
    }
    #[test]
    fn throttle_survives_restart() {
        let p = Preferences {
            automatic: true,
            last_attempt: Some(100),
            ignored: None,
        };
        let p: Preferences = serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
        assert!(!p.due(50));
        assert!(!p.due(86499));
        assert!(p.due(86500));
    }
}
