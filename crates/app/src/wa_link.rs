//! WhatsApp click-to-chat links: `wa.me/<number>?text=…`, `api.whatsapp.com/send?phone=…`
//! and `whatsapp://send?phone=…` open the chat here, with the text as a draft.
//! Not handled (they open in the browser): group invites (`chat.whatsapp.com`), business
//! short links (`wa.me/message/…`) and links with no number.

use gpui_kit::App;

#[derive(Debug, PartialEq)]
pub struct WaLink {
    pub digits: String,
    pub text: String,
}

pub fn parse(raw: &str) -> Option<WaLink> {
    let url = url::Url::parse(raw.trim()).ok()?;
    let host = url.host_str().unwrap_or("").trim_start_matches("www.").to_ascii_lowercase();
    let query = |key: &str| url.query_pairs().find(|(k, _)| k == key).map(|(_, v)| v.into_owned());
    let phone = match (url.scheme(), host.as_str()) {
        ("https" | "http", "wa.me") => url.path().trim_matches('/').to_string(),
        ("https" | "http", "api.whatsapp.com") if url.path().trim_end_matches('/') == "/send" => query("phone")?,
        ("whatsapp", "send") => query("phone")?,
        _ => return None,
    };
    let digits: String = phone.chars().filter(char::is_ascii_digit).collect();
    // A number, nothing else ("wa.me/message/AB12" is a business short link).
    if !(7..=15).contains(&digits.len()) || !phone.chars().all(|c| c.is_ascii_digit() || " +-()".contains(c)) {
        return None;
    }
    Some(WaLink { digits, text: query("text").unwrap_or_default() })
}

/// Open the chat a link points to in the main window. False when it isn't such a link.
pub fn open(raw: &str, cx: &mut App) -> bool {
    let Some(link) = parse(raw) else { return false };
    let Some(store) = cx.try_global::<crate::MainStore>().map(|g| g.0.clone()) else { return false };
    store.update(cx, |s, cx| s.open_wa_link(link, cx));
    crate::open_main_window(store, cx);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> Option<(String, String)> {
        parse(s).map(|l| (l.digits, l.text))
    }

    #[test]
    fn parses_click_to_chat_links() {
        let some = |d: &str, t: &str| Some((d.to_string(), t.to_string()));
        assert_eq!(p("https://wa.me/923001234567"), some("923001234567", ""));
        assert_eq!(p("https://wa.me/923001234567/?text=Hi%20there"), some("923001234567", "Hi there"));
        assert_eq!(p("http://www.wa.me/15551234567?text=a+b"), some("15551234567", "a b"));
        assert_eq!(p("https://api.whatsapp.com/send?phone=+1%20555%20123%204567&text=yo"), some("15551234567", "yo"));
        assert_eq!(p("https://api.whatsapp.com/send/?phone=15551234567"), some("15551234567", ""));
        assert_eq!(p("whatsapp://send?phone=15551234567&text=hey"), some("15551234567", "hey"));
    }

    #[test]
    fn rejects_other_links() {
        for s in [
            "https://wa.me/message/ABCD1234",
            "https://wa.me/?text=hi",
            "https://chat.whatsapp.com/AbCdEf",
            "https://api.whatsapp.com/other?phone=15551234567",
            "https://wa.me.evil.com/15551234567",
            "https://evilwa.me/15551234567",
            "whatsapp://send?text=hi",
            "https://wa.me/123",
            "ftp://wa.me/15551234567",
        ] {
            assert_eq!(parse(s), None, "{s}");
        }
    }
}
