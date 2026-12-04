//! Port Check: what well-known ports are for, and the datagrams that make
//! UDP services answer (a silent UDP port can't be told from a filtered
//! one, so each common service gets a request it replies to).

use crate::netbios;

/// The usual service on a port, e.g. `HTTPS` for 443.
pub fn service_name(port: u16) -> Option<&'static str> {
    Some(match port {
        20 => "FTP data",
        21 => "FTP",
        22 => "SSH",
        23 => "Telnet",
        25 => "SMTP",
        53 => "DNS",
        67 => "DHCP",
        69 => "TFTP",
        80 => "HTTP",
        110 => "POP3",
        123 => "NTP",
        135 => "RPC",
        137 => "NetBIOS name",
        138 => "NetBIOS datagram",
        139 => "NetBIOS session",
        143 => "IMAP",
        161 => "SNMP",
        162 => "SNMP trap",
        389 => "LDAP",
        443 => "HTTPS",
        445 => "SMB file sharing",
        465 => "SMTPS",
        500 => "IKE",
        514 => "Syslog",
        554 => "RTSP",
        587 => "SMTP submission",
        636 => "LDAPS",
        993 => "IMAPS",
        995 => "POP3S",
        1433 => "SQL Server",
        1723 => "PPTP",
        1883 => "MQTT",
        1900 => "SSDP",
        3306 => "MySQL",
        3389 => "Remote Desktop",
        5060 => "SIP",
        5201 => "iperf3",
        5353 => "mDNS",
        5432 => "PostgreSQL",
        5900 => "VNC",
        8080 => "HTTP alternate",
        8443 => "HTTPS alternate",
        9100 => "Printer (JetDirect)",
        _ => return None,
    })
}

/// Whether a port's page is fetched for its title, and over HTTPS.
pub fn web_port(port: u16) -> Option<bool> {
    match port {
        80 | 8000 | 8008 | 8080 | 8888 => Some(false),
        443 | 8443 => Some(true),
        _ => None,
    }
}

/// What to send to a UDP port so its service answers: a request it
/// understands, or nothing for services that have none.
pub fn udp_probe(port: u16) -> Vec<u8> {
    match port {
        // DNS: an ordinary question (home routers ignore some, like one
        // for the root servers); any answer, even an error, means a server.
        53 | 5353 => {
            let mut query = vec![0x4D, 0x54, 0x01, 0x00, 0x00, 0x01, 0, 0, 0, 0, 0, 0];
            query.extend_from_slice(b"\x07example\x03com\x00");
            query.extend_from_slice(&[0x00, 0x01, 0x00, 0x01]);
            query
        }
        // TFTP: a read request; a server answers with the file or an error.
        69 => {
            let mut request = vec![0x00, 0x01];
            request.extend_from_slice(b"matools-port-check\0octet\0");
            request
        }
        // NTP: a client request (version 3).
        123 => {
            let mut request = vec![0; 48];
            request[0] = 0x1B;
            request
        }
        137 => netbios::status_query(0x4D54),
        // SNMP: get sysDescr with the community "public".
        161 => vec![
            0x30, 0x26, 0x02, 0x01, 0x00, 0x04, 0x06, b'p', b'u', b'b', b'l', b'i', b'c', 0xA0,
            0x19, 0x02, 0x01, 0x01, 0x02, 0x01, 0x00, 0x02, 0x01, 0x00, 0x30, 0x0E, 0x30, 0x0C,
            0x06, 0x08, 0x2B, 0x06, 0x01, 0x02, 0x01, 0x01, 0x01, 0x00, 0x05, 0x00,
        ],
        // SSDP: a search for every device.
        1900 => b"M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 1\r\nST: ssdp:all\r\n\r\n".to_vec(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn well_known_ports_have_names() {
        assert_eq!(service_name(443), Some("HTTPS"));
        assert_eq!(service_name(3389), Some("Remote Desktop"));
        assert_eq!(service_name(49_999), None);
    }

    #[test]
    fn web_ports_are_fetched_over_the_right_protocol() {
        assert_eq!(web_port(80), Some(false));
        assert_eq!(web_port(8443), Some(true));
        assert_eq!(web_port(22), None);
    }

    #[test]
    fn the_dns_probe_is_one_ordinary_question() {
        let query = udp_probe(53);
        assert_eq!(&query[4..6], [0, 1], "one question");
        assert_eq!(&query[12..], b"\x07example\x03com\x00\x00\x01\x00\x01");
    }

    #[test]
    fn the_snmp_probe_lengths_add_up() {
        let request = udp_probe(161);
        assert_eq!(usize::from(request[1]) + 2, request.len());
        assert_eq!(usize::from(request[14]) + 15, request.len());
    }

    #[test]
    fn the_ntp_probe_is_a_client_request() {
        let request = udp_probe(123);
        assert_eq!(request.len(), 48);
        assert_eq!(request[0] & 0x07, 3, "mode client");
    }

    #[test]
    fn other_ports_get_an_empty_datagram() {
        assert!(udp_probe(514).is_empty());
    }
}
