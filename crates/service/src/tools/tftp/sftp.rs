//! SFTP: the File Server over SSH on TCP 22. Clients sign in with a
//! password (or with none, when anyone may sign in); there is no shell,
//! only the `sftp` subsystem.
//!
//! The server's keys (Ed25519, and RSA for older devices) are made once and
//! saved in the `sftp-host-keys` document, so clients see the same
//! fingerprint every time. Older algorithms (SHA-1 key exchange and MACs,
//! CBC ciphers) are offered last, for switches and routers that know
//! nothing newer.

use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};

use matools_host::files::FolderEntry;
use matools_host::sockets::TcpListener;
use matools_host::{Host, NewFile};
use matools_netlogic::ftp;
use matools_protocol::tftp::{TftpSettings, Transfer, TransferDirection};
use russh::keys::ssh_key::{LineEnding, private::KeypairData, private::RsaKeypair};
use russh::keys::{Algorithm, HashAlg, PrivateKey};
use russh::server::{Auth, Msg, Session};
use russh::{Channel, ChannelId, MethodKind, MethodSet};
use russh_sftp::protocol::{
    Attrs, Data, File, FileAttributes, Handle, Name, OpenFlags, SftpHandle, SftpString, Status,
    StatusCode, Version,
};
use russh_sftp::server::StatusReply;
use serde::{Deserialize, Serialize};
use tokio::task::JoinSet;

use super::{PROGRESS_EVERY, Serving, read_full, signs_in};

const KEYS_DOCUMENT: &str = "sftp-host-keys";
/// RSA keys are made this big.
const RSA_BITS: usize = 3072;
/// A client that sends nothing for this long is signed off.
const IDLE: Duration = Duration::from_secs(300);
/// The most read in one go (clients ask for 32–256 KiB).
const LARGEST_READ: u32 = 256 * 1024;

#[derive(Serialize, Deserialize)]
struct KeysDocument {
    version: u32,
    /// OpenSSH private keys, the one clients show first.
    keys: Vec<String>,
}

/// The saved keys, made and saved first if there are none.
pub(super) fn host_keys(host: &dyn Host) -> io::Result<Vec<PrivateKey>> {
    if let Some(keys) = saved_keys(host) {
        return Ok(keys);
    }
    tracing::info!("making the SFTP keys");
    let mut rng = rand::rng();
    let ed25519 = PrivateKey::random(&mut rng, Algorithm::Ed25519).map_err(io::Error::other)?;
    let rsa = RsaKeypair::random(&mut rng, RSA_BITS).map_err(io::Error::other)?;
    let rsa = PrivateKey::new(KeypairData::from(rsa), "").map_err(io::Error::other)?;
    let keys = vec![ed25519, rsa];
    let document = KeysDocument {
        version: 1,
        keys: keys
            .iter()
            .map(|key| key.to_openssh(LineEnding::LF).map(|text| text.to_string()))
            .collect::<Result<_, _>>()
            .map_err(io::Error::other)?,
    };
    host.save(
        KEYS_DOCUMENT,
        &serde_json::to_string_pretty(&document).expect("keys serialise"),
    )?;
    Ok(keys)
}

fn saved_keys(host: &dyn Host) -> Option<Vec<PrivateKey>> {
    let document = host.load(KEYS_DOCUMENT).ok()??;
    let document: KeysDocument = serde_json::from_str(&document).ok()?;
    let keys: Vec<PrivateKey> = document
        .keys
        .iter()
        .map(PrivateKey::from_openssh)
        .collect::<Result<_, _>>()
        .ok()?;
    (!keys.is_empty()).then_some(keys)
}

/// `SHA256:…` of the key clients show first.
pub(super) fn fingerprint(keys: &[PrivateKey]) -> String {
    keys[0]
        .public_key()
        .fingerprint(HashAlg::Sha256)
        .to_string()
}

/// The fingerprint of the saved keys, if they have been made.
pub(super) fn saved_fingerprint(host: &dyn Host) -> Option<String> {
    saved_keys(host).map(|keys| fingerprint(&keys))
}

