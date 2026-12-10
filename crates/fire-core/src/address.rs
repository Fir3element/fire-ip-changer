//! The text a user types in the Server box, turned into what a client patch needs.

/// Port the classic clients use when the user types only a host.
pub const DEFAULT_PORT: u16 = 7171;

/// Classic clients (up to 10.x, 32-bit) log in through `host:port`; Tibia 11+ (64-bit) through an HTTP
/// login service, so the same Server box means different things depending on the client.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientFamily {
    Classic,
    Modern,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServerAddress {
    Classic { host: String, port: u16 },
    Modern { login_url: String },
}

/// Why the Server box text cannot be used. The messages are shown to the user as they are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum AddressError {
    #[error("Enter a server address.")]
    Empty,
    #[error("Enter a host name or IP address.")]
    InvalidHost,
    #[error("Port must be a number from 1 to 65535.")]
    InvalidPort,
    #[error("Tibia 10.x and older need host or host:port, not a URL.")]
    UrlNeedsModernClient,
    #[error("Tibia 11+ needs the login URL, e.g. http://host/login.php.")]
    NotALoginUrl,
    /// Clients store the address as single-byte text, so anything else could only be written as garbage.
    #[error("The server address can only use plain ASCII characters.")]
    NonAscii,
}

/// Parses the Server box for a client family. Surrounding whitespace is ignored because addresses are
/// often pasted from forum posts.
pub fn parse_server(text: &str, family: ClientFamily) -> Result<ServerAddress, AddressError> {
    let text = text.trim();
    if text.is_empty() {
        return Err(AddressError::Empty);
    }

    if !text.is_ascii() {
        return Err(AddressError::NonAscii);
    }

    let is_url = text.contains("://");
    match family {
        ClientFamily::Classic if is_url => Err(AddressError::UrlNeedsModernClient),
        ClientFamily::Classic => parse_host_port(text),
        ClientFamily::Modern if is_login_url(text) => Ok(ServerAddress::Modern {
            login_url: text.to_owned(),
        }),
        ClientFamily::Modern => Err(AddressError::NotALoginUrl),
    }
}

/// Whether the text is a server for some client family, i.e. worth keeping in the server list.
pub fn is_server_address(text: &str) -> bool {
    parse_server(text, ClientFamily::Classic).is_ok() || parse_server(text, ClientFamily::Modern).is_ok()
}

fn parse_host_port(text: &str) -> Result<ServerAddress, AddressError> {
    let (host, port) = match text.split_once(':') {
        Some((host, port)) => (host, parse_port(port)?),
        None => (text, DEFAULT_PORT),
    };
    if host.is_empty() || host.contains(|c: char| c.is_whitespace() || c == '/') {
        return Err(AddressError::InvalidHost);
    }

    Ok(ServerAddress::Classic {
        host: host.to_owned(),
        port,
    })
}

fn parse_port(text: &str) -> Result<u16, AddressError> {
    // `u16::from_str` accepts a leading '+', which nobody means in an address.
    if text.is_empty() || text.len() > 5 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(AddressError::InvalidPort);
    }

    match text.parse::<u32>() {
        Ok(port @ 1..=65535) => Ok(port as u16),
        _ => Err(AddressError::InvalidPort),
    }
}

