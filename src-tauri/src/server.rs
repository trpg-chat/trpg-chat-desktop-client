use tauri::Url;

pub fn official_url() -> Url {
    Url::parse("https://trpg-chat.guyuemochen.tech").expect("valid official server URL")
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isolates_chat_origin_from_other_sites_and_ports() {
        let origin = Url::parse("http://127.0.0.1:4173").unwrap();
        assert!(same_origin(
            &origin,
            &origin.join("/?server=2&channel=5").unwrap()
        ));
        assert!(!same_origin(
            &origin,
            &Url::parse("http://127.0.0.1:4174").unwrap()
        ));
        assert!(!same_origin(
            &origin,
            &Url::parse("https://127.0.0.1:4173").unwrap()
        ));
        assert!(!same_origin(
            &origin,
            &Url::parse("http://user@127.0.0.1:4173").unwrap()
        ));
        assert!(!same_origin(&origin, &official_url()));
        assert!(!is_local_page(&origin));
        assert!(is_local_page(
            &Url::parse("tauri://localhost/chat.html").unwrap()
        ));
    }
}