/// What the server offers: russh's choices, then older ones.
fn config(keys: Vec<PrivateKey>) -> russh::server::Config {
    let defaults = russh::Preferred::default();
    let mut kex = defaults.kex.to_vec();
    // Before the extension markers, which must come last.
    let at = kex
        .iter()
        .position(|name| {
            name.as_ref().starts_with("ext-info") || name.as_ref().starts_with("kex-strict")
        })
        .unwrap_or(kex.len());
    kex.insert(at, russh::kex::DH_G14_SHA1);
    let mut cipher = defaults.cipher.to_vec();
    cipher.extend([russh::cipher::AES_256_CBC, russh::cipher::AES_128_CBC]);
    let mut mac = defaults.mac.to_vec();
    mac.push(russh::mac::HMAC_SHA1);
    russh::server::Config {
        server_id: russh::SshId::Standard("SSH-2.0-MaTools_File_Server".into()),
        methods: MethodSet::from(&[MethodKind::Password][..]),
        auth_rejection_time: Duration::from_secs(1),
        auth_rejection_time_initial: Some(Duration::ZERO),
        keys,
        inactivity_timeout: Some(IDLE),
        nodelay: true,
        preferred: russh::Preferred {
            kex: kex.into(),
            cipher: cipher.into(),
            mac: mac.into(),
            ..defaults
        },
        ..Default::default()
    }
}

/// Takes clients on port 22.
pub(super) async fn serve(
    listener: Box<dyn TcpListener>,
    keys: Vec<PrivateKey>,
    serving: Serving,
) -> io::Result<()> {
    let config = Arc::new(config(keys));
    // Dropped (ending every session) when the server stops.
    let mut sessions = JoinSet::new();
    loop {
        let (stream, from) = match listener.accept().await {
            Ok(accepted) => accepted,
            Err(error) => {
                tracing::debug!(%error, "SFTP accept failed");
                tokio::time::sleep(Duration::from_millis(50)).await;
                continue;
            }
        };
        while sessions.try_join_next().is_some() {}
        let SocketAddr::V4(from) = from else {
            continue;
        };
        tracing::info!(%from, "SFTP client connected");
        let handler = Ssh {
            serving: serving.clone(),
            client: *from.ip(),
            channels: HashMap::new(),
        };
        let config = config.clone();
        sessions.spawn(async move {
            match russh::server::run_stream(config, stream, handler).await {
                Ok(session) => {
                    if let Err(error) = session.await {
                        tracing::debug!(%error, %from, "SFTP session ended by an error");
                    }
                }
                Err(error) => tracing::info!(%error, %from, "SFTP connection refused"),
            }
            tracing::info!(%from, "SFTP client gone");
        });
    }
}

/// One SSH connection: sign-in, then the `sftp` subsystem.
struct Ssh {
    serving: Serving,
    client: Ipv4Addr,
    /// Sessions opened but not yet given a subsystem.
    channels: HashMap<ChannelId, Channel<Msg>>,
}

impl Ssh {
    fn may_sign_in(&self, user: &str, password: &str) -> bool {
        self.serving
            .settings()
            .is_some_and(|settings| signs_in(&settings, user, password))
    }
}

impl russh::server::Handler for Ssh {
    type Error = russh::Error;

    /// Without a password: only when anyone may sign in.
    async fn auth_none(&mut self, user: &str) -> Result<Auth, Self::Error> {
        let anyone = self
            .serving
            .settings()
            .is_some_and(|settings| settings.user_name.is_empty());
        if anyone {
            tracing::info!(client = %self.client, %user, "SFTP sign-in");
            return Ok(Auth::Accept);
        }
        Ok(Auth::Reject {
            proceed_with_methods: Some(MethodSet::from(&[MethodKind::Password][..])),
            partial_success: false,
        })
    }

    async fn auth_password(&mut self, user: &str, password: &str) -> Result<Auth, Self::Error> {
        if self.may_sign_in(user, password) {
            tracing::info!(client = %self.client, %user, "SFTP sign-in");
            return Ok(Auth::Accept);
        }
        tracing::info!(client = %self.client, %user, "SFTP sign-in refused");
        Ok(Auth::Reject {
            proceed_with_methods: None,
            partial_success: false,
        })
    }

