//! How many clients the File Server takes at once, so that nobody on the
//! network can use up the PC's memory by starting transfers or connections
//! and leaving them.

use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::sync::{Arc, Mutex};

/// Transfers or connections at once, from everyone together.
pub(super) const MOST: usize = 256;
/// And from one address. Browsers open several.
pub(super) const MOST_EACH: usize = 32;

#[derive(Clone, Default)]
pub(super) struct Places(Arc<Mutex<HashMap<Ipv4Addr, usize>>>);

/// One client's place, free again when dropped.
pub(super) struct Place {
    places: Places,
    client: Ipv4Addr,
}

impl Places {
    /// A place for `client`, unless all, or all of its own, are taken.
    pub(super) fn take(&self, client: Ipv4Addr) -> Option<Place> {
        let mut taken = self.0.lock().expect("places");
        if taken.values().sum::<usize>() >= MOST
            || taken.get(&client).is_some_and(|&own| own >= MOST_EACH)
        {
            return None;
        }
        *taken.entry(client).or_default() += 1;
        Some(Place {
            places: self.clone(),
            client,
        })
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let mut taken = self.places.0.lock().expect("places");
        if let Some(own) = taken.get_mut(&self.client) {
            *own -= 1;
            if *own == 0 {
                taken.remove(&self.client);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_client_cannot_take_every_place_and_places_come_free() {
        let places = Places::default();
        let greedy = Ipv4Addr::new(192, 168, 50, 20);
        let mut held: Vec<_> = (0..MOST_EACH)
            .map(|_| places.take(greedy).unwrap())
            .collect();

        assert!(places.take(greedy).is_none());
        assert!(places.take(Ipv4Addr::new(192, 168, 50, 21)).is_some());
        held.pop();
        assert!(places.take(greedy).is_some());
    }

    #[test]
    fn there_is_a_limit_for_everyone_together() {
        let places = Places::default();
        let held: Vec<_> = (0..MOST)
            .map(|n| places.take(Ipv4Addr::from(n as u32)).unwrap())
            .collect();

        assert!(places.take(Ipv4Addr::new(10, 0, 0, 1)).is_none());
        drop(held);
        assert!(places.take(Ipv4Addr::new(10, 0, 0, 1)).is_some());
    }
}
