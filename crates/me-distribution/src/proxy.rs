//! Respect the current Windows user's static HTTPS route. Never evaluate PAC scripts,
//! forward credentials, or include proxy settings in errors.

use crate::Result;
#[cfg(any(windows, test))]
use crate::Error;

#[cfg(not(windows))]
pub(super) fn for_host(_: &str) -> Result<Option<ureq::Proxy>> { Ok(None) }

#[cfg(windows)]
pub(super) fn for_host(host: &str) -> Result<Option<ureq::Proxy>> {
    use windows_sys::Win32::{Foundation::GlobalFree, Networking::WinHttp::{WINHTTP_CURRENT_USER_IE_PROXY_CONFIG, WinHttpGetIEProxyConfigForCurrentUser}};

    // WinHTTP returns nul-terminated, individually allocated strings on success.
    unsafe fn take(ptr: *mut u16) -> String {
        if ptr.is_null() { return String::new(); }
        unsafe {
            let mut len = 0;
            while *ptr.add(len) != 0 { len += 1; }
            let value = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len));
            GlobalFree(ptr.cast());
            value
        }
    }

    let mut settings = WINHTTP_CURRENT_USER_IE_PROXY_CONFIG::default();
    // SAFETY: the output struct is writable and take consumes each returned allocation once.
    let (server, bypass) = unsafe {
        if WinHttpGetIEProxyConfigForCurrentUser(&mut settings) == 0 { return Ok(None); }
        if !settings.lpszAutoConfigUrl.is_null() { GlobalFree(settings.lpszAutoConfigUrl.cast()); }
        (take(settings.lpszProxy), take(settings.lpszProxyBypass))
    };
    select(&server, &bypass, host)
}

#[cfg(any(windows, test))]
fn select(server: &str, bypass: &str, host: &str) -> Result<Option<ureq::Proxy>> {
    const INVALID: Error = Error::Network("Unsupported Windows HTTPS proxy configuration");
    let entries = |c: char| c == ';' || c.is_ascii_whitespace();
    if server.trim().is_empty() || bypass.split(entries).any(|entry| bypasses(entry, host)) { return Ok(None); }
    let mut common = None;
    let mut https = None;
    for entry in server.split(entries).filter(|part| !part.is_empty()) {
        match entry.split_once('=') {
            Some((protocol, value)) if protocol.eq_ignore_ascii_case("https") => { https = Some(value); break; }
            None if common.is_none() => common = Some(entry),
            _ => {}
        }
    }
    let Some(address) = https.or(common) else { return Ok(None); };
    let address = match address.split_once("://") {
        Some((scheme, address)) if scheme.eq_ignore_ascii_case("http") => address,
        Some(_) => return Err(INVALID),
        None => address,
    };
    if address.is_empty() || address.contains(['@', '/', '\\', '?', '#', '=']) { return Err(INVALID); }
    let authority = address.parse::<ureq::http::uri::Authority>().map_err(|_| INVALID)?;
    if authority.host().is_empty() || address != authority.host() && authority.port_u16().unwrap_or(0) == 0 { return Err(INVALID); }
    let proxy = ureq::Proxy::new(&format!("http://{address}")).map_err(|_| INVALID)?;
    Ok(Some(proxy))
}

#[cfg(any(windows, test))]
fn bypasses(pattern: &str, host: &str) -> bool {
    let pattern = pattern.strip_prefix("https://").unwrap_or(pattern);
    let pattern = pattern.strip_suffix(":443").unwrap_or(pattern);
    if pattern.eq_ignore_ascii_case("<local>") { return !host.contains('.'); }
    let (pattern, host) = (pattern.as_bytes(), host.as_bytes());
    let (mut p, mut h, mut star) = (0, 0, None);
    while h < host.len() {
        if pattern.get(p) == Some(&b'*') {
            p += 1;
            star = Some((p, h));
        } else if pattern.get(p).is_some_and(|ch| *ch == b'?' || ch.eq_ignore_ascii_case(&host[h])) {
            p += 1;
            h += 1;
        } else if let Some((start, previous)) = star {
            p = start;
            h = previous + 1;
            star = Some((p, h));
        } else { return false; }
    }
    pattern[p..].iter().all(|ch| *ch == b'*')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_https_mapping_or_common_connect_proxy() {
        for server in ["proxy.test:3128", "http://proxy.test:3128", "http=other:80; HTTPS=proxy.test:3128;ftp=other:81"] {
            let proxy = select(server, "<local>;*.lan", "github.com").unwrap().unwrap();
            assert_eq!((proxy.host(), proxy.port()), ("proxy.test", 3128));
            assert_eq!(proxy.protocol(), ureq::ProxyProtocol::Http);
            assert!(proxy.username().is_none() && proxy.password().is_none());
        }
        assert!(select("http=proxy:1234", "", "github.com").unwrap().is_none());
        assert!(select("", "", "github.com").unwrap().is_none());
    }

    #[test]
    fn bypass_is_evaluated_for_each_destination() {
        let list = "<local>;*.GitHub.com;github.com:443;https://objects.githubuserc?ntent.com";
        for host in ["github.com", "api.github.com", "objects.githubusercontent.com", "local"] {
            assert!(select("proxy:3128", list, host).unwrap().is_none());
        }
        for host in ["notgithub.com", "github.com.example", "release-assets.githubusercontent.com"] {
            assert!(select("proxy:3128", list, host).unwrap().is_some());
        }
        assert!(select("proxy:3128", "github.com:80", "github.com").unwrap().is_some());
    }

    #[test]
    fn unsupported_proxies_return_a_static_error() {
        for value in ["user:password@proxy:3128", "socks5://proxy:1080", "proxy:65536", "proxy:0", "proxy:80/path", "proxy?key=secret", ""] {
            let server = format!("https={value}");
            let error = select(&server, "", "github.com").unwrap_err();
            assert_eq!(error.to_string(), "release service: Unsupported Windows HTTPS proxy configuration");
        }
    }
}
