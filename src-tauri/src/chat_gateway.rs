use axum::{
    body::Body,
    http::{header, request::Parts, HeaderMap, HeaderValue, Method, Request, StatusCode, Uri},
    response::{IntoResponse, Response},
    Router,
};
use percent_encoding::percent_decode_str;
use reqwest::{redirect::Policy, Client};
use sha2::{Digest, Sha256};
use std::{collections::HashSet, fs, io, net::Ipv4Addr, sync::Arc, time::Duration};
use tauri::{AppHandle, Manager, Url};
use tokio::net::TcpListener;

const SESSION: &str = "trpg_session";
const SERVER_PLACEHOLDER: &str = "__TRPG_SERVER_ORIGIN__";
const CHAT_CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; \
    img-src 'self' data: blob: https: http:; object-src 'none'; base-uri 'none'; \
    frame-src 'none'; frame-ancestors 'none'; form-action 'self'";

pub struct Gateway {
    pub server: Url,
    pub local_url: Url,
    task: tauri::async_runtime::JoinHandle<()>,
}

impl Drop for Gateway {
    fn drop(&mut self) {
        self.task.abort();
    }
}

struct ChatSite {
    app: AppHandle,
    upstream: Url,
    upstream_origin: String,
    local_origin: String,
    local_host: String,
    session_name: String,
    index: String,
    asset_paths: HashSet<String>,
    http: Client,
}

impl Gateway {
    pub async fn start(
        app: &AppHandle,
        server: Url,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let upstream_origin = server.origin().ascii_serialization();
        let server_id = format!("{:x}", Sha256::digest(&upstream_origin));
        let config_dir = app.path().app_config_dir()?;
        fs::create_dir_all(&config_dir)?;
        // Keep a stable WebView origin for each server so settings and drafts survive restarts.
        let port_file = config_dir.join(format!("chat-port-{server_id}.txt"));
        let saved_port = fs::read_to_string(&port_file)
            .ok()
            .and_then(|port| port.trim().parse::<u16>().ok())
            .filter(|port| *port >= 1024)
            .unwrap_or(0);
        let listener = match TcpListener::bind((Ipv4Addr::LOCALHOST, saved_port)).await {
            Err(error) if saved_port != 0 && error.kind() == io::ErrorKind::AddrInUse => {
                TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?
            }
            result => result?,
        };
        let address = listener.local_addr()?;
        let local_origin = format!("http://{address}");
        let local_url = Url::parse(&local_origin)?;
        let assets = app.asset_resolver();
        let index = assets.get("index.html".into()).ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, "Embedded chat UI is missing")
        })?;
        let index = String::from_utf8(index.bytes)?;
        if !index.contains(SERVER_PLACEHOLDER) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Embedded chat UI has no server marker",
            )
            .into());
        }
        let http = Client::builder()
            .redirect(Policy::none())
            .connect_timeout(Duration::from_secs(8))
            .read_timeout(Duration::from_secs(90))
            .build()?;
        let site = Arc::new(ChatSite {
            app: app.clone(),
            upstream: server.clone(),
            local_origin,
            local_host: address.to_string(),
            session_name: format!("trpg_desktop_{server_id}"),
            index: index.replace(SERVER_PLACEHOLDER, &upstream_origin),
            asset_paths: assets
                .iter()
                .filter_map(|(path, _)| {
                    (path == "/favicon.png" || path.starts_with("/assets/"))
                        .then(|| path.into_owned())
                })
                .collect(),
            upstream_origin,
            http,
        });
        if saved_port == 0 {
            fs::write(port_file, address.port().to_string())?;
        }
        let router = Router::new().fallback(move |request: Request<Body>| {
            let site = site.clone();
            async move { site.handle(request).await }
        });
        let task = tauri::async_runtime::spawn(async move {
            if let Err(error) = axum::serve(listener, router).await {
                eprintln!("Local chat UI stopped: {error}");
            }
        });
        Ok(Self {
            server,
            local_url,
            task,
        })
    }
}

pub fn is_chat_page(path: &str) -> bool {
    matches!(
        path,
        "/" | "/help"
            | "/help/"
            | "/wiki"
            | "/wiki/"
            | "/wiki/coc"
            | "/wiki/coc/"
            | "/wiki/dnd"
            | "/wiki/dnd/"
            | "/characters/shared"
    )
}

pub fn is_file_download(path: &str, query: Option<&str>) -> bool {
    query == Some("download=true")
        && matches!(
            path.split('/').collect::<Vec<_>>().as_slice(),
            ["", "api", "channels", channel, "tabletop", "files", file]
                if [channel, file].iter().all(|id| !id.is_empty() && id.bytes().all(|c| c.is_ascii_digit()))
        )
}

fn is_api(path: &str) -> bool {
    path.starts_with("/api/") || path == "/events"
}

