//! Native non-blocking HTTP/HTTPS and WebSocket scripting client.

pub(crate) mod http;
pub(crate) mod sha1;
pub(crate) mod websocket;
pub(crate) mod ws_frame;
mod ws_handshake;

use std::net::{IpAddr, SocketAddr, ToSocketAddrs};

pub(crate) const MAX_URL_BYTES: usize = 4096;
pub(crate) const MAX_HEADERS: usize = 64;
pub(crate) const MAX_HEADER_BYTES: usize = 16 * 1024;

pub(crate) struct NetClient {
    pub(crate) http: http::HttpClient,
    pub(crate) ws: websocket::WebSocketClient,
}

impl Default for NetClient {
    fn default() -> Self {
        Self::new()
    }
}

impl NetClient {
    pub(crate) fn new() -> Self {
        Self::with_loopback_only(loopback_only_from_env())
    }

    pub(crate) fn with_loopback_only(loopback_only: bool) -> Self {
        Self {
            http: http::HttpClient::with_loopback_only(loopback_only),
            ws: websocket::WebSocketClient::with_loopback_only(loopback_only),
        }
    }
}

pub(crate) fn loopback_only_from_env() -> bool {
    std::env::var_os("MENGINE_NET_LOOPBACK_ONLY").is_some_and(|value| value == "1")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ParsedUrl {
    pub(crate) scheme: String,
    pub(crate) host: String,
    pub(crate) port: u16,
    pub(crate) is_ipv6: bool,
    pub(crate) path_and_query: String,
    pub(crate) is_tls: bool,
}

impl ParsedUrl {
    pub(crate) fn parse(raw: &str, allowed_schemes: &[&str], reject_fragment: bool) -> Result<Self, String> {
        if raw.is_empty() || raw.len() > MAX_URL_BYTES {
            return Err("URL length is invalid".into());
        }
        if raw.bytes().any(|b| b <= 0x20 || b == 0x7f) {
            return Err("URL must not contain whitespace or control characters".into());
        }
        let Some((scheme_raw, rest)) = raw.split_once("://") else {
            return Err("URL must include an explicit scheme".into());
        };
        let scheme = scheme_raw.to_ascii_lowercase();
        if !allowed_schemes.contains(&scheme.as_str()) {
            return Err(format!("Unsupported URL scheme: {scheme}"));
        }
        let is_tls = matches!(scheme.as_str(), "https" | "wss");
        let default_port = if is_tls { 443 } else { 80 };

        let rest = match rest.split_once('#') {
            Some(_) if reject_fragment => return Err("URL fragment is not allowed".into()),
            Some((before, _)) => before,
            None => rest,
        };
        let (authority, path_and_query) = match rest.find(['/', '?']) {
            Some(idx) => {
                let (auth, tail) = rest.split_at(idx);
                let target = if tail.starts_with('?') {
                    format!("/{tail}")
                } else {
                    tail.to_owned()
                };
                (auth, target)
            }
            None => (rest, "/".to_owned()),
        };
        if authority.is_empty() {
            return Err("URL is missing a host".into());
        }
        if authority.contains('@') || authority.contains('\\') {
            return Err("URL authority is invalid".into());
        }

        let (host, port, is_ipv6) = parse_authority(authority, default_port)?;
        Ok(Self {
            scheme,
            host,
            port,
            is_ipv6,
            path_and_query,
            is_tls,
        })
    }

    pub(crate) fn check_loopback(&self, loopback_only: bool) -> Result<(), String> {
        if loopback_only && !is_loopback_host(&self.host) {
            return Err("MENGINE_NET_LOOPBACK_ONLY blocks non-loopback hosts".into());
        }
        Ok(())
    }

    pub(crate) fn host_header(&self) -> String {
        let default_port = if self.is_tls { 443 } else { 80 };
        if self.is_ipv6 {
            if self.port == default_port {
                format!("[{}]", self.host)
            } else {
                format!("[{}]:{}", self.host, self.port)
            }
        } else if self.port == default_port {
            self.host.clone()
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }

    pub(crate) fn socket_addr_string(&self) -> String {
        if self.is_ipv6 {
            format!("[{}]:{}", self.host, self.port)
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }

    pub(crate) fn origin_key(&self) -> (String, String, u16) {
        (self.scheme.clone(), self.host.to_ascii_lowercase(), self.port)
    }

    pub(crate) fn to_url_string(&self) -> String {
        format!("{}://{}{}", self.scheme, self.host_header(), self.path_and_query)
    }
}

fn parse_authority(authority: &str, default_port: u16) -> Result<(String, u16, bool), String> {
    if let Some(after_bracket) = authority.strip_prefix('[') {
        let Some((ipv6, rest)) = after_bracket.split_once(']') else {
            return Err("Invalid IPv6 host in URL".into());
        };
        if ipv6.is_empty() || ipv6.parse::<std::net::Ipv6Addr>().is_err() {
            return Err("Invalid IPv6 address in URL".into());
        }
        let port = if rest.is_empty() {
            default_port
        } else if let Some(port_str) = rest.strip_prefix(':') {
            parse_port(port_str)?
        } else {
            return Err("Invalid IPv6 authority in URL".into());
        };
        return Ok((ipv6.to_owned(), port, true));
    }
    if authority.contains('[') || authority.contains(']') {
        return Err("Invalid bracket in URL host".into());
    }
    let (host, port) = match authority.split_once(':') {
        Some((host, port_str)) => (host, parse_port(port_str)?),
        None => (authority, default_port),
    };
    if host.is_empty() {
        return Err("URL is missing a host".into());
    }
    if !host
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
    {
        return Err("URL host contains invalid characters".into());
    }
    Ok((host.to_owned(), port, false))
}

fn parse_port(port_str: &str) -> Result<u16, String> {
    if port_str.is_empty() || !port_str.bytes().all(|b| b.is_ascii_digit()) {
        return Err("Invalid URL port".into());
    }
    let port = port_str.parse::<u16>().map_err(|_| "URL port out of range".to_owned())?;
    if port == 0 {
        return Err("URL port must be between 1 and 65535".into());
    }
    Ok(port)
}

pub(crate) fn is_loopback_host(host: &str) -> bool {
    if host.eq_ignore_ascii_case("localhost") || host.eq_ignore_ascii_case("localhost.") {
        return true;
    }
    let unbracketed = host
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(host);
    unbracketed.parse::<IpAddr>().is_ok_and(is_loopback_ip)
}

fn is_loopback_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_loopback(),
        IpAddr::V6(v6) => {
            v6.is_loopback() || v6.to_ipv4_mapped().is_some_and(|v4| v4.is_loopback())
        }
    }
}

pub(crate) fn resolve_checked_addrs(
    parsed: &ParsedUrl,
    loopback_only: bool,
) -> Result<Vec<SocketAddr>, String> {
    let addrs: Vec<SocketAddr> = parsed
        .socket_addr_string()
        .to_socket_addrs()
        .map_err(|e| format!("Failed to resolve host: {e}"))?
        .collect();
    if addrs.is_empty() {
        return Err("Host resolved to no addresses".into());
    }
    if loopback_only {
        for addr in &addrs {
            if !is_loopback_ip(addr.ip()) {
                return Err("MENGINE_NET_LOOPBACK_ONLY blocks non-loopback addresses".into());
            }
        }
    }
    Ok(addrs)
}

pub(crate) fn validate_headers(headers: &[(String, String)]) -> Result<(), String> {
    if headers.len() > MAX_HEADERS {
        return Err(format!("Too many headers (max {MAX_HEADERS})"));
    }
    let mut total_bytes = 0usize;
    for (name, value) in headers {
        if name.is_empty() || !name.bytes().all(is_header_tchar) {
            return Err(format!("Invalid header name: {name}"));
        }
        let lower = name.to_ascii_lowercase();
        if matches!(lower.as_str(), "host" | "sec-websocket-extensions") {
            return Err(format!("Header {name} is managed by the network client"));
        }
        if value.bytes().any(|b| b == b'\r' || b == b'\n' || b == 0 || (b < 0x20 && b != b'\t') || b == 0x7f) {
            return Err(format!("Invalid characters in header value for {name}"));
        }
        total_bytes = total_bytes
            .saturating_add(name.len())
            .saturating_add(value.len());
        if total_bytes > MAX_HEADER_BYTES {
            return Err(format!("Headers exceed {MAX_HEADER_BYTES} bytes limit"));
        }
    }
    Ok(())
}

fn is_header_tchar(b: u8) -> bool {
    b.is_ascii_alphanumeric()
        || matches!(
            b,
            b'!' | b'#' | b'$' | b'%' | b'&' | b'\'' | b'*' | b'+' | b'-' | b'.' | b'^' | b'_' | b'`' | b'|' | b'~'
        )
}

pub(crate) fn resolve_redirect_url(base: &ParsedUrl, location: &str) -> Result<String, String> {
    let loc = location.trim();
    if loc.is_empty() || loc.bytes().any(|b| b <= 0x20 || b == 0x7f) {
        return Err("Invalid redirect Location header".into());
    }
    let prefix_end = loc.find(['/', '?', '#']).unwrap_or(loc.len());
    if let Some((scheme, _)) = loc[..prefix_end].split_once(':')
        && is_valid_rfc3986_scheme(scheme)
    {
        if !matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https") {
            return Err(format!("Unsupported redirect URL scheme: {scheme}"));
        }
        if !loc[scheme.len()..].starts_with("://") {
            return Err("Redirect URL must include an explicit authority".into());
        }
        return Ok(loc.to_owned());
    }

    let loc_no_frag = loc.split_once('#').map_or(loc, |(before, _)| before);
    if loc_no_frag.is_empty() {
        return Ok(base.to_url_string());
    }
    if loc_no_frag.starts_with("//") {
        return Ok(format!("{}:{loc_no_frag}", base.scheme));
    }

    let (rel_path, rel_query) = match loc_no_frag.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (loc_no_frag, None),
    };
    let (base_path, base_query) = match base.path_and_query.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (base.path_and_query.as_str(), None),
    };

    let (target_path, target_query) = if rel_path.is_empty() {
        (base_path.to_owned(), rel_query.or(base_query))
    } else if rel_path.starts_with('/') {
        (remove_dot_segments(rel_path), rel_query)
    } else {
        let dir = match base_path.rfind('/') {
            Some(idx) => &base_path[..=idx],
            None => "/",
        };
        (remove_dot_segments(&format!("{dir}{rel_path}")), rel_query)
    };

    let mut out = format!("{}://{}{}", base.scheme, base.host_header(), target_path);
    if let Some(q) = target_query {
        out.push('?');
        out.push_str(q);
    }
    Ok(out)
}

