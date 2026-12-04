use std::collections::HashMap;
use std::io;

use matools_netlogic::wifi::{ProfileKey, channel_width, profile_key};
use windows::Win32::Foundation::{ERROR_SUCCESS, HANDLE};
use windows::Win32::NetworkManagement::WiFi::{
    DOT11_AUTH_ALGO_80211_OPEN, DOT11_AUTH_ALGO_80211_SHARED_KEY, DOT11_AUTH_ALGO_OWE,
    DOT11_AUTH_ALGO_RSNA, DOT11_AUTH_ALGO_RSNA_PSK, DOT11_AUTH_ALGO_WPA, DOT11_AUTH_ALGO_WPA_PSK,
    DOT11_AUTH_ALGO_WPA3, DOT11_AUTH_ALGO_WPA3_ENT, DOT11_AUTH_ALGO_WPA3_SAE, DOT11_AUTH_ALGORITHM,
    DOT11_PHY_TYPE, DOT11_SSID, WLAN_AVAILABLE_NETWORK_LIST, WLAN_BSS_LIST,
    WLAN_CONNECTION_ATTRIBUTES, WLAN_INTERFACE_INFO_LIST, WLAN_PROFILE_GET_PLAINTEXT_KEY,
    WlanCloseHandle, WlanDisconnect, WlanEnumInterfaces, WlanFreeMemory,
    WlanGetAvailableNetworkList, WlanGetNetworkBssList, WlanGetProfile, WlanOpenHandle,
    WlanQueryInterface, WlanScan, dot11_BSS_type_any, dot11_phy_type_eht, dot11_phy_type_he,
    dot11_phy_type_ht, dot11_phy_type_vht, wlan_interface_state_connected,
    wlan_intf_opcode_current_connection,
};
use windows::core::{GUID, PCWSTR, PWSTR};

use super::WindowsHost;
use crate::wifi::{Wifi, WifiBss, WifiLink, WifiSecurity, WifiStatus};

impl Wifi for WindowsHost {
    fn wifi_status(&self) -> io::Result<Option<WifiStatus>> {
        let client = Client::open()?;
        let Some((guid, adapter)) = client.first_interface()? else {
            return Ok(None);
        };
        Ok(Some(WifiStatus {
            adapter,
            link: client.connection(&guid)?,
        }))
    }

    fn wifi_networks(&self) -> io::Result<Vec<WifiBss>> {
        let client = Client::open()?;
        let Some((guid, _)) = client.first_interface()? else {
            return Ok(Vec::new());
        };
        let security = client.security_by_ssid(&guid)?;
        client.bss_list(&guid, &security)
    }

    fn wifi_scan(&self) -> io::Result<()> {
        let client = Client::open()?;
        let Some((guid, _)) = client.first_interface()? else {
            return Ok(());
        };
        check(unsafe { WlanScan(client.0, &guid, None, None, None) })
    }

    fn wifi_key(&self, profile: &str) -> io::Result<Option<String>> {
        let client = Client::open()?;
        let Some((guid, _)) = client.first_interface()? else {
            return Err(io::Error::new(io::ErrorKind::NotFound, "no Wi-Fi adapter"));
        };
        let name: Vec<u16> = profile.encode_utf16().chain([0]).collect();
        let mut xml = PWSTR::null();
        let mut flags = WLAN_PROFILE_GET_PLAINTEXT_KEY;
        check(unsafe {
            WlanGetProfile(
                client.0,
                &guid,
                PCWSTR(name.as_ptr()),
                None,
                &mut xml,
                Some(&mut flags),
                None,
            )
        })?;
        let text = unsafe { xml.to_string() };
        unsafe { WlanFreeMemory(xml.0 as _) };
        match profile_key(&text.map_err(io::Error::other)?) {
            ProfileKey::None => Ok(None),
            ProfileKey::Plain(key) => Ok(Some(key)),
            ProfileKey::Protected => Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Windows only reveals saved keys to administrators",
            )),
        }
    }

    fn wifi_disconnect(&self) -> io::Result<()> {
        let client = Client::open()?;
        let Some((guid, _)) = client.first_interface()? else {
            return Ok(());
        };
        check(unsafe { WlanDisconnect(client.0, &guid, None) })
    }
}

/// A WLAN API session, closed when dropped.
struct Client(HANDLE);

impl Client {
    fn open() -> io::Result<Self> {
        let mut version = 0;
        let mut handle = HANDLE::default();
        check(unsafe { WlanOpenHandle(2, None, &mut version, &mut handle) })?;
        Ok(Client(handle))
    }

    /// The first Wi-Fi adapter: its GUID and description.
    fn first_interface(&self) -> io::Result<Option<(GUID, String)>> {
        let mut list: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
        check(unsafe { WlanEnumInterfaces(self.0, None, &mut list) })?;
        let first = unsafe {
            let count = (*list).dwNumberOfItems as usize;
            let items = std::slice::from_raw_parts((*list).InterfaceInfo.as_ptr(), count);
            items
                .first()
                .map(|i| (i.InterfaceGuid, wide(&i.strInterfaceDescription)))
        };
        unsafe { WlanFreeMemory(list as _) };
        Ok(first)
    }

