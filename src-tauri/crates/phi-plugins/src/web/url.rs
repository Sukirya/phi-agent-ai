use std::net::IpAddr;

use phi_i18n as i18n;
use url::Url;

pub(super) const DEFAULT_TAVILY_ENDPOINT: &str = "https://api.tavily.com";

pub(super) fn validate_fetch_url(input: &str) -> Result<Url, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(i18n::t("The URL is empty"));
    }
    let url = Url::parse(trimmed)
        .map_err(|error| i18n::t_args("Invalid URL: {error}", &[("error", error.to_string())]))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(i18n::t("Only http and https URLs can be fetched"));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(i18n::t("URLs with embedded credentials are not allowed"));
    }
    let Some(host) = url.host_str() else {
        return Err(i18n::t("The URL has no host"));
    };
    if is_blocked_hostname(host) {
        return Err(i18n::t("Private or local addresses are not allowed"));
    }
    Ok(url)
}

pub(super) fn validate_endpoint(input: &str) -> Result<Url, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(i18n::t("The endpoint is empty"));
    }
    let url = Url::parse(trimmed).map_err(|error| {
        i18n::t_args("Invalid endpoint: {error}", &[("error", error.to_string())])
    })?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(i18n::t("The endpoint must use http or https"));
    }
    if url.host_str().is_none() {
        return Err(i18n::t("The endpoint has no host"));
    }
    Ok(url)
}

pub(super) fn is_blocked_hostname(host: &str) -> bool {
    let host = host
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_ascii_lowercase();
    if host.is_empty()
        || host == "localhost"
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || host.ends_with(".internal")
        || host.ends_with(".home.arpa")
    {
        return true;
    }
    match host.parse::<IpAddr>() {
        Ok(ip) => !is_public_ip(ip),
        Err(_) => false,
    }
}

pub(super) fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let octets = v4.octets();
            !(v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                || v4.is_broadcast()
                || v4.is_documentation()
                || v4.is_multicast()
                || v4.is_unspecified()
                || octets[0] == 0
                || (octets[0] == 100 && (64..=127).contains(&octets[1]))
                || (octets[0] == 192 && octets[1] == 0 && octets[2] == 0)
                || (octets[0] == 198 && matches!(octets[1], 18 | 19))
                || octets[0] >= 240)
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_public_ip(IpAddr::V4(v4));
            }
            let segments = v6.segments();
            !(v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || v6.is_unique_local()
                || v6.is_unicast_link_local()
                || (segments[0] == 0x2001 && segments[1] == 0x0db8)
                || segments[0] == 0x2002
                || (segments[0] == 0x0064 && segments[1] == 0xff9b))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_local_and_private_hosts() {
        for host in [
            "localhost",
            "app.localhost",
            "printer.local",
            "127.0.0.1",
            "10.0.0.1",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.1.1",
            "100.64.0.1",
            "198.18.0.1",
            "0.0.0.0",
            "255.255.255.255",
            "::1",
            "fc00::1",
            "fe80::1",
            "::ffff:127.0.0.1",
        ] {
            assert!(is_blocked_hostname(host), "expected {host} to be blocked");
        }
    }

    #[test]
    fn allows_public_hosts() {
        for host in ["example.com", "8.8.8.8", "1.1.1.1", "2606:4700:4700::1111"] {
            assert!(!is_blocked_hostname(host), "expected {host} to be allowed");
        }
    }

    #[test]
    fn rejects_unsafe_fetch_urls() {
        assert!(validate_fetch_url("file:///etc/passwd").is_err());
        assert!(validate_fetch_url("http://user:pass@example.com").is_err());
        assert!(validate_fetch_url("http://127.0.0.1:8080").is_err());
        assert!(validate_fetch_url("https://example.com").is_ok());
    }
}
