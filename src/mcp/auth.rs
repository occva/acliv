use std::{env, fs, io, path::Path};

use acliv_core::paths;
use rand::{rngs::OsRng, RngCore};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use tempfile::NamedTempFile;

const FILE: &str = "mcp-auth.json";

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Auth {
    pub required: bool,
    token_hash: Option<[u8; 32]>,
}

impl Default for Auth {
    fn default() -> Self {
        Self {
            required: true,
            token_hash: None,
        }
    }
}

impl Auth {
    pub fn load() -> io::Result<Self> {
        Self::read(&paths::app_data_dir())
    }

    fn read(dir: &Path) -> io::Result<Self> {
        match fs::read(dir.join(FILE)) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }

    fn save(&self, dir: &Path) -> io::Result<()> {
        fs::create_dir_all(dir)?;
        let mut file = NamedTempFile::new_in(dir)?;
        serde_json::to_writer(&mut file, self)?;
        file.persist(dir.join(FILE))?;
        Ok(())
    }

    pub fn configured(&self) -> bool {
        self.token_hash.is_some()
    }

    pub fn toggle(&mut self) -> io::Result<()> {
        let updated = Self {
            required: !self.required,
            token_hash: self.token_hash,
        };
        updated.save(&paths::app_data_dir())?;
        *self = updated;
        Ok(())
    }

    // The cleartext token is only returned in the explicitly requested client config.
    pub fn client_config(&mut self) -> io::Result<String> {
        let mut server = json!({"command": env::current_exe()?, "args": ["mcp"]});
        let mut vars = serde_json::Map::new();
        for key in ["ACLIV_APP_DATA_DIR", "ACLIV_HOME", "ACLIV_INDEX_DIR"] {
            if let Ok(value) = env::var(key) {
                vars.insert(key.into(), value.into());
            }
        }
        if self.required {
            let mut bytes = [0; 32];
            OsRng.try_fill_bytes(&mut bytes).map_err(io::Error::other)?;
            let token = hex::encode(bytes);
            let updated = Self {
                required: true,
                token_hash: Some(Sha256::digest(token.as_bytes()).into()),
            };
            updated.save(&paths::app_data_dir())?;
            *self = updated;
            vars.insert("ACLIV_MCP_TOKEN".into(), token.into());
        }
        if !vars.is_empty() {
            server["env"] = vars.into();
        }
        Ok(serde_json::to_string_pretty(
            &json!({"mcpServers": {"acliv": server}}),
        )?)
    }

    fn accepts(&self, token: Option<&str>) -> bool {
        if !self.required {
            return true;
        }
        match (self.token_hash, token) {
            (Some(hash), Some(value)) if !value.is_empty() => {
                bool::from(hash.ct_eq(&Sha256::digest(value.as_bytes())[..]))
            }
            _ => false,
        }
    }
}

// Check every tool invocation as well as startup so rotation and re-enabling
// authentication revoke access even for already connected clients.
pub(super) fn authorize() -> Result<(), String> {
    let auth = Auth::load().map_err(|e| format!("Cannot read MCP authentication settings: {e}"))?;
    if !auth.accepts(env::var("ACLIV_MCP_TOKEN").ok().as_deref()) {
        return Err("MCP authentication required. Use the configuration from ACLIV Settings > AI access and reconnect with ACLIV_MCP_TOKEN.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_or_invalid_settings_never_grant_access() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!Auth::read(dir.path()).unwrap().accepts(None));
        fs::write(dir.path().join(FILE), b"{}").unwrap();
        assert!(Auth::read(dir.path()).is_err());
    }

    #[test]
    fn persisted_auth_rejects_missing_wrong_and_revoked_tokens() {
        let dir = tempfile::tempdir().unwrap();
        let mut auth = Auth {
            required: true,
            token_hash: Some(Sha256::digest(b"original").into()),
        };
        auth.save(dir.path()).unwrap();
        let loaded = Auth::read(dir.path()).unwrap();
        assert!(loaded.accepts(Some("original")));
        assert!(!loaded.accepts(None));
        assert!(!loaded.accepts(Some("other")));
        auth.required = false;
        auth.save(dir.path()).unwrap();
        assert!(Auth::read(dir.path()).unwrap().accepts(None));
        auth.required = true;
        auth.token_hash = Some(Sha256::digest(b"rotated").into());
        auth.save(dir.path()).unwrap();
        assert!(!Auth::read(dir.path()).unwrap().accepts(Some("original")));
    }
}