    fn connection(&self, guid: &GUID) -> io::Result<Option<WifiLink>> {
        let mut size = 0;
        let mut data: *mut core::ffi::c_void = std::ptr::null_mut();
        let status = unsafe {
            WlanQueryInterface(
                self.0,
                guid,
                wlan_intf_opcode_current_connection,
                None,
                &mut size,
                &mut data,
                None,
            )
        };
        // Not connected: Windows refuses the query.
        if status != ERROR_SUCCESS.0 {
            return Ok(None);
        }
        let link = unsafe {
            let attributes = &*(data as *const WLAN_CONNECTION_ATTRIBUTES);
            let association = &attributes.wlanAssociationAttributes;
            (attributes.isState == wlan_interface_state_connected).then(|| WifiLink {
                ssid: ssid(&association.dot11Ssid),
                profile: wide(&attributes.strProfileName),
                bssid: association.dot11Bssid,
                signal: percent(association.wlanSignalQuality),
                rx_kbps: association.ulRxRate,
                security: if attributes.wlanSecurityAttributes.bSecurityEnabled.as_bool() {
                    security(attributes.wlanSecurityAttributes.dot11AuthAlgorithm)
                } else {
                    WifiSecurity::Open
                },
                generation: generation(association.dot11PhyType),
            })
        };
        unsafe { WlanFreeMemory(data as _) };
        Ok(link)
    }

    /// The security of each network Windows lists, by SSID.
    fn security_by_ssid(&self, guid: &GUID) -> io::Result<HashMap<String, WifiSecurity>> {
        let mut list: *mut WLAN_AVAILABLE_NETWORK_LIST = std::ptr::null_mut();
        check(unsafe { WlanGetAvailableNetworkList(self.0, guid, 0, None, &mut list) })?;
        let found = unsafe {
            let count = (*list).dwNumberOfItems as usize;
            std::slice::from_raw_parts((*list).Network.as_ptr(), count)
                .iter()
                .map(|n| {
                    let kind = if n.bSecurityEnabled.as_bool() {
                        security(n.dot11DefaultAuthAlgorithm)
                    } else {
                        WifiSecurity::Open
                    };
                    (ssid(&n.dot11Ssid), kind)
                })
                .collect()
        };
        unsafe { WlanFreeMemory(list as _) };
        Ok(found)
    }

    fn bss_list(
        &self,
        guid: &GUID,
        security: &HashMap<String, WifiSecurity>,
    ) -> io::Result<Vec<WifiBss>> {
        let mut list: *mut WLAN_BSS_LIST = std::ptr::null_mut();
        check(unsafe {
            WlanGetNetworkBssList(
                self.0,
                guid,
                None,
                dot11_BSS_type_any,
                false,
                None,
                &mut list,
            )
        })?;
        let heard = unsafe {
            let count = (*list).dwNumberOfItems as usize;
            std::slice::from_raw_parts((*list).wlanBssEntries.as_ptr(), count)
                .iter()
                .map(|entry| {
                    let elements = std::slice::from_raw_parts(
                        (entry as *const _ as *const u8).add(entry.ulIeOffset as usize),
                        entry.ulIeSize as usize,
                    );
                    let name = ssid(&entry.dot11Ssid);
                    WifiBss {
                        security: security.get(&name).copied(),
                        ssid: name,
                        bssid: entry.dot11Bssid,
                        signal: percent(entry.uLinkQuality),
                        frequency_mhz: entry.ulChCenterFrequency / 1000,
                        width_mhz: channel_width(elements),
                    }
                })
                .collect()
        };
        unsafe { WlanFreeMemory(list as _) };
        Ok(heard)
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        unsafe { WlanCloseHandle(self.0, None) };
    }
}

fn check(status: u32) -> io::Result<()> {
    if status == ERROR_SUCCESS.0 {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(status as i32))
    }
}

fn wide(text: &[u16]) -> String {
    let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
    String::from_utf16_lossy(&text[..end])
}

fn ssid(ssid: &DOT11_SSID) -> String {
    let length = (ssid.uSSIDLength as usize).min(ssid.ucSSID.len());
    String::from_utf8_lossy(&ssid.ucSSID[..length]).into_owned()
}

fn percent(quality: u32) -> u8 {
    quality.min(100) as u8
}

fn security(algorithm: DOT11_AUTH_ALGORITHM) -> WifiSecurity {
    match algorithm {
        DOT11_AUTH_ALGO_80211_OPEN => WifiSecurity::Open,
        DOT11_AUTH_ALGO_80211_SHARED_KEY => WifiSecurity::Wep,
        DOT11_AUTH_ALGO_WPA => WifiSecurity::WpaEnterprise,
        DOT11_AUTH_ALGO_WPA_PSK => WifiSecurity::WpaPersonal,
        DOT11_AUTH_ALGO_RSNA => WifiSecurity::Wpa2Enterprise,
        DOT11_AUTH_ALGO_RSNA_PSK => WifiSecurity::Wpa2Personal,
        DOT11_AUTH_ALGO_WPA3 | DOT11_AUTH_ALGO_WPA3_ENT => WifiSecurity::Wpa3Enterprise,
        DOT11_AUTH_ALGO_WPA3_SAE => WifiSecurity::Wpa3Personal,
        DOT11_AUTH_ALGO_OWE => WifiSecurity::EnhancedOpen,
        _ => WifiSecurity::Other,
    }
}

fn generation(phy: DOT11_PHY_TYPE) -> Option<u8> {
    [
        (dot11_phy_type_ht, 4),
        (dot11_phy_type_vht, 5),
        (dot11_phy_type_he, 6),
        (dot11_phy_type_eht, 7),
    ]
    .into_iter()
    .find_map(|(kind, generation)| (kind == phy).then_some(generation))
}
