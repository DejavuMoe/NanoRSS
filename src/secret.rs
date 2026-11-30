//! Secrets at rest (docs/design.md §8.3).
//!
//! A key-encryption key (KEK) from `NANORSS_KEK_FILE` wraps random data keys
//! (DEKs) stored in the `keyring` table. Fields are sealed with the active
//! DEK as `version(1) | key_id(4, BE) | nonce(12) | ciphertext+tag`, and the
//! AAD binds each value to its `table.column:row_id`.

use anyhow::{Context, anyhow, bail};
use base64::Engine as _;
use ring::aead::{AES_256_GCM, Aad, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};
use ring::rand::{SecureRandom, SystemRandom};
use rusqlite::{Connection, params};
use std::collections::HashMap;
use std::fmt;
use std::path::Path;
use zeroize::Zeroizing;

const VERSION: u8 = 1;
const HEADER_LEN: usize = 1 + 4 + NONCE_LEN;
const KEYRING_AAD: &[u8] = b"nanorss.keyring.v1";

/// `N` cryptographically secure random bytes.
pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut buf = [0u8; N];
    // SystemRandom only fails if the OS RNG is unavailable; nothing secure can
    // happen without it.
    SystemRandom::new().fill(&mut buf).expect("OS random number generator unavailable");
    buf
}

/// URL-safe random token (base64url without padding).
pub fn random_token<const N: usize>() -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(random_bytes::<N>())
}

pub struct Kek(LessSafeKey);

impl fmt::Debug for Kek {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Kek(***)")
    }
}

/// Where the KEK came from (for warnings on the status page).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KekSource {
    /// A file supplied by the operator (e.g. a Docker secret).
    External,
    /// Generated next to the database: only protects a leaked DB file alone.
    DataDir,
}

impl Kek {
    /// Load the KEK from `kek_file`; when that is the default path and it does
    /// not exist, fall back to (or create) `${data_dir}/kek`.
    pub fn load(kek_file: &Path, explicit: bool, data_dir: &Path) -> anyhow::Result<(Self, KekSource)> {
        if kek_file.exists() {
            return Ok((Self::from_file(kek_file)?, KekSource::External));
        }
        if explicit {
            bail!("NANORSS_KEK_FILE {} does not exist", kek_file.display());
        }
        let local = data_dir.join("kek");
        if !local.exists() {
            create_kek_file(&local)?;
            tracing::warn!(
                path = %local.display(),
                "generated a KEK next to the database; it only protects a leaked database file on its own — \
                 supply NANORSS_KEK_FILE from a separate secret store for real protection"
            );
        }
        Ok((Self::from_file(&local)?, KekSource::DataDir))
    }

    fn from_file(path: &Path) -> anyhow::Result<Self> {
        let raw = Zeroizing::new(std::fs::read(path).with_context(|| format!("read KEK {}", path.display()))?);
        let key = parse_key(&raw).with_context(|| format!("KEK {}", path.display()))?;
        Self::from_bytes(&key)
    }

    pub fn from_bytes(key: &[u8; 32]) -> anyhow::Result<Self> {
        let unbound = UnboundKey::new(&AES_256_GCM, key).map_err(|_| anyhow!("invalid AES-256 key"))?;
        Ok(Self(LessSafeKey::new(unbound)))
    }
}

/// 32 raw bytes, or 64 hex digits, or base64 (standard or URL-safe) text.
fn parse_key(raw: &[u8]) -> anyhow::Result<Zeroizing<[u8; 32]>> {
    let mut key = Zeroizing::new([0u8; 32]);
    if raw.len() == 32 {
        key.copy_from_slice(raw);
        return Ok(key);
    }
    let text = std::str::from_utf8(raw).map_err(|_| anyhow!("must be 32 raw bytes, 64 hex digits or base64"))?.trim();
    let decoded = Zeroizing::new(if text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit()) {
        (0..32).map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16)).collect::<Result<Vec<_>, _>>()?
    } else {
        use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
        STANDARD
            .decode(text)
            .or_else(|_| URL_SAFE_NO_PAD.decode(text.trim_end_matches('=')))
            .map_err(|_| anyhow!("must be 32 raw bytes, 64 hex digits or base64"))?
    });
    if decoded.len() != 32 {
        bail!("must decode to exactly 32 bytes, got {}", decoded.len());
    }
    key.copy_from_slice(&decoded);
    Ok(key)
}

