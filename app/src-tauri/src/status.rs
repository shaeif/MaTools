//! What the widgets are told about the MaTools Service.

use matools_protocol::service::{Permission, StatusReply};
use serde::Serialize;

/// Mirrors `ServiceStatus` in `app/src/lib/service/client.ts`.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ServiceStatus {
    Connected {
        version: String,
        /// What this Windows account may have the service change.
        permission: Permission,
        /// The app runs without the service: Windows asks before changes.
        #[serde(rename = "inApp", skip_serializing_if = "std::ops::Not::not")]
        in_app: bool,
    },
    NotRunning,
    /// The service speaks another protocol version: widgets block changes.
    VersionMismatch {
        version: String,
        #[serde(rename = "appVersion")]
        app_version: String,
    },
}

/// The status for a service that answered with `reply`, as seen by an app
/// of `app_version` that speaks `app_protocol`.
pub fn from_reply(reply: StatusReply, app_version: &str, app_protocol: u32) -> ServiceStatus {
    if reply.protocol_version == app_protocol {
        ServiceStatus::Connected {
            version: reply.version,
            permission: reply.permission,
            in_app: reply.in_app,
        }
    } else {
        ServiceStatus::VersionMismatch {
            version: reply.version,
            app_version: app_version.to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(version: &str, protocol_version: u32) -> StatusReply {
        StatusReply {
            version: version.to_owned(),
            protocol_version,
            uptime_seconds: 5,
            permission: Permission::NotApproved,
            in_app: false,
        }
    }

    #[test]
    fn a_service_speaking_the_same_protocol_is_connected() {
        assert_eq!(
            from_reply(reply("0.1.3", 1), "0.1.0", 1),
            ServiceStatus::Connected {
                version: "0.1.3".into(),
                permission: Permission::NotApproved,
                in_app: false,
            }
        );
    }

    #[test]
    fn the_widgets_hear_what_this_account_may_change() {
        let status = from_reply(reply("0.2.11", 1), "0.2.11", 1);
        assert_eq!(
            serde_json::to_string(&status).unwrap(),
            r#"{"state":"connected","version":"0.2.11","permission":"not_approved"}"#
        );
    }

    #[test]
    fn the_widgets_hear_that_the_app_runs_without_the_service() {
        let reply = StatusReply {
            in_app: true,
            ..reply("0.2.13", 1)
        };
        let json = serde_json::to_value(from_reply(reply, "0.2.13", 1)).unwrap();
        assert_eq!(json["inApp"], true);
    }

    #[test]
    fn a_service_speaking_another_protocol_is_a_version_mismatch() {
        assert_eq!(
            from_reply(reply("0.9.0", 2), "1.0.0", 1),
            ServiceStatus::VersionMismatch {
                version: "0.9.0".into(),
                app_version: "1.0.0".into()
            }
        );
    }

    #[test]
    fn a_version_mismatch_reaches_the_widgets_in_their_shape() {
        let status = from_reply(reply("0.9.0", 2), "1.0.0", 1);
        assert_eq!(
            serde_json::to_string(&status).unwrap(),
            r#"{"state":"version_mismatch","version":"0.9.0","appVersion":"1.0.0"}"#
        );
    }
}
