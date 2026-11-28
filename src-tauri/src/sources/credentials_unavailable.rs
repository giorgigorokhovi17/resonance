use super::soulseek::{CredentialStore, Credentials};

/// Platforms without a secure credential store can sign in for the current session.
pub struct UnavailableCredentials;

impl CredentialStore for UnavailableCredentials {
    fn load(&self) -> Option<Credentials> {
        None
    }

    fn save(&self, _credentials: &Credentials) -> Result<(), String> {
        Err("Remembering sign-ins is unavailable on this platform.".into())
    }

    fn delete(&self) {}
}