    async fn channel_open_session(
        &mut self,
        channel: Channel<Msg>,
        reply: russh::server::ChannelOpenHandle,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        self.channels.insert(channel.id(), channel);
        reply.accept().await;
        Ok(())
    }

    async fn subsystem_request(
        &mut self,
        channel: ChannelId,
        name: &str,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        match self.channels.remove(&channel) {
            Some(opened) if name == "sftp" => {
                session.channel_success(channel)?;
                let files = Sftp {
                    serving: self.serving.clone(),
                    client: self.client,
                    open: HashMap::new(),
                    last_handle: 0,
                };
                russh_sftp::server::run(opened.into_stream(), files).await;
            }
            _ => session.channel_failure(channel)?,
        }
        Ok(())
    }

    async fn channel_eof(
        &mut self,
        channel: ChannelId,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        session.close(channel)?;
        Ok(())
    }
}

/// A file or folder the client has open.
enum Open {
    Reading {
        parts: Vec<String>,
        reader: Box<dyn Read + Send>,
        position: u64,
        record: Transfer,
        last_report: tokio::time::Instant,
    },
    Writing {
        writer: Box<dyn NewFile>,
        record: Transfer,
        last_report: tokio::time::Instant,
    },
    /// Its entries until they have been sent.
    Listing(Option<Vec<FolderEntry>>),
}

/// The `sftp` subsystem of one connection.
struct Sftp {
    serving: Serving,
    client: Ipv4Addr,
    open: HashMap<Vec<u8>, Open>,
    last_handle: u64,
}

fn status(code: StatusCode, message: &str) -> StatusReply {
    code.with_message(message)
}

fn ok(id: u32) -> Status {
    Status {
        id,
        status_code: StatusCode::Ok,
        error_message: "Ok".into(),
        language_tag: "en-US".into(),
    }
}

fn from_io(error: &io::Error) -> StatusReply {
    match error.kind() {
        io::ErrorKind::NotFound => status(StatusCode::NoSuchFile, "No such file or folder"),
        io::ErrorKind::PermissionDenied => status(StatusCode::PermissionDenied, "Not allowed"),
        io::ErrorKind::AlreadyExists => {
            status(StatusCode::Failure, "Something already has that name")
        }
        _ => status(StatusCode::Failure, &error.to_string()),
    }
}

fn attributes(entry: &FolderEntry) -> FileAttributes {
    let mtime = entry
        .modified
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as u32);
    let mut attrs = FileAttributes {
        size: Some(entry.size),
        uid: Some(0),
        gid: Some(0),
        permissions: Some(if entry.folder { 0o755 } else { 0o644 }),
        atime: Some(mtime),
        mtime: Some(mtime),
        ..Default::default()
    };
    attrs.set_dir(entry.folder);
    attrs.set_regular(!entry.folder);
    attrs
}

impl Sftp {
    fn settings(&self) -> Result<TftpSettings, StatusReply> {
        self.serving
            .settings()
            .ok_or_else(|| status(StatusCode::Failure, "The File Server has no settings"))
    }

    fn resolve(path: &SftpString) -> Result<Vec<String>, StatusReply> {
        ftp::resolve(&[], path)
            .ok_or_else(|| status(StatusCode::PermissionDenied, "That name isn't allowed"))
    }

    fn handle(&mut self, open: Open) -> SftpHandle {
        self.last_handle += 1;
        let handle = self.last_handle.to_string().into_bytes();
        self.open.insert(handle.clone(), open);
        SftpHandle::from(handle)
    }

    /// The file or folder at `parts`.
    fn entry(&self, settings: &TftpSettings, parts: &[String]) -> Result<FolderEntry, StatusReply> {
        let root = Path::new(&settings.root);
        let Some((name, folder)) = parts.split_last() else {
            return Ok(FolderEntry {
                name: "/".into(),
                folder: true,
                size: 0,
                modified: self.serving.host.now(),
            });
        };
        self.serving
            .host
            .list_folder(root, folder)
            .map_err(|e| from_io(&e))?
            .into_iter()
            .find(|e| e.name.eq_ignore_ascii_case(name))
            .ok_or_else(|| status(StatusCode::NoSuchFile, "No such file or folder"))
    }