fn upstream_url(server: &Url, uri: &Uri) -> Option<Url> {
    let path = percent_decode_str(uri.path()).decode_utf8().ok()?;
    if !is_api(&path)
        || path.contains(['\\', '%', '\0'])
        || path.split('/').any(|segment| matches!(segment, "." | ".."))
        || path.bytes().filter(|c| *c == b'/').count()
            != uri.path().bytes().filter(|c| *c == b'/').count()
    {
        return None;
    }
    let mut url = server.clone();
    url.set_path(uri.path());
    url.set_query(uri.query());
    is_api(url.path()).then_some(url)
}

fn trusted_request(parts: &Parts, local_host: &str, local_origin: &str) -> bool {
    if parts
        .headers
        .get(header::HOST)
        .and_then(|host| host.to_str().ok())
        != Some(local_host)
    {
        return false;
    }
    let safe = matches!(parts.method, Method::GET | Method::HEAD);
    if let Some(site) = parts.headers.get("sec-fetch-site") {
        if site != "same-origin" && !(safe && site == "none") {
            return false;
        }
    }
    match parts.headers.get(header::ORIGIN) {
        Some(origin) => origin == local_origin,
        None => safe,
    }
}

fn session_cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find_map(|(key, value)| (key == name).then(|| format!("{SESSION}={value}")))
}

fn local_session(value: &HeaderValue, name: &str) -> Option<HeaderValue> {
    let mut parts = value.to_str().ok()?.split(';');
    let (key, token) = parts.next()?.trim().split_once('=')?;
    if key != SESSION {
        return None;
    }
    let mut cookie = format!("{name}={token}; Path=/; HttpOnly; SameSite=Strict");
    for attribute in parts.map(str::trim) {
        let key = attribute.split_once('=').map_or(attribute, |(key, _)| key);
        if ["Max-Age", "Expires", "Secure"]
            .iter()
            .any(|allowed| key.eq_ignore_ascii_case(allowed))
        {
            cookie.push_str("; ");
            cookie.push_str(attribute);
        }
    }
    HeaderValue::from_str(&cookie).ok()
}

impl ChatSite {
    async fn handle(&self, request: Request<Body>) -> Response {
        let (parts, body) = request.into_parts();
        if !trusted_request(&parts, &self.local_host, &self.local_origin) {
            return StatusCode::FORBIDDEN.into_response();
        }
        if is_api(parts.uri.path()) {
            self.proxy(parts, body).await
        } else if matches!(parts.method, Method::GET | Method::HEAD) {
            self.asset(parts)
        } else {
            StatusCode::METHOD_NOT_ALLOWED.into_response()
        }
    }

    fn asset(&self, parts: Parts) -> Response {
        let path = parts.uri.path();
        let (bytes, mime, cache) = if is_chat_page(path) {
            (
                self.index.clone().into_bytes(),
                "text/html; charset=utf-8".into(),
                "no-store",
            )
        } else if self.asset_paths.contains(path) {
            let Some(asset) = self.app.asset_resolver().get(path.into()) else {
                return StatusCode::NOT_FOUND.into_response();
            };
            let cache = if path == "/favicon.png" {
                "no-cache"
            } else {
                "public, max-age=31536000, immutable"
            };
            (asset.bytes, asset.mime_type, cache)
        } else {
            return StatusCode::NOT_FOUND.into_response();
        };
        Response::builder()
            .header(header::CONTENT_TYPE, mime)
            .header(header::CONTENT_LENGTH, bytes.len())
            .header(header::CACHE_CONTROL, cache)
            .header(header::CONTENT_SECURITY_POLICY, CHAT_CSP)
            .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
            .header(header::REFERRER_POLICY, "same-origin")
            .body(if parts.method == Method::HEAD {
                Body::empty()
            } else {
                Body::from(bytes)
            })
            .expect("valid embedded asset response")
    }

    async fn proxy(&self, parts: Parts, body: Body) -> Response {
        let Some(url) = upstream_url(&self.upstream, &parts.uri) else {
            return StatusCode::BAD_REQUEST.into_response();
        };
        let download = is_file_download(parts.uri.path(), parts.uri.query());
        let mut upstream = self.http.request(parts.method.clone(), url);
        for name in [
            "accept",
            "content-type",
            "content-length",
            "if-none-match",
            "if-modified-since",
            "range",
            "if-range",
            "last-event-id",
        ] {
            if let Some(value) = parts.headers.get(name) {
                upstream = upstream.header(name, value);
            }
        }
        if parts.headers.contains_key(header::ORIGIN) {
            upstream = upstream.header(header::ORIGIN, &self.upstream_origin);
        }
        if let Some(cookie) = session_cookie(&parts.headers, &self.session_name) {
            upstream = upstream.header(header::COOKIE, cookie);
        }
        if !matches!(parts.method, Method::GET | Method::HEAD) {
            upstream = upstream.body(reqwest::Body::wrap_stream(body.into_data_stream()));
        }
        let Ok(result) = upstream.send().await else {
            return unavailable();
        };
        let status = result.status();
        let content_type = result
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok());
        if (status.is_redirection() && status != StatusCode::NOT_MODIFIED)
            || content_type.is_some_and(|value| {
                let mime = value.split(';').next().unwrap_or_default().trim();
                mime.eq_ignore_ascii_case("text/html")
                    || mime.eq_ignore_ascii_case("application/xhtml+xml")
            })
        {
            return unavailable();
        }

