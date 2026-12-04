//! Single-user authentication (docs/design.md §8.1–§8.2): password hashing,
//! sessions and login throttling. HTTP glue lives in `web::auth`.

pub mod session;
pub mod throttle;

use argon2::password_hash::{PasswordHasher as _, PasswordVerifier as _};
use argon2::{Algorithm, Argon2, Params, Version};
use std::sync::Arc;

pub const MIN_PASSWORD_CHARS: usize = 12;
pub const MAX_PASSWORD_CHARS: usize = 1024;
pub const MAX_USERNAME_CHARS: usize = 64;

/// Commonly used passwords of acceptable length (lower-cased).
const WEAK_PASSWORDS: &[&str] = &[
    "123456789012",
    "1234567890123",
    "12345678901234",
    "123456789012345",
    "1234567890123456",
    "111111111111",
    "000000000000",
    "abc123456789",
    "abcdefghijkl",
    "administrator",
    "changemenow!",
    "iloveyou1234",
    "letmein12345",
    "password1234",
    "password12345",
    "password123456",
    "passwordpassword",
    "qwerty123456",
    "qwertyuiopas",
    "1234567890qwerty",
    "qwerty1234567890",
    "1q2w3e4r5t6y",
    "q1w2e3r4t5y6",
    "welcome12345",
    "nanorss12345",
    "nanorssnanorss",
];

/// Why a new password was refused (message is user-facing).
pub fn password_problem(password: &str, username: &str) -> Option<&'static str> {
    let chars = password.chars().count();
    if chars < MIN_PASSWORD_CHARS {
        return Some("password must be at least 12 characters");
    }
    if chars > MAX_PASSWORD_CHARS {
        return Some("password must be at most 1024 characters");
    }
    let lower = password.to_lowercase();
    let mut distinct: Vec<char> = lower.chars().collect();
    distinct.sort_unstable();
    distinct.dedup();
    if distinct.len() < 4 || WEAK_PASSWORDS.contains(&lower.as_str()) || lower == username.to_lowercase() {
        return Some("password is too common or too simple");
    }
    None
}

pub fn username_problem(username: &str) -> Option<&'static str> {
    let chars = username.chars().count();
    if chars == 0 || chars > MAX_USERNAME_CHARS {
        return Some("username must be 1–64 characters");
    }
    if username.trim() != username || username.chars().any(char::is_control) {
        return Some("username must not contain control characters or surrounding spaces");
    }
    None
}

/// Cost of one password hash (`NANORSS_PASSWORD_HASH`, docs/design.md §8.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HashStrength {
    /// argon2id m = 7 MiB, t = 5, p = 1: the OWASP configuration with the least memory, equivalent to the others.
    /// The hash comes on top of everything else resident at sign-in (memory budget, docs/design.md §1.3).
    #[default]
    Standard,
    /// argon2id m = 64 MiB, t = 3, p = 1.
    Strong,
}

impl HashStrength {
    fn params(self) -> Params {
        let (m_kib, t) = match self {
            Self::Standard => (7 * 1024, 5),
            Self::Strong => (64 * 1024, 3),
        };
        Params::new(m_kib, t, 1, None).expect("static argon2 parameters are valid")
    }
}

impl std::str::FromStr for HashStrength {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "standard" => Ok(Self::Standard),
            "strong" => Ok(Self::Strong),
            _ => Err(()),
        }
    }
}

/// argon2id. Hashes run one at a time with the other memory-heavy jobs (`crate::heavy`), so the login endpoint
/// cannot be used to exhaust memory.
#[derive(Clone)]
pub struct Hasher {
    params: Params,
    /// PHC string verified for unknown users so timing does not reveal
    /// whether a user exists.
    dummy: Arc<str>,
}

impl Hasher {
    pub fn with_strength(strength: HashStrength) -> Self {
        Self::new(strength.params())
    }

    #[cfg(test)]
    pub fn for_tests() -> Self {
        Self::new(Params::new(8, 1, 1, None).expect("valid test parameters"))
    }

    fn new(params: Params) -> Self {
        // Same parameters as real hashes, so verifying it costs the same; the
        // all-zero output never matches. Built without hashing (startup cost).
        let dummy = format!(
            "$argon2id$v=19$m={},t={},p={}${}${}",
            params.m_cost(),
            params.t_cost(),
            params.p_cost(),
            "A".repeat(22),
            "A".repeat(43)
        );
        Self { params, dummy: Arc::from(dummy) }
    }

