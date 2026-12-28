//! Signed-in users the service acts for.
//!
//! The service runs as LocalSystem, which may open any file. When it works
//! with files in a folder an app chose (the File Server's root, where Syslog
//! saves), it does so as the user of that app ([`User::act`]), so Windows
//! refuses what that user couldn't do themselves: system files, other users'
//! folders, and links that lead to them.

use std::cell::RefCell;
use std::fmt;
use std::io;
use std::sync::Arc;

/// A signed-in Windows user, identified by their SID (`S-1-5-21-…`).
#[derive(Clone)]
pub struct User {
    inner: Arc<Inner>,
}

struct Inner {
    sid: String,
    /// What Windows checks access against while acting as the user. None
    /// only for test users.
    #[cfg(windows)]
    token: Option<crate::windows::users::Token>,
}

thread_local! {
    /// The SID of the user this thread is acting as.
    static ACTING: RefCell<Option<String>> = const { RefCell::new(None) };
}

impl User {
    /// A user for tests: acting as them marks the thread (see
    /// [`acting_user`]) and changes nothing else.
    #[cfg(feature = "fake")]
    pub fn named(sid: impl Into<String>) -> User {
        User {
            inner: Arc::new(Inner {
                sid: sid.into(),
                #[cfg(windows)]
                token: None,
            }),
        }
    }

    #[cfg(windows)]
    pub(crate) fn with_token(sid: String, token: crate::windows::users::Token) -> User {
        User {
            inner: Arc::new(Inner {
                sid,
                token: Some(token),
            }),
        }
    }

    pub fn sid(&self) -> &str {
        &self.inner.sid
    }

    /// The token taken from the user's app, if any.
    #[cfg(windows)]
    pub(crate) fn token(&self) -> Option<&crate::windows::users::Token> {
        self.inner.token.as_ref()
    }

    /// Runs `work` on this thread as the user: every file it opens is
    /// checked against the user's rights. Fails, without running `work`, if
    /// Windows won't let the service act as the user.
    pub fn act<R>(&self, work: impl FnOnce() -> R) -> io::Result<R> {
        #[cfg(windows)]
        let _impersonating = match &self.inner.token {
            Some(token) => Some(token.impersonate()?),
            None => None,
        };
        let previous = ACTING.with(|acting| acting.replace(Some(self.inner.sid.clone())));
        let _restore = Restore(previous);
        Ok(work())
    }
}

impl fmt::Debug for User {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("User").field(&self.inner.sid).finish()
    }
}

/// Puts back whom the thread acted as before, also if `work` panics.
struct Restore(Option<String>);

impl Drop for Restore {
    fn drop(&mut self) {
        let previous = self.0.take();
        ACTING.with(|acting| *acting.borrow_mut() = previous);
    }
}

/// The SID of the user this thread is acting as ([`User::act`]), if any.
pub fn acting_user() -> Option<String> {
    ACTING.with(|acting| acting.borrow().clone())
}

/// What a user's Windows account may have the service change on the PC
/// (see ADR 0005).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rights {
    /// In the Administrators group, also while not elevated.
    Administrator,
    /// In Network Configuration Operators: an administrator approved the
    /// account.
    Approved,
    /// Neither: the service only reads for them.
    ReadOnly,
}

pub trait Users {
    /// The user with this SID, if they are signed in at the PC's screen
    /// (to act for them after the service restarts for an update).
    fn signed_in_user(&self, sid: &str) -> Option<User>;

    /// What this user's account may have the service change. Looked up on
    /// each call, so an approval counts at once, without signing in again.
    fn rights(&self, user: &User) -> Rights;

    /// Whether Windows asks the user before every change (MaTools without
    /// its service, ADR 0007). Then changes nobody asked for, such as
    /// tidying up firewall rules, are left out: each would show a prompt.
    fn asks_permission(&self) -> bool {
        false
    }
}