    fn stat(&self, id: u32, path: &SftpString) -> Result<Attrs, StatusReply> {
        let settings = self.settings()?;
        let parts = Self::resolve(path)?;
        let entry = self.entry(&settings, &parts)?;
        Ok(Attrs {
            id,
            attrs: attributes(&entry),
        })
    }

    fn open_for_reading(
        &mut self,
        settings: &TftpSettings,
        parts: Vec<String>,
    ) -> Result<SftpHandle, StatusReply> {
        let root = Path::new(&settings.root);
        let (reader, size) = self
            .serving
            .host
            .open_file(root, &parts)
            .map_err(|e| from_io(&e))?;
        let mut record =
            self.serving
                .new_transfer(self.client, parts.join("/"), TransferDirection::Download);
        record.size = Some(size);
        self.serving.report(&record);
        Ok(self.handle(Open::Reading {
            parts,
            reader,
            position: 0,
            record,
            last_report: tokio::time::Instant::now(),
        }))
    }

    fn open_for_writing(
        &mut self,
        settings: &TftpSettings,
        parts: Vec<String>,
        flags: OpenFlags,
    ) -> Result<SftpHandle, StatusReply> {
        if !settings.allow_uploads {
            return Err(status(
                StatusCode::PermissionDenied,
                "Uploads are turned off",
            ));
        }
        if flags.contains(OpenFlags::APPEND) {
            return Err(status(
                StatusCode::OpUnsupported,
                "Adding to a file isn't supported",
            ));
        }
        let overwrite = settings.allow_overwrite && !flags.contains(OpenFlags::EXCLUDE);
        let root = Path::new(&settings.root);
        let writer = self
            .serving
            .host
            .create_file(root, &parts, overwrite)
            .map_err(|e| match e.kind() {
                io::ErrorKind::AlreadyExists => {
                    status(StatusCode::Failure, "The file already exists")
                }
                _ => from_io(&e),
            })?;
        let record =
            self.serving
                .new_transfer(self.client, parts.join("/"), TransferDirection::Upload);
        self.serving.report(&record);
        Ok(self.handle(Open::Writing {
            writer,
            record,
            last_report: tokio::time::Instant::now(),
        }))
    }
}

impl russh_sftp::server::Handler for Sftp {
    type Error = StatusReply;

    fn unimplemented(&self) -> Self::Error {
        status(StatusCode::OpUnsupported, "Not supported")
    }

    async fn init(
        &mut self,
        _version: u32,
        _extensions: HashMap<String, String>,
    ) -> Result<Version, Self::Error> {
        Ok(Version::new())
    }

    async fn realpath(&mut self, id: u32, path: SftpString) -> Result<Name, Self::Error> {
        let parts = Self::resolve(&path)?;
        Ok(Name {
            id,
            files: vec![File::dummy(ftp::display(&parts))],
        })
    }

    async fn stat(&mut self, id: u32, path: SftpString) -> Result<Attrs, Self::Error> {
        Sftp::stat(self, id, &path)
    }

    async fn lstat(&mut self, id: u32, path: SftpString) -> Result<Attrs, Self::Error> {
        Sftp::stat(self, id, &path)
    }

    async fn fstat(&mut self, id: u32, handle: SftpHandle) -> Result<Attrs, Self::Error> {
        let size = match self.open.get(handle.as_bytes()) {
            Some(Open::Reading { record, .. } | Open::Writing { record, .. }) => {
                record.size.unwrap_or(record.transferred)
            }
            Some(Open::Listing(_)) => 0,
            None => return Err(status(StatusCode::Failure, "Not open")),
        };
        let attrs = FileAttributes {
            size: Some(size),
            permissions: Some(0o644),
            ..Default::default()
        };
        Ok(Attrs { id, attrs })
    }

