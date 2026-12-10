//! `otserv://host/port/version` links, which server sites use to open the right client.

use crate::address::{ClientFamily, parse_server};
use crate::apply::{Outcome, launch};
use crate::client::family_of;
use crate::session::Session;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub host: String,
    pub port: u16,
    pub version: String,
}

const SCHEME: &str = "otserv://";
const INVALID: &str = "That is not a valid otserv:// link.";

pub fn parse_link(url: &str) -> Result<Link, String> {
    let url = url.trim();
    let rest = url
        .get(..SCHEME.len())
        .filter(|scheme| scheme.eq_ignore_ascii_case(SCHEME))
        .map(|_| &url[SCHEME.len()..])
        .ok_or(INVALID)?;
    let parts: Vec<&str> = rest.trim_end_matches('/').split('/').collect();
    let [host, port, version] = parts[..] else {
        return Err(INVALID.to_owned());
    };
    let port = port
        .parse::<u16>()
        .ok()
        .filter(|port| *port != 0 && !host.is_empty() && !version.is_empty());
    let port = port.ok_or(INVALID)?;
    Ok(Link {
        host: host.to_owned(),
        port,
        version: version.to_owned(),
    })
}

/// Launches the link's client version pointed at its server. Tibia 11+ needs a login URL, which a link
/// cannot carry, so it uses the user's favorite URL on the same host.
pub fn open_link(session: &Session, url: &str) -> Result<Outcome, String> {
    let link = parse_link(url)?;
    let version = &link.version;
    let client = session
        .client(version)
        .ok_or_else(|| format!("Tibia {version} is not in your client list. Add it in Settings."))?;
    let server = match family_of(&client.path) {
        Ok(ClientFamily::Modern) => favorite_url_for(session, &link.host).ok_or_else(|| {
            format!(
                "Add a favorite login URL for {} to open this link with Tibia {version}.",
                link.host
            )
        })?,
        _ => format!("{}:{}", link.host, link.port),
    };
    launch(client, &server, &session.settings().options, session.appdata()).map_err(|error| error.to_string())
}

fn favorite_url_for(session: &Session, host: &str) -> Option<String> {
    session
        .settings()
        .servers
        .iter()
        .filter(|server| server.favorite && parse_server(&server.address, ClientFamily::Modern).is_ok())
        .find(|server| url_host(&server.address).is_some_and(|h| h.eq_ignore_ascii_case(host)))
        .map(|server| server.address.clone())
}

fn url_host(url: &str) -> Option<&str> {
    let (_, rest) = url.split_once("://")?;
    rest.split(['/', ':', '?', '#']).next()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::fake_exe;
    use tempfile::tempdir;

    #[test]
    fn parses_links() {
        let expected = Link {
            host: "127.0.0.1".into(),
            port: 7172,
            version: "8.60".into(),
        };
        assert_eq!(parse_link("otserv://127.0.0.1/7172/8.60"), Ok(expected.clone()));
        assert_eq!(parse_link("OTSERV://127.0.0.1/7172/8.60/"), Ok(expected));
    }

    #[test]
    fn rejects_bad_links() {
        for url in [
            "otserv://host/7172",
            "otserv://host/port/8.60",
            "otserv:///7172/8.60",
            "http://host/7172/8.60",
            "otserv://host/0/8.60",
        ] {
            assert_eq!(parse_link(url), Err(INVALID.to_string()), "{url}");
        }
    }

    #[test]
    fn unregistered_version_is_named() {
        let (exe_dir, local, roaming) = (tempdir().unwrap(), tempdir().unwrap(), tempdir().unwrap());
        let session = Session::open(exe_dir.path(), local.path(), roaming.path().to_path_buf());
        assert_eq!(
            open_link(&session, "otserv://127.0.0.1/7172/8.60").unwrap_err(),
            "Tibia 8.60 is not in your client list. Add it in Settings."
        );
    }

    #[test]
    fn modern_link_needs_a_favorite_url() {
        let (exe_dir, local, roaming) = (tempdir().unwrap(), tempdir().unwrap(), tempdir().unwrap());
        let mut session = Session::open(exe_dir.path(), local.path(), roaming.path().to_path_buf());
        session
            .add_client("15.33", &fake_exe(roaming.path(), "client.exe", 0x8664))
            .unwrap();
        session.toggle_favorite("http://other.example/login");
        assert_eq!(
            open_link(&session, "otserv://game.example/7171/15.33").unwrap_err(),
            "Add a favorite login URL for game.example to open this link with Tibia 15.33."
        );
        session.toggle_favorite("http://game.example:8080/login.php");
        assert_eq!(
            favorite_url_for(&session, "GAME.example").as_deref(),
            Some("http://game.example:8080/login.php")
        );
    }
}