fn create_kek_file(path: &Path) -> anyhow::Result<()> {
    use std::io::Write as _;
    let key = Zeroizing::new(random_bytes::<32>());
    let text = Zeroizing::new(format!("{}\n", base64::engine::general_purpose::STANDARD.encode(*key)));
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut opts, 0o400);
    let mut f = opts.open(path).with_context(|| format!("create {}", path.display()))?;
    f.write_all(text.as_bytes())?;
    f.sync_all()?;
    Ok(())
}

/// Unwrapped data keys, by `keyring.id`.
pub struct Keyring {
    active: u32,
    keys: HashMap<u32, LessSafeKey>,
}

impl fmt::Debug for Keyring {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Keyring").field("active", &self.active).field("keys", &self.keys.len()).finish()
    }
}

#[derive(Debug)]
pub enum OpenError {
    Malformed,
    UnknownKey(u32),
    /// Wrong key, wrong AAD or tampered ciphertext.
    Rejected,
}

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed => f.write_str("sealed value is malformed"),
            Self::UnknownKey(id) => write!(f, "sealed with unknown data key {id}"),
            Self::Rejected => f.write_str("sealed value failed authentication (wrong KEK or tampered data)"),
        }
    }
}

impl std::error::Error for OpenError {}

impl Keyring {
    /// Unwrap every data key; create the first one on a fresh database.
    /// Must run in a write transaction.
    pub fn init(conn: &Connection, kek: &Kek, now: i64) -> anyhow::Result<Self> {
        let has_active: bool =
            conn.query_row("SELECT EXISTS (SELECT 1 FROM keyring WHERE active = 1)", [], |r| r.get(0))?;
        if !has_active {
            let dek = Zeroizing::new(random_bytes::<32>());
            let nonce = random_bytes::<NONCE_LEN>();
            let mut wrapped = dek.to_vec();
            kek.0
                .seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), Aad::from(KEYRING_AAD), &mut wrapped)
                .map_err(|_| anyhow!("wrap data key"))?;
            conn.execute(
                "INSERT INTO keyring (wrapped_dek, nonce, active, created_at) VALUES (?1, ?2, 1, ?3)",
                params![wrapped, nonce.to_vec(), now],
            )?;
        }

        let mut st = conn.prepare("SELECT id, wrapped_dek, nonce, active FROM keyring ORDER BY id")?;
        let rows = st.query_map([], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, Vec<u8>>(1)?, r.get::<_, Vec<u8>>(2)?, r.get::<_, bool>(3)?))
        })?;
        let mut keys = HashMap::new();
        let mut active = None;
        for row in rows {
            let (id, wrapped, nonce, is_active) = row?;
            let id = u32::try_from(id).context("keyring id out of range")?;
            let nonce = Nonce::try_assume_unique_for_key(&nonce).map_err(|_| anyhow!("keyring {id}: bad nonce"))?;
            let mut buf = Zeroizing::new(wrapped);
            let dek = kek.0.open_in_place(nonce, Aad::from(KEYRING_AAD), &mut buf).map_err(|_| {
                anyhow!("cannot unwrap data key {id}: the KEK does not match this database (wrong NANORSS_KEK_FILE?)")
            })?;
            let key = UnboundKey::new(&AES_256_GCM, dek).map_err(|_| anyhow!("keyring {id}: bad key length"))?;
            keys.insert(id, LessSafeKey::new(key));
            if is_active {
                active = Some(id);
            }
        }
        let active = active.context("keyring has no active key")?;
        Ok(Self { active, keys })
    }

    /// AAD for a column value: `table.column:row_id`.
    pub fn aad(table: &str, column: &str, row_id: i64) -> String {
        format!("{table}.{column}:{row_id}")
    }

    #[cfg_attr(not(test), allow(dead_code, reason = "used by the proxy API (M4)"))]
    pub fn seal(&self, aad: &str, plaintext: &[u8]) -> Vec<u8> {
        let nonce = random_bytes::<NONCE_LEN>();
        let mut out = Vec::with_capacity(HEADER_LEN + plaintext.len() + AES_256_GCM.tag_len());
        out.push(VERSION);
        out.extend_from_slice(&self.active.to_be_bytes());
        out.extend_from_slice(&nonce);
        let mut body = plaintext.to_vec();
        self.keys[&self.active]
            .seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), Aad::from(aad.as_bytes()), &mut body)
            .expect("AES-GCM sealing cannot fail for in-memory buffers");
        out.extend_from_slice(&body);
        out
    }

    pub fn open(&self, aad: &str, sealed: &[u8]) -> Result<Zeroizing<Vec<u8>>, OpenError> {
        if sealed.len() < HEADER_LEN + AES_256_GCM.tag_len() || sealed[0] != VERSION {
            return Err(OpenError::Malformed);
        }
        let key_id = u32::from_be_bytes(sealed[1..5].try_into().map_err(|_| OpenError::Malformed)?);
        let key = self.keys.get(&key_id).ok_or(OpenError::UnknownKey(key_id))?;
        let nonce = Nonce::try_assume_unique_for_key(&sealed[5..HEADER_LEN]).map_err(|_| OpenError::Malformed)?;
        let mut buf = Zeroizing::new(sealed[HEADER_LEN..].to_vec());
        let len = key.open_in_place(nonce, Aad::from(aad.as_bytes()), &mut buf).map_err(|_| OpenError::Rejected)?.len();
        buf.truncate(len);
        Ok(buf)
    }

    /// Convenience for UTF-8 secrets (passwords, tokens).
    pub fn open_string(&self, aad: &str, sealed: &[u8]) -> Result<Zeroizing<String>, OpenError> {
        let bytes = self.open(aad, sealed)?;
        let s = std::str::from_utf8(&bytes).map_err(|_| OpenError::Malformed)?;
        Ok(Zeroizing::new(s.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;

    #[test]
    fn key_formats() {
        let raw = [7u8; 32];
        assert_eq!(*parse_key(&raw).unwrap(), raw);
        assert_eq!(*parse_key("07".repeat(32).as_bytes()).unwrap(), raw);
        let b64 = base64::engine::general_purpose::STANDARD.encode(raw);
        assert_eq!(*parse_key(format!("{b64}\n").as_bytes()).unwrap(), raw);
        assert!(parse_key(b"too short").is_err());
        assert!(parse_key(base64::engine::general_purpose::STANDARD.encode([1u8; 16]).as_bytes()).is_err());
    }

    #[tokio::test]
    async fn kek_file_generation_and_keyring_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let default_path = dir.path().join("missing-secret");
        assert!(Kek::load(&default_path, true, dir.path()).is_err(), "explicit path must exist");
        let (kek, source) = Kek::load(&default_path, false, dir.path()).unwrap();
        assert_eq!(source, KekSource::DataDir);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(dir.path().join("kek")).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o400);
        }

        let store = Store::open(dir.path()).unwrap();
        let ring = store.write(move |tx| Keyring::init(tx, &kek, 1)).await.unwrap();
        let aad = Keyring::aad("proxies", "password_enc", 3);
        let sealed = ring.seal(&aad, b"hunter2");
        assert_eq!(sealed[0], VERSION);
        assert!(!sealed.windows(7).any(|w| w == b"hunter2"));
        assert_eq!(&*ring.open_string(&aad, &sealed).unwrap(), "hunter2");
        // Bound to its row.
        assert!(matches!(ring.open(&Keyring::aad("proxies", "password_enc", 4), &sealed), Err(OpenError::Rejected)));
        let mut tampered = sealed.clone();
        *tampered.last_mut().unwrap() ^= 1;
        assert!(matches!(ring.open(&aad, &tampered), Err(OpenError::Rejected)));
        assert!(matches!(ring.open(&aad, &sealed[..10]), Err(OpenError::Malformed)));

        // Reloading with the same KEK reuses the data key; a different KEK fails.
        let (kek, source) = Kek::load(&default_path, false, dir.path()).unwrap();
        assert_eq!(source, KekSource::DataDir);
        let again = store.write(move |tx| Keyring::init(tx, &kek, 2)).await.unwrap();
        assert_eq!(&*again.open_string(&aad, &sealed).unwrap(), "hunter2");
        let wrong = Kek::from_bytes(&[9u8; 32]).unwrap();
        let err = store.write(move |tx| Keyring::init(tx, &wrong, 3)).await.unwrap_err();
        assert!(format!("{err:#}").contains("does not match"), "{err:#}");
    }
}
