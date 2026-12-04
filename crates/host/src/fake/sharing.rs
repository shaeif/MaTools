use std::collections::HashMap;
use std::io;
use std::net::Ipv4Addr;

use super::FakeHost;
use crate::Sharing;
use crate::adapters::Ipv4Interface;
use crate::sharing::{SHARED_ADDRESS, SharingStatus};

/// The fake's Internet Sharing and the neighbors each adapter heard.
#[derive(Debug, Default)]
pub(super) struct Ics {
    status: SharingStatus,
    neighbors: HashMap<String, Vec<Ipv4Addr>>,
}

impl Sharing for FakeHost {
    fn sharing_status(&self) -> io::Result<SharingStatus> {
        Ok(self.state().ics.status.clone())
    }

    fn share(&self, from: &str, to: &str) -> io::Result<()> {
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
        // Like Windows: the shared-to adapter gets 192.168.137.1.
        let adapter = state.adapters.iter_mut().find(|a| a.id == to).unwrap();
        adapter.dhcp = false;
        adapter.addresses = vec![Ipv4Interface {
            address: SHARED_ADDRESS,
            prefix: 24,
        }];
        adapter.gateway = None;
        state.ics.status = SharingStatus {
            from: Some(from.into()),
            to: Some(to.into()),
        };
        Ok(())
    }

    fn stop_sharing(&self) -> io::Result<()> {
        self.fails("stop_sharing")?;
        // Like Windows, the shared-to adapter keeps 192.168.137.1.
        self.state().ics.status = SharingStatus::default();
        Ok(())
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

    /// The devices the adapter has heard from.
    pub fn set_ipv4_neighbors(&self, adapter_id: &str, neighbors: &[Ipv4Addr]) {
        self.state()
            .ics
            .neighbors
            .insert(adapter_id.into(), neighbors.to_vec());
    }
}
