//! Presets: saved, named address settings, shared by every user of the PC
//! and kept in the host's storage as the `presets` document.

use std::sync::Mutex;

use matools_protocol::ip_config::{
    DeletePresetRequest, Preset, PresetsReply, RenamePresetRequest, SavePresetRequest,
};
use matools_protocol::{ErrorReply, Event};
use serde::{Deserialize, Serialize};

use crate::Service;
use crate::tools::ip_config;

const DOCUMENT: &str = "presets";
const LONGEST_NAME: usize = 40;

/// The Presets, read from storage on first use.
#[derive(Default)]
pub(crate) struct State {
    presets: Mutex<Option<Vec<Preset>>>,
}

/// The `presets` document.
#[derive(Serialize, Deserialize)]
struct Stored {
    version: u32,
    presets: Vec<Preset>,
}

pub(crate) fn list(service: &Service) -> Result<PresetsReply, ErrorReply> {
    change(service, |_| Ok(false))
}

pub(crate) fn save(
    service: &Service,
    request: SavePresetRequest,
) -> Result<PresetsReply, ErrorReply> {
    ip_config::settings(request.address, &request.dns).map_err(|reason| ErrorReply {
        code: "invalid_settings".into(),
        detail: reason.into(),
    })?;
    change(service, |presets| {
        let name = usable_name(presets, &request.name, None)?;
        let next = presets
            .iter()
            .filter_map(|p| p.id.strip_prefix('p')?.parse::<u32>().ok())
            .max()
            .unwrap_or(0)
            + 1;
        presets.push(Preset {
            id: format!("p{next}"),
            name,
            address: request.address,
            dns: request.dns,
        });
        Ok(true)
    })
}

pub(crate) fn rename(
    service: &Service,
    request: RenamePresetRequest,
) -> Result<PresetsReply, ErrorReply> {
    change(service, |presets| {
        let name = usable_name(presets, &request.name, Some(&request.id))?;
        let preset = presets
            .iter_mut()
            .find(|p| p.id == request.id)
            .ok_or_else(|| not_found(&request.id))?;
        preset.name = name;
        Ok(true)
    })
}

pub(crate) fn delete(
    service: &Service,
    request: DeletePresetRequest,
) -> Result<PresetsReply, ErrorReply> {
    change(service, |presets| {
        let before = presets.len();
        presets.retain(|p| p.id != request.id);
        if presets.len() == before {
            return Err(not_found(&request.id));
        }
        Ok(true)
    })
}

/// Runs `edit` on the Presets; if it says it changed them, saves them and
/// tells the apps. Replies with the Presets as they are afterwards.
fn change(
    service: &Service,
    edit: impl FnOnce(&mut Vec<Preset>) -> Result<bool, ErrorReply>,
) -> Result<PresetsReply, ErrorReply> {
    let mut guard = service.presets.presets.lock().expect("presets state");
    let presets = guard.get_or_insert_with(|| load(service));
    let mut edited = presets.clone();
    if !edit(&mut edited)? {
        return Ok(PresetsReply {
            presets: presets.clone(),
        });
    }
    let document = serde_json::to_string_pretty(&Stored {
        version: 1,
        presets: edited.clone(),
    })
    .expect("presets serialise");
    service
        .host()
        .save(DOCUMENT, &document)
        .map_err(|error| ErrorReply {
            code: "save_failed".into(),
            detail: error.to_string(),
        })?;
    *presets = edited;
    let reply = PresetsReply {
        presets: presets.clone(),
    };
    service.publish(Event::IpConfigPresetsChanged(reply.clone()));
    Ok(reply)
}

fn load(service: &Service) -> Vec<Preset> {
    match service.host().load(DOCUMENT) {
        Ok(None) => Vec::new(),
        Ok(Some(document)) => match serde_json::from_str::<Stored>(&document) {
            Ok(stored) => stored.presets,
            Err(error) => {
                tracing::error!(%error, "the presets document is unreadable; starting with none");
                Vec::new()
            }
        },
        Err(error) => {
            tracing::error!(%error, "could not read the presets document; starting with none");
            Vec::new()
        }
    }
}

/// The trimmed name, unless it is empty, too long or another Preset's.
fn usable_name(
    presets: &[Preset],
    name: &str,
    renaming: Option<&str>,
) -> Result<String, ErrorReply> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > LONGEST_NAME {
        return Err(ErrorReply {
            code: "invalid_name".into(),
            detail: format!("a Preset name has 1 to {LONGEST_NAME} characters"),
        });
    }
    let taken = presets
        .iter()
        .any(|p| Some(p.id.as_str()) != renaming && p.name.to_lowercase() == name.to_lowercase());
    if taken {
        return Err(ErrorReply {
            code: "name_taken".into(),
            detail: format!("there is already a Preset called {name}"),
        });
    }
    Ok(name.to_string())
}

fn not_found(id: &str) -> ErrorReply {
    ErrorReply {
        code: "preset_not_found".into(),
        detail: format!("no Preset {id}"),
    }
}
