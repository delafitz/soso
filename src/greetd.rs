//! Thin wrapper around the greetd IPC protocol.
//!
//! greetd exposes a Unix socket (path in `$GREETD_SOCK`) that speaks a simple
//! length-prefixed JSON protocol. We drive the whole login conversation
//! synchronously: create a session, answer each auth message, then start the
//! session. See <https://man.sr.ht/~kennylevinsen/greetd/> for the protocol.

use std::env;
use std::os::unix::net::UnixStream;

use greetd_ipc::codec::SyncCodec;
use greetd_ipc::{AuthMessageType, Request, Response};

/// An open connection to the greetd daemon.
pub struct Greetd {
    stream: UnixStream,
}

impl Greetd {
    /// Connect using the socket path advertised in `$GREETD_SOCK`.
    pub fn connect() -> Result<Greetd, String> {
        let path = env::var("GREETD_SOCK")
            .map_err(|_| "GREETD_SOCK is not set — are we running under greetd?".to_string())?;
        let stream = UnixStream::connect(&path)
            .map_err(|e| format!("could not connect to greetd socket {path}: {e}"))?;
        Ok(Greetd { stream })
    }

    /// Send one request and read the single response it produces.
    fn request(&mut self, req: Request) -> Result<Response, String> {
        req.write_to(&mut self.stream)
            .map_err(|e| format!("failed to send request to greetd: {e}"))?;
        Response::read_from(&mut self.stream)
            .map_err(|e| format!("failed to read response from greetd: {e}"))
    }

    /// Authenticate the user, answering greetd's auth-message exchange. Returns
    /// `Ok(())` once greetd accepts the credentials (the session is created but
    /// not yet started). On failure the session is cancelled so the caller can
    /// let the user try again.
    ///
    /// PAM relays informational and error messages (password-expiry warnings,
    /// account notices, etc.) through this exchange; each is handed to
    /// `on_message` so the caller can surface it in the UI.
    pub fn authenticate(
        &mut self,
        username: &str,
        password: &str,
        mut on_message: impl FnMut(&str),
    ) -> Result<(), String> {
        let mut response = self.request(Request::CreateSession {
            username: username.to_string(),
        })?;

        loop {
            match response {
                Response::Success => return Ok(()),
                Response::Error { description, .. } => {
                    let _ = self.cancel();
                    return Err(description);
                }
                Response::AuthMessage {
                    auth_message_type,
                    auth_message,
                } => {
                    let answer = match auth_message_type {
                        // The password prompt — supply what the user typed.
                        AuthMessageType::Secret => Some(password.to_string()),
                        // Informational messages carry no input; show them.
                        AuthMessageType::Info | AuthMessageType::Error => {
                            on_message(&auth_message);
                            None
                        }
                        // A visible prompt (e.g. an OTP) is not part of the
                        // simple password flow; answer empty and move on.
                        AuthMessageType::Visible => None,
                    };
                    response = self
                        .request(Request::PostAuthMessageResponse { response: answer })?;
                }
            }
        }
    }

    /// Start the session after a successful [`authenticate`](Self::authenticate).
    /// On success greetd launches `session_command` and terminates the greeter,
    /// so a returned `Ok(())` is effectively the last thing this process does.
    pub fn start(&mut self, session_command: &[String]) -> Result<(), String> {
        match self.request(Request::StartSession {
            cmd: session_command.to_vec(),
            env: Vec::new(),
        })? {
            Response::Success => Ok(()),
            Response::Error { description, .. } => {
                let _ = self.cancel();
                Err(description)
            }
            Response::AuthMessage { auth_message, .. } => {
                let _ = self.cancel();
                Err(format!("unexpected auth message after login: {auth_message}"))
            }
        }
    }

    /// Cancel the in-progress session so greetd returns to a clean state.
    pub fn cancel(&mut self) -> Result<(), String> {
        self.request(Request::CancelSession).map(|_| ())
    }
}
