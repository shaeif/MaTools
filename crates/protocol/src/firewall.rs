//! Windows Firewall settings MaTools manages: Allow ping. Mirrored by
//! `app/src/widgets/toolbox/ping.ts`.

use serde::{Deserialize, Serialize};

/// Windows' network types a firewall rule applies to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetworkProfiles {
    pub domain: bool,
    pub private: bool,
    pub public: bool,
}

/// Whether this PC answers pings, and on which Network profiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PingSettings {
    /// MaTools' ping rules are in place.
    pub allowed: bool,
    /// Where pings are answered when allowed: what the rules cover, or the
    /// last choice while blocked.
    pub profiles: NetworkProfiles,
    /// Answer ICMPv6 pings too.
    pub ipv6: bool,
}