    async fn setstat(
        &mut self,
        id: u32,
        _path: SftpString,
        _attrs: FileAttributes,
    ) -> Result<Status, Self::Error> {
        // Times and permissions aren't kept; saying so would stop uploads.
        Ok(ok(id))
    }

    async fn fsetstat(
        &mut self,
        id: u32,
        _handle: SftpHandle,
        _attrs: FileAttributes,
    ) -> Result<Status, Self::Error> {
        Ok(ok(id))
    }

    async fn opendir(&mut self, id: u32, path: SftpString) -> Result<Handle, Self::Error> {
        let settings = self.settings()?;
        let parts = Self::resolve(&path)?;
        let mut entries = self
            .serving
            .host
            .list_folder(Path::new(&settings.root), &parts)
            .map_err(|e| from_io(&e))?;
        entries.sort_by(|a, b| b.folder.cmp(&a.folder).then_with(|| a.name.cmp(&b.name)));
        let handle = self.handle(Open::Listing(Some(entries)));
        Ok(Handle { id, handle })
    }

    async fn readdir(&mut self, id: u32, handle: SftpHandle) -> Result<Name, Self::Error> {
        let now = self.serving.host.now();
        match self.open.get_mut(handle.as_bytes()) {
            Some(Open::Listing(entries)) => match entries.take() {
                Some(entries) => Ok(Name {
                    id,
                    files: entries
                        .iter()
                        .map(|entry| {
                            let line = ftp::list_line(
                                &ftp::Entry {
                                    name: entry.name.clone(),
                                    folder: entry.folder,
                                    size: entry.size,
                                    modified: entry.modified,
                                },
                                now,
                            );
                            File {
                                filename: SftpString::from(entry.name.clone()),
                                longname: line,
                                attrs: attributes(entry),
                            }
                        })
                        .collect(),
                }),
                None => Err(status(StatusCode::Eof, "End of the folder")),
            },
            _ => Err(status(StatusCode::Failure, "Not an open folder")),
        }
    }

    async fn open(
        &mut self,
        id: u32,
        filename: SftpString,
        pflags: OpenFlags,
        _attrs: FileAttributes,
    ) -> Result<Handle, Self::Error> {
        let settings = self.settings()?;
        let parts = Self::resolve(&filename)?;
        if parts.is_empty() {
            return Err(status(StatusCode::Failure, "That is a folder"));
        }
        let handle =
            if pflags.intersects(OpenFlags::WRITE | OpenFlags::CREATE | OpenFlags::TRUNCATE) {
                self.open_for_writing(&settings, parts, pflags)?
            } else {
                self.open_for_reading(&settings, parts)?
            };
        Ok(Handle { id, handle })
    }

    async fn read(
        &mut self,
        id: u32,
        handle: SftpHandle,
        offset: u64,
        len: u32,
    ) -> Result<Data, Self::Error> {
        let settings = self.settings()?;
        let host = self.serving.host.clone();
        let Some(Open::Reading {
            parts,
            reader,
            position,
            record,
            last_report,
        }) = self.open.get_mut(handle.as_bytes())
        else {
            return Err(status(StatusCode::Failure, "Not open for reading"));
        };
        // Clients read in order; going back opens the file again.
        if offset < *position {
            let (again, _) = host
                .open_file(Path::new(&settings.root), parts)
                .map_err(|e| from_io(&e))?;
            *reader = again;
            *position = 0;
        }
        if offset > *position {
            *position += io::copy(
                &mut reader.as_mut().take(offset - *position),
                &mut io::sink(),
            )
            .map_err(|e| from_io(&e))?;
        }
        let mut data = vec![0u8; len.min(LARGEST_READ) as usize];
        let length = read_full(reader.as_mut(), &mut data).map_err(|e| from_io(&e))?;
        if length == 0 {
            return Err(status(StatusCode::Eof, "End of the file"));
        }
        data.truncate(length);
        *position += length as u64;
        record.transferred = record.transferred.max(*position);
        if last_report.elapsed() >= PROGRESS_EVERY {
            *last_report = tokio::time::Instant::now();
            self.serving.report(record);
        }
        Ok(Data { id, data })
    }