        let mut response = Response::builder()
            .status(status)
            .header(
                header::CONTENT_SECURITY_POLICY,
                "default-src 'none'; sandbox",
            )
            .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff");
        for name in [
            "content-type",
            "content-length",
            "content-encoding",
            "cache-control",
            "etag",
            "last-modified",
            "expires",
            "vary",
            "accept-ranges",
            "content-range",
            "content-disposition",
        ] {
            if let Some(value) = result.headers().get(name) {
                response = response.header(name, value);
            }
        }
        if download && !result.headers().contains_key(header::CONTENT_DISPOSITION) {
            response = response.header(header::CONTENT_DISPOSITION, "attachment");
        }
        for value in result.headers().get_all(header::SET_COOKIE) {
            if let Some(cookie) = local_session(value, &self.session_name) {
                response = response.header(header::SET_COOKIE, cookie);
            }
        }
        response
            .body(Body::from_stream(result.bytes_stream()))
            .expect("valid proxy response")
    }
}

fn unavailable() -> Response {
    (
        StatusCode::BAD_GATEWAY,
        [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
        r#"{"message":"无法连接聊天服务器。请检查网络或在营火菜单中打开服务器设置。"}"#,
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upstream_destinations_stay_within_the_selected_server_api() {
        let server = Url::parse("https://chat.example.test").unwrap();
        for path in [
            "/",
            "/assets/index.js",
            "/api/../",
            "/api/%2E%2E/",
            "/api/%2Ffoo",
            "/api/%5Cfoo",
            "/api/%252E%252E/",
            "/events/extra",
        ] {
            assert!(
                upstream_url(&server, &path.parse().unwrap()).is_none(),
                "{path}"
            );
        }
        for path in [
            "/api/auth/me",
            "/api/invites/a%20b/join",
            "/events?channelId=123",
        ] {
            let url = upstream_url(&server, &path.parse().unwrap()).unwrap();
            assert_eq!(url.as_str(), format!("https://chat.example.test{path}"));
        }
    }

    #[test]
    fn local_origin_is_required_for_writes_and_cross_site_reads_are_denied() {
        let host = "127.0.0.1:12345";
        let origin = "http://127.0.0.1:12345";
        let (mut request, _) = Request::builder()
            .header(header::HOST, host)
            .body(())
            .unwrap()
            .into_parts();
        assert!(trusted_request(&request, host, origin));
        request
            .headers
            .insert("sec-fetch-site", HeaderValue::from_static("same-site"));
        assert!(!trusted_request(&request, host, origin));
        request
            .headers
            .insert("sec-fetch-site", HeaderValue::from_static("same-origin"));
        request.method = Method::POST;
        assert!(!trusted_request(&request, host, origin));
        request
            .headers
            .insert(header::ORIGIN, origin.parse().unwrap());
        assert!(trusted_request(&request, host, origin));
        assert!(!trusted_request(&request, "some.other.host", origin));
    }

    #[test]
    fn session_cookies_are_isolated_by_server_and_keep_their_lifetime() {
        let remote = HeaderValue::from_static(
            "trpg_session=test; Domain=chat.example.test; Path=/; Secure; Max-Age=90",
        );
        let local = local_session(&remote, "desktop_a").unwrap();
        assert_eq!(
            local,
            "desktop_a=test; Path=/; HttpOnly; SameSite=Strict; Secure; Max-Age=90"
        );
        let mut headers = HeaderMap::new();
        headers.insert(
            header::COOKIE,
            HeaderValue::from_static("trpg_session=web; desktop_a=test; desktop_b=other"),
        );
        assert_eq!(
            session_cookie(&headers, "desktop_a").as_deref(),
            Some("trpg_session=test")
        );
        assert_eq!(session_cookie(&headers, "desktop_c"), None);
        let logout = HeaderValue::from_static("trpg_session=; Path=/; Max-Age=0");
        assert_eq!(
            local_session(&logout, "desktop_a").unwrap(),
            "desktop_a=; Path=/; HttpOnly; SameSite=Strict; Max-Age=0"
        );
    }
}