fn is_valid_rfc3986_scheme(s: &str) -> bool {
    let mut bytes = s.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    first.is_ascii_alphabetic()
        && bytes.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
}

fn remove_dot_segments(mut input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    while !input.is_empty() {
        if let Some(rest) = input.strip_prefix("../") {
            input = rest;
        } else if let Some(rest) = input.strip_prefix("./") {
            input = rest;
        } else if input.starts_with("/./") {
            input = &input[2..];
        } else if input == "/." {
            input = "/";
        } else if input.starts_with("/../") {
            input = &input[3..];
            pop_last_segment(&mut output);
        } else if input == "/.." {
            input = "/";
            pop_last_segment(&mut output);
        } else if input == "." || input == ".." {
            input = "";
        } else {
            let start = usize::from(input.starts_with('/'));
            let end = input[start..]
                .find('/')
                .map_or(input.len(), |idx| start + idx);
            output.push_str(&input[..end]);
            input = &input[end..];
        }
    }
    output
}

fn pop_last_segment(output: &mut String) {
    if let Some(idx) = output.rfind('/') {
        output.truncate(idx);
    } else {
        output.clear();
    }
}

pub(crate) fn fill_random(buf: &mut [u8]) -> Result<(), String> {
    let provider = rustls::crypto::aws_lc_rs::default_provider();
    provider
        .secure_random
        .fill(buf)
        .map_err(|_| "Failed to generate cryptographically secure random bytes".to_owned())
}