/// Rejects URLs the client could never log in with (spaces, no host, bad port).
fn is_login_url(text: &str) -> bool {
    let Some((scheme, rest)) = text.split_once("://") else {
        return false;
    };
    if !(scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https"))
        || text.contains(char::is_whitespace)
    {
        return false;
    }

    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let (host, port) = match authority.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (authority, None),
    };
    !host.is_empty() && port.is_none_or(|port| parse_port(port).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ClientFamily::{Classic, Modern};

    #[test]
    fn host_alone_gets_default_port() {
        assert_eq!(
            parse_server("127.0.0.1", Classic),
            Ok(ServerAddress::Classic {
                host: "127.0.0.1".into(),
                port: 7171
            })
        );
    }

    #[test]
    fn host_and_port() {
        assert_eq!(
            parse_server("otserv.example.com:7172", Classic),
            Ok(ServerAddress::Classic {
                host: "otserv.example.com".into(),
                port: 7172
            })
        );
    }

    #[test]
    fn trims_surrounding_whitespace() {
        assert_eq!(
            parse_server("  host:7172\n", Classic),
            Ok(ServerAddress::Classic {
                host: "host".into(),
                port: 7172
            })
        );
    }

    #[test]
    fn rejects_bad_ports() {
        for text in ["host:0", "host:65536", "host:abc", "host:+7171", "host: 7171"] {
            assert_eq!(
                parse_server(text, Classic),
                Err(AddressError::InvalidPort),
                "{text}"
            );
        }
    }

    #[test]
    fn rejects_empty_and_extra_port_parts() {
        assert_eq!(parse_server("host:", Classic), Err(AddressError::InvalidPort));
        assert_eq!(
            parse_server("host:7171:x", Classic),
            Err(AddressError::InvalidPort)
        );
    }

    #[test]
    fn rejects_empty_and_blank_hosts() {
        assert_eq!(parse_server("   ", Classic), Err(AddressError::Empty));
        assert_eq!(parse_server(":7171", Classic), Err(AddressError::InvalidHost));
        assert_eq!(parse_server("my server", Classic), Err(AddressError::InvalidHost));
    }

    #[test]
    fn classic_rejects_urls() {
        assert_eq!(
            parse_server("http://127.0.0.1/login.php", Classic),
            Err(AddressError::UrlNeedsModernClient)
        );
    }

    #[test]
    fn modern_accepts_http_and_https_urls() {
        assert_eq!(
            parse_server("http://127.0.0.1:8080/login", Modern),
            Ok(ServerAddress::Modern {
                login_url: "http://127.0.0.1:8080/login".into()
            })
        );
        assert!(parse_server("HTTPS://Example.com/login.php", Modern).is_ok());
    }

    #[test]
    fn modern_rejects_non_urls() {
        assert_eq!(
            parse_server("127.0.0.1:7171", Modern),
            Err(AddressError::NotALoginUrl)
        );
        assert_eq!(parse_server("http://", Modern), Err(AddressError::NotALoginUrl));
        assert_eq!(
            parse_server("ftp://host/login", Modern),
            Err(AddressError::NotALoginUrl)
        );
    }

    #[test]
    fn modern_rejects_malformed_urls() {
        for text in [
            "http://host/ a b",
            "http://?x",
            "http://:8080/login",
            "http://host:abc/login",
            "http://host:/login",
            "http://host:70000/login",
        ] {
            assert_eq!(
                parse_server(text, Modern),
                Err(AddressError::NotALoginUrl),
                "{text}"
            );
        }
        assert!(parse_server("http://host:8080/login", Modern).is_ok());
        assert!(parse_server("http://host?a=1", Modern).is_ok());
    }

    #[test]
    fn rejects_non_ascii() {
        assert_eq!(
            parse_server("jo\u{e3}o.example:7171", Classic),
            Err(AddressError::NonAscii)
        );
        assert_eq!(
            parse_server("http://jo\u{e3}o.example/login", Modern),
            Err(AddressError::NonAscii)
        );
        assert_eq!(
            AddressError::NonAscii.to_string(),
            "The server address can only use plain ASCII characters."
        );
    }

    #[test]
    fn server_addresses_for_either_family() {
        for text in [
            "192.0.2.10",
            " game.example:7172 ",
            "http://game.example/login.php",
        ] {
            assert!(is_server_address(text), "{text:?}");
        }
        for text in [
            "",
            "host:",
            "host:0",
            "http://",
            "http://game.example:99999/login",
            "sérvidor.example",
        ] {
            assert!(!is_server_address(text), "{text:?}");
        }
    }
}
