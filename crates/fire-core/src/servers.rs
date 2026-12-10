use std::collections::HashSet;

use crate::settings::ServerEntry;

/// Recent (non-favorite) servers kept; the oldest is dropped when a new one comes in.
pub const MAX_RECENTS: usize = 10;

/// Marks `address` as just used, adding it as a recent server if it is new.
pub fn record_use(servers: &mut Vec<ServerEntry>, address: &str, now: u64) {
    let address = address.trim();
    match servers.iter_mut().find(|s| s.address == address) {
        Some(entry) => entry.last_used = now,
        None => servers.push(ServerEntry {
            address: address.to_owned(),
            favorite: false,
            last_used: now,
        }),
    }

    cap_recents(servers);
}

/// Flips the favorite flag of `address` (adding it if needed) and returns the new state. Touching the star
/// counts as using the server, so one that is unstarred becomes the newest recent instead of the oldest.
pub fn toggle_favorite(servers: &mut Vec<ServerEntry>, address: &str, now: u64) -> bool {
    let address = address.trim();
    let favorite = match servers.iter_mut().find(|s| s.address == address) {
        Some(entry) => {
            entry.favorite = !entry.favorite;
            entry.last_used = now;
            entry.favorite
        }
        None => {
            servers.push(ServerEntry {
                address: address.to_owned(),
                favorite: true,
                last_used: now,
            });
            true
        }
    };
    cap_recents(servers);
    favorite
}

pub fn remove(servers: &mut Vec<ServerEntry>, address: &str) {
    let address = address.trim();
    servers.retain(|s| s.address != address);
}

/// The dropdown order: favorites, then recents, each newest first.
pub fn ordered(servers: &[ServerEntry]) -> Vec<&ServerEntry> {
    let mut sorted: Vec<&ServerEntry> = servers.iter().collect();
    sorted.sort_by(|a, b| b.favorite.cmp(&a.favorite).then(b.last_used.cmp(&a.last_used)));
    sorted
}

fn cap_recents(servers: &mut Vec<ServerEntry>) {
    let mut recents: Vec<usize> = (0..servers.len()).filter(|&i| !servers[i].favorite).collect();
    if recents.len() <= MAX_RECENTS {
        return;
    }

    // Newest first; on equal times the entry added later wins.
    recents.sort_by(|&a, &b| servers[b].last_used.cmp(&servers[a].last_used).then(b.cmp(&a)));
    let dropped: HashSet<usize> = recents[MAX_RECENTS..].iter().copied().collect();
    let mut index = 0;
    servers.retain(|_| {
        let keep = !dropped.contains(&index);
        index += 1;
        keep
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry<'a>(servers: &'a [ServerEntry], address: &str) -> &'a ServerEntry {
        servers.iter().find(|s| s.address == address).unwrap()
    }

    fn addresses(servers: &[&ServerEntry]) -> Vec<String> {
        servers.iter().map(|s| s.address.clone()).collect()
    }

    #[test]
    fn record_use_adds_and_refreshes() {
        let mut servers = Vec::new();
        record_use(&mut servers, "a", 1);
        record_use(&mut servers, "b", 2);
        record_use(&mut servers, "a", 3);
        assert_eq!(servers.len(), 2);
        assert_eq!(entry(&servers, "a").last_used, 3);
        assert!(!entry(&servers, "a").favorite);
    }

    #[test]
    fn recents_are_capped_but_favorites_kept() {
        let mut servers = Vec::new();
        toggle_favorite(&mut servers, "fav", 0);
        for i in 1..=11 {
            record_use(&mut servers, &format!("s{i}"), i);
        }
        assert_eq!(servers.iter().filter(|s| !s.favorite).count(), MAX_RECENTS);
        assert!(servers.iter().all(|s| s.address != "s1"));
        assert!(entry(&servers, "fav").favorite);
    }

    #[test]
    fn toggle_favorite_on_unknown_address_adds_it() {
        let mut servers = Vec::new();
        assert!(toggle_favorite(&mut servers, "a", 5));
        assert!(entry(&servers, "a").favorite);
        assert!(!toggle_favorite(&mut servers, "a", 6));
        assert!(!entry(&servers, "a").favorite);
    }

    #[test]
    fn unfavoriting_applies_the_recent_cap() {
        let mut servers = Vec::new();
        toggle_favorite(&mut servers, "fav", 0);
        for i in 1..=10 {
            record_use(&mut servers, &format!("s{i}"), i);
        }
        toggle_favorite(&mut servers, "fav", 11);
        assert_eq!(servers.len(), MAX_RECENTS);
    }

    #[test]
    fn unfavorited_server_stays_as_the_newest_recent() {
        let mut servers = Vec::new();
        toggle_favorite(&mut servers, "fav", 0);
        for i in 1..=10 {
            record_use(&mut servers, &format!("s{i}"), i);
        }
        toggle_favorite(&mut servers, "fav", 11);
        assert!(!entry(&servers, "fav").favorite);
        assert!(servers.iter().all(|s| s.address != "s1"));
    }

    #[test]
    fn ordered_puts_favorites_first() {
        let mut servers = Vec::new();
        record_use(&mut servers, "old", 1);
        toggle_favorite(&mut servers, "fav-old", 2);
        record_use(&mut servers, "new", 3);
        toggle_favorite(&mut servers, "fav-new", 4);
        assert_eq!(
            addresses(&ordered(&servers)),
            ["fav-new", "fav-old", "new", "old"]
        );
    }

    #[test]
    fn remove_drops_the_entry() {
        let mut servers = Vec::new();
        record_use(&mut servers, "a", 1);
        record_use(&mut servers, "b", 2);
        remove(&mut servers, " a ");
        remove(&mut servers, "unknown");
        assert_eq!(addresses(&servers.iter().collect::<Vec<_>>()), ["b"]);
    }

    #[test]
    fn addresses_match_after_trimming() {
        let mut servers = Vec::new();
        record_use(&mut servers, " a ", 1);
        record_use(&mut servers, "a", 2);
        assert_eq!(servers.len(), 1);
        assert_eq!(servers[0].address, "a");
    }
}