    async fn write(
        &mut self,
        id: u32,
        handle: SftpHandle,
        offset: u64,
        data: Vec<u8>,
    ) -> Result<Status, Self::Error> {
        let Some(Open::Writing {
            writer,
            record,
            last_report,
        }) = self.open.get_mut(handle.as_bytes())
        else {
            return Err(status(StatusCode::Failure, "Not open for writing"));
        };
        if offset != record.transferred {
            return Err(status(
                StatusCode::OpUnsupported,
                "Writes must come in order",
            ));
        }
        writer
            .write_all(&data)
            .map_err(|_| status(StatusCode::Failure, "The file can't be written"))?;
        record.transferred += data.len() as u64;
        if last_report.elapsed() >= PROGRESS_EVERY {
            *last_report = tokio::time::Instant::now();
            self.serving.report(record);
        }
        Ok(ok(id))
    }

    async fn close(&mut self, id: u32, handle: SftpHandle) -> Result<Status, Self::Error> {
        match self.open.remove(handle.as_bytes()) {
            Some(Open::Reading { mut record, .. }) => {
                let whole = record.size.is_none_or(|size| record.transferred >= size);
                let outcome = if whole {
                    Ok(())
                } else {
                    Err("The client stopped before the end".to_string())
                };
                self.serving.finish(&mut record, outcome);
                Ok(ok(id))
            }
            Some(Open::Writing {
                mut writer,
                mut record,
                ..
            }) => {
                let kept =
                    writer
                        .flush()
                        .and_then(|()| writer.keep())
                        .map_err(|e| match e.kind() {
                            io::ErrorKind::AlreadyExists => "The file already exists".to_string(),
                            _ => "The file can't be written".to_string(),
                        });
                self.serving.finish(&mut record, kept.clone());
                match kept {
                    Ok(()) => Ok(ok(id)),
                    Err(reason) => Err(status(StatusCode::Failure, &reason)),
                }
            }
            Some(Open::Listing(_)) => Ok(ok(id)),
            None => Err(status(StatusCode::Failure, "Not open")),
        }
    }

    async fn mkdir(
        &mut self,
        id: u32,
        path: SftpString,
        _attrs: FileAttributes,
    ) -> Result<Status, Self::Error> {
        let settings = self.settings()?;
        if !settings.allow_uploads {
            return Err(status(
                StatusCode::PermissionDenied,
                "Uploads are turned off",
            ));
        }
        let parts = Self::resolve(&path)?;
        self.serving
            .host
            .make_folder(Path::new(&settings.root), &parts)
            .map_err(|e| from_io(&e))?;
        Ok(ok(id))
    }

    async fn remove(&mut self, id: u32, filename: SftpString) -> Result<Status, Self::Error> {
        let settings = self.settings()?;
        if !(settings.allow_uploads && settings.allow_overwrite) {
            return Err(status(
                StatusCode::PermissionDenied,
                "Deleting needs uploads and replacing files allowed",
            ));
        }
        let parts = Self::resolve(&filename)?;
        self.serving
            .host
            .delete_file(Path::new(&settings.root), &parts)
            .map_err(|e| from_io(&e))?;
        tracing::info!(client = %self.client, file = %parts.join("/"), "SFTP delete");
        Ok(ok(id))
    }

    async fn rename(
        &mut self,
        id: u32,
        oldpath: SftpString,
        newpath: SftpString,
    ) -> Result<Status, Self::Error> {
        let settings = self.settings()?;
        if !settings.allow_uploads {
            return Err(status(
                StatusCode::PermissionDenied,
                "Uploads are turned off",
            ));
        }
        let from = Self::resolve(&oldpath)?;
        let to = Self::resolve(&newpath)?;
        self.serving
            .host
            .rename(
                Path::new(&settings.root),
                &from,
                &to,
                settings.allow_overwrite,
            )
            .map_err(|e| from_io(&e))?;
        Ok(ok(id))
    }
}
