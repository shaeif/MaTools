use std::collections::HashMap;
use std::io;
use std::net::Ipv4Addr;

use super::FakeHost;
use crate::adapters::{Ipv4Interface, Ipv4Settings};
use crate::sharing::SharingStatus;
use crate::{Adapters, Sharing};

/// The fake's Internet Sharing and the neighbors each adapter heard.
#[derive(Debug, Default)]
pub(super) struct Ics {
    status: SharingStatus,
    neighbors: HashMap<String, Vec<Ipv4Addr>>,
    /// How often sharing was turned on or off (a prompt each, where
    /// Windows asks).
    changes: usize,
}

impl Sharing for FakeHost {
    fn sharing_status(&self) -> io::Result<SharingStatus> {
        Ok(self.state().ics.status.clone())
    }

    fn share(&self, from: &str, to: &str, address: Ipv4Addr) -> io::Result<()> {
        self.fails("share")?;
        let mut state = self.state();
        for id in [from, to] {
            if !state.adapters.iter().any(|a| a.id == id) {
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    format!("no adapter {id}"),
                ));
            }
        }
        // Like Windows: the shared-to adapter gets the address, on a /24.
        let adapter = state.adapters.iter_mut().find(|a| a.id == to).unwrap();
        adapter.dhcp = false;
        adapter.addresses = vec![Ipv4Interface {
            address,
            prefix: 24,
        }];
        adapter.gateway = None;
        state.ics.status = SharingStatus {
            from: Some(from.into()),
            to: Some(to.into()),
        };
        state.ics.changes += 1;
        Ok(())
    }

    fn stop_sharing(&self, give_back: Option<(&str, &Ipv4Settings)>) -> io::Result<()> {
        self.fails("stop_sharing")?;
        {
            // Like Windows, the shared-to adapter keeps the shared address
            // until it is given its own back.
            let mut state = self.state();
            state.ics.status = SharingStatus::default();
            state.ics.changes += 1;
        }
        give_back.map_or(Ok(()), |(adapter, settings)| {
            self.set_ipv4(adapter, settings)
        })
    }

    fn ipv4_neighbors(&self, adapter_id: &str) -> io::Result<Vec<Ipv4Addr>> {
        Ok(self
            .state()
            .ics
            .neighbors
            .get(adapter_id)
            .cloned()
            .unwrap_or_default())
    }
}

impl FakeHost {
    /// Sharing as if turned on or off in Windows' own settings.
    pub fn set_sharing(&self, status: SharingStatus) {
        self.state().ics.status = status;
    }

    /// How often sharing was turned on or off.
    pub fn recorded_sharing_changes(&self) -> usize {
        self.state().ics.changes
    }

    /// The devices the adapter has heard from.
    pub fn set_ipv4_neighbors(&self, adapter_id: &str, neighbors: &[Ipv4Addr]) {
        self.state()
            .ics
            .neighbors
            .insert(adapter_id.into(), neighbors.to_vec());
    }
}
