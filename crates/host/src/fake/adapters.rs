use std::io;
use std::net::Ipv4Addr;

use super::FakeHost;
use crate::Adapters;
use crate::adapters::{
    Adapter, AddressSettings, ByteCounters, DnsSettings, Ipv4Interface, Ipv4Settings,
};

impl Adapters for FakeHost {
    fn computer_name(&self) -> io::Result<String> {
        Ok(self.state().computer_name.clone())
    }

    fn adapters(&self) -> io::Result<Vec<Adapter>> {
        Ok(self.state().adapters.clone())
    }

    /// Records the change and applies it to the fake adapter. Going to DHCP
    /// keeps the address, as if the server handed out the same one.
    fn set_ipv4(&self, adapter_id: &str, settings: &Ipv4Settings) -> io::Result<()> {
        let mut state = self.state();
        let adapter = find(&mut state.adapters, adapter_id)?;
        match settings.address {
            AddressSettings::Dhcp => adapter.dhcp = true,
            AddressSettings::Static { address, gateway } => {
                adapter.dhcp = false;
                adapter.addresses = vec![address];
                adapter.gateway = gateway;
            }
        }
        match &settings.dns {
            DnsSettings::Automatic => adapter.dns_automatic = true,
            DnsSettings::Manual(servers) => {
                adapter.dns_automatic = false;
                adapter.dns = servers.clone();
            }
        }
        state
            .ipv4_changes
            .push((adapter_id.to_string(), settings.clone()));
        Ok(())
    }

    fn add_ipv4_address(&self, adapter_id: &str, address: Ipv4Interface) -> io::Result<()> {
        self.fails("add_ipv4_address")?;
        let mut state = self.state();
        find(&mut state.adapters, adapter_id)?
            .addresses
            .push(address);
        Ok(())
    }

    fn remove_ipv4_address(&self, adapter_id: &str, address: Ipv4Addr) -> io::Result<()> {
        let mut state = self.state();
        let adapter = find(&mut state.adapters, adapter_id)?;
        let before = adapter.addresses.len();
        adapter.addresses.retain(|a| a.address != address);
        if adapter.addresses.len() == before {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("{address} is not on {adapter_id}"),
            ));
        }
        Ok(())
    }

    fn release_lease(&self, adapter_id: &str) -> io::Result<()> {
        self.fails("release_lease")?;
        let mut state = self.state();
        find(&mut state.adapters, adapter_id)?;
        state.releases.push(adapter_id.to_string());
        Ok(())
    }

    fn renew_lease(&self, adapter_id: &str) -> io::Result<()> {
        self.fails("renew_lease")?;
        let mut state = self.state();
        find(&mut state.adapters, adapter_id)?;
        state.renewals.push(adapter_id.to_string());
        Ok(())
    }

    fn byte_counters(&self) -> io::Result<Vec<ByteCounters>> {
        let state = self.state();
        Ok(state
            .adapters
            .iter()
            .map(|a| {
                let (received, sent) = state.counters.get(&a.id).copied().unwrap_or_default();
                ByteCounters {
                    adapter_id: a.id.clone(),
                    received,
                    sent,
                }
            })
            .collect())
    }

    fn address_answers(&self, adapter_id: &str, address: Ipv4Addr) -> io::Result<bool> {
        let mut state = self.state();
        find(&mut state.adapters, adapter_id)?;
        Ok(state.answering.contains(&address))
    }
}

fn find<'a>(adapters: &'a mut [Adapter], id: &str) -> io::Result<&'a mut Adapter> {
    adapters
        .iter_mut()
        .find(|a| a.id == id)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("no adapter {id}")))
}

impl FakeHost {
    /// Renames the PC (`LAB-PC` by default).
    pub fn set_computer_name(&self, name: &str) {
        self.state().computer_name = name.to_string();
    }

    /// Replaces the PC's adapters.
    pub fn set_adapters(&self, adapters: Vec<Adapter>) {
        self.state().adapters = adapters;
    }

    /// The adapter moved these many more bytes.
    pub fn add_traffic(&self, adapter_id: &str, received: u64, sent: u64) {
        let mut state = self.state();
        let counters = state.counters.entry(adapter_id.to_string()).or_default();
        counters.0 += received;
        counters.1 += sent;
    }

    /// The adapter's counters start again from zero (Windows restarted).
    pub fn reset_counters(&self, adapter_id: &str) {
        self.state().counters.remove(adapter_id);
    }

    /// The PC's adapters now.
    pub fn adapters_now(&self) -> Vec<Adapter> {
        self.state().adapters.clone()
    }

    /// Changes one adapter in place, as Windows would when a cable is
    /// plugged in or an address changes.
    pub fn change_adapter(&self, id: &str, change: impl FnOnce(&mut Adapter)) {
        let mut state = self.state();
        let adapter = find(&mut state.adapters, id).unwrap_or_else(|e| panic!("{e}"));
        change(adapter);
    }

    /// Other devices on the network that answer on these addresses.
    pub fn set_answering(&self, addresses: Vec<Ipv4Addr>) {
        self.state().answering = addresses;
    }

    /// Every `set_ipv4` call, in order: adapter id and settings.
    pub fn recorded_ipv4_changes(&self) -> Vec<(String, Ipv4Settings)> {
        self.state().ipv4_changes.clone()
    }

    /// The adapters whose lease was renewed, in order.
    pub fn recorded_renewals(&self) -> Vec<String> {
        self.state().renewals.clone()
    }

    /// The adapters whose lease was released, in order.
    pub fn recorded_releases(&self) -> Vec<String> {
        self.state().releases.clone()
    }
}