    fn argon(&self) -> Argon2<'static> {
        Argon2::new(Algorithm::Argon2id, Version::V0x13, self.params.clone())
    }

    fn hash_blocking(&self, password: &str) -> String {
        let salt = crate::secret::random_bytes::<16>();
        self.argon()
            .hash_password_with_salt(password.as_bytes(), &salt)
            .expect("argon2 hashing with valid parameters cannot fail")
            .to_string()
    }

    /// PHC string for `password`.
    pub async fn hash(&self, password: String) -> anyhow::Result<String> {
        let this = self.clone();
        crate::heavy(move || this.hash_blocking(&password)).await
    }

    /// Verify `password` against `phc`, or against a dummy hash when there
    /// is no user (same cost either way).
    pub async fn verify(&self, password: String, phc: Option<String>) -> anyhow::Result<bool> {
        let dummy = self.dummy.clone();
        let argon = self.argon();
        crate::heavy(move || {
            let ok = argon.verify_password(password.as_bytes(), phc.as_deref().unwrap_or(&dummy)).is_ok();
            ok && phc.is_some()
        })
        .await
    }

    /// The stored hash uses other parameters than the current ones.
    pub fn needs_rehash(&self, phc: &str) -> bool {
        let p = &self.params;
        let current = format!("$argon2id$v=19$m={},t={},p={}$", p.m_cost(), p.t_cost(), p.p_cost());
        !phc.starts_with(&current)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_rules() {
        assert!(password_problem("short", "u").is_some());
        assert!(password_problem("Password1234", "u").is_some(), "common, case-insensitive");
        assert!(password_problem("aaaaaaaaaaaaaaaa", "u").is_some(), "too few distinct characters");
        assert!(password_problem("alice-the-admin", "Alice-The-Admin").is_some(), "same as username");
        assert!(password_problem(&"x".repeat(2000), "u").is_some());
        assert_eq!(password_problem("correct horse battery", "u"), None);
        assert_eq!(username_problem("ann"), None);
        assert!(username_problem("").is_some());
        assert!(username_problem(" ann").is_some());
        assert!(username_problem("a\nb").is_some());
    }

    #[test]
    fn strength_parameters() {
        let standard = Hasher::with_strength(HashStrength::default());
        assert!(standard.dummy.starts_with("$argon2id$v=19$m=7168,t=5,p=1$"), "{}", standard.dummy);
        let strong = Hasher::with_strength(HashStrength::Strong);
        assert!(strong.dummy.starts_with("$argon2id$v=19$m=65536,t=3,p=1$"), "{}", strong.dummy);
        // Changing the setting in either direction migrates the stored hash at the next login.
        assert!(standard.needs_rehash(&strong.dummy) && strong.needs_rehash(&standard.dummy));
        // So does a hash made when `standard` was m = 19 MiB, t = 2 (up to 0.2.2).
        let before = Hasher::new(Params::new(19 * 1024, 2, 1, None).unwrap());
        assert!(standard.needs_rehash(&before.dummy));
        assert_eq!("strong".parse(), Ok(HashStrength::Strong));
        assert_eq!("standard".parse(), Ok(HashStrength::Standard));
        assert!("Strong".parse::<HashStrength>().is_err());
    }

    #[tokio::test]
    async fn hash_verify_rehash() {
        let h = Hasher::for_tests();
        let phc = h.hash("correct horse battery".into()).await.unwrap();
        assert!(phc.starts_with("$argon2id$v=19$m=8,t=1,p=1$"), "{phc}");
        assert!(h.verify("correct horse battery".into(), Some(phc.clone())).await.unwrap());
        assert!(!h.verify("wrong".into(), Some(phc.clone())).await.unwrap());
        assert!(!h.verify("anything".into(), None).await.unwrap(), "no user never verifies");
        // The dummy must parse, or unknown users would be rejected faster.
        assert!(argon2::password_hash::phc::PasswordHash::new(&h.dummy).is_ok(), "{}", h.dummy);
        assert!(!h.needs_rehash(&phc));
        let stronger = Hasher::new(Params::new(16, 1, 1, None).unwrap());
        assert!(stronger.needs_rehash(&phc));
        assert!(stronger.verify("correct horse battery".into(), Some(phc)).await.unwrap(), "old params still verify");
    }
}
