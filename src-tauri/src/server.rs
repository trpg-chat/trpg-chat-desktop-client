use reqwest::{header::CONTENT_TYPE, redirect::Policy, Client, StatusCode};
use std::{fs, path::PathBuf, time::Duration};
use tauri::{AppHandle, Manager, Url};

const LOCAL_URL: &str = "http://localhost:4173";
const DEPLOYED_URL: &str = "https://trpg-chat.guyuemochen.tech";

pub struct SettingsStore(PathBuf);

impl SettingsStore {
    pub fn new(app: &AppHandle) -> Result<Self, String> {
        let filename = if tauri::is_dev() {
            "server-url-dev.txt"
        } else {
            "server-url.txt"
        };
        app.path()
            .app_config_dir()
            .map(|dir| Self(dir.join(filename)))
            .map_err(|_| "无法访问桌面端配置目录。".into())
    }

    pub fn load(&self) -> String {
        let default_url = if tauri::is_dev() {
            LOCAL_URL
        } else {
            DEPLOYED_URL
        };
        fs::read_to_string(&self.0)
            .ok()
            .and_then(|value| server_url(&value).ok())
            .map_or_else(|| default_url.into(), |url| url.to_string())
    }

    pub fn save(&self, url: &Url) -> Result<(), String> {
        let save = || -> std::io::Result<()> {
            fs::create_dir_all(self.0.parent().expect("config path has a parent"))?;
            let pending = self.0.with_extension("tmp");
            fs::write(&pending, url.as_str())?;
            fs::rename(pending, &self.0)
        };
        save().map_err(|_| "无法保存服务器地址。请检查配置目录的权限。".into())
    }
}

pub fn server_url(address: &str) -> Result<Url, String> {
    let url = Url::parse(address.trim()).map_err(|_| "请输入完整的聊天站点地址。")?;
    if !matches!(url.scheme(), "http" | "https") || !url.has_host() {
        return Err("请输入以 HTTPS 或 HTTP 开头的聊天站点地址。".into());
    }
    if url.path() != "/" || url.query().is_some() || url.fragment().is_some() {
        return Err("请输入聊天站点首页地址，例如 http://localhost:4173。".into());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("服务器地址不能包含账号或密码。".into());
    }
    Ok(url)
}

pub fn same_origin(current: &Url, target: &Url) -> bool {
    current.origin() == target.origin()
        && target.username().is_empty()
        && target.password().is_none()
}

pub fn is_local_page(target: &Url) -> bool {
    matches!(
        (target.scheme(), target.host_str()),
        ("tauri", Some("localhost")) | ("http" | "https", Some("tauri.localhost"))
    ) && target.port().is_none()
        && target.username().is_empty()
        && target.password().is_none()
}

pub async fn verify_available(url: &Url) -> Result<(), String> {
    let probe = url.join("/api/auth/me").expect("server URL has an origin");
    let result = Client::builder()
        .timeout(Duration::from_secs(8))
        .redirect(Policy::none())
        .build()
        .map_err(|_| "无法创建网络连接。")?
        .get(probe)
        .send()
        .await
        .map_err(|error| {
            if error.is_timeout() {
                "连接超时。请检查服务器地址或网络。"
            } else {
                "连接失败。请确认聊天网站已启动，HTTPS 证书有效。"
            }
        })?;

    let json = result
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.starts_with("application/json"));
    if result.status() == StatusCode::UNAUTHORIZED && json {
        Ok(())
    } else {
        Err("该地址没有返回预期的聊天接口响应。请使用聊天端首页地址。".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_local_and_hosted_chat_sites() {
        for address in [
            " http://localhost:4173 ",
            "http://192.168.1.20:4173",
            "https://chat.example.test",
            "http://[::1]:4173",
        ] {
            assert!(server_url(address).is_ok(), "{address}");
        }
    }

    #[test]
    fn rejects_credentials_paths_and_other_protocols() {
        for address in [
            "chat.example.test",
            "ftp://chat.example.test",
            "file:///tmp/chat",
            "https://user:secret@chat.example.test",
            "https://chat.example.test/api",
            "https://chat.example.test/?invite=secret",
        ] {
            assert!(server_url(address).is_err(), "{address}");
        }
    }

    #[test]
    fn isolates_chat_origin_from_other_sites_and_ports() {
        let origin = server_url(LOCAL_URL).unwrap();
        assert!(same_origin(
            &origin,
            &origin.join("/?server=2&channel=5").unwrap()
        ));
        assert!(!same_origin(
            &origin,
            &server_url("http://localhost:4174").unwrap()
        ));
        assert!(!same_origin(
            &origin,
            &server_url("https://localhost:4173").unwrap()
        ));
        assert!(!is_local_page(&origin));
        assert!(is_local_page(
            &Url::parse("tauri://localhost/index.html").unwrap()
        ));
    }
}
