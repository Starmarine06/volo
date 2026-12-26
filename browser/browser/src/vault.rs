//! Saved passwords, encrypted by Windows for this user account. Saving and filling
//! both happen only when the user asks; a web page cannot request either.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::win;

#[derive(Clone, Serialize, Deserialize)]
pub struct Login {
    pub origin: String,
    pub user: String,
    pub password: String,
}

pub struct Vault {
    path: PathBuf,
    logins: Vec<Login>,
    /// Set when the file exists but cannot be read, so that it is never overwritten.
    locked: bool,
}

/// Reads the first filled-in password box and the text box before it.
pub const READ_SCRIPT: &str = r#"() => {
  const password = Array.from(document.querySelectorAll("input[type=password]")).find(i => i.value);
  if (!password) return JSON.stringify({password: "", origin: location.origin});
  const inputs = Array.from((password.form || document).querySelectorAll("input"));
  let user = "";
  for (const input of inputs) {
    if (input === password) break;
    if (["text", "email", "tel", ""].includes(input.getAttribute("type") || "") && input.value) user = input.value;
  }
  return JSON.stringify({user, password: password.value, origin: location.origin});
}"#;

/// Fills only if the page is still the origin the password was saved for. The check runs
/// inside the page, so a navigation after the browser's own check cannot slip through.
pub const FILL_SCRIPT: &str = r#"(user, password, origin) => {
  if (location.origin !== origin) return;
  const set = (input, value) => {
    input.value = value;
    for (const type of ["input", "change"]) input.dispatchEvent(new Event(type, {bubbles: true}));
  };
  const box = document.querySelector("input[type=password]");
  const scope = (box && box.form) || document;
  let name = null;
  for (const input of scope.querySelectorAll("input")) {
    if (input === box) break;
    if (["text", "email", "tel", ""].includes(input.getAttribute("type") || "")) name = input;
  }
  if (name && user) set(name, user);
  if (box) set(box, password);
}"#;

impl Vault {
    pub fn open(dir: &Path) -> Self {
        let path = dir.join("passwords.dat");
        let (logins, locked) = match std::fs::read(&path) {
            Ok(bytes) => match win::protect(&bytes, false).and_then(|b| serde_json::from_slice(&b).ok()) {
                Some(logins) => (logins, false),
                None => (Vec::new(), true),
            },
            Err(error) => (Vec::new(), error.kind() != std::io::ErrorKind::NotFound),
        };
        Self { path, logins, locked }
    }

    /// True when the file exists but could not be read. Its contents stay on disk untouched.
    pub fn locked(&self) -> bool {
        self.locked
    }

    pub fn logins(&self) -> &[Login] {
        &self.logins
    }

    pub fn for_origin(&self, origin: &str) -> Vec<Login> {
        self.logins.iter().filter(|l| l.origin == origin).cloned().collect()
    }

    pub fn save(&mut self, origin: &str, user: &str, password: &str) -> Result<(), String> {
        self.logins.retain(|l| !(l.origin == origin && l.user == user));
        self.logins.push(Login { origin: origin.into(), user: user.into(), password: password.into() });
        self.write()
    }

    pub fn remove(&mut self, index: usize) {
        if index < self.logins.len() {
            self.logins.remove(index);
            if let Err(error) = self.write() {
                eprintln!("could not save passwords: {error}");
            }
        }
    }

    fn write(&self) -> Result<(), String> {
        if self.locked {
            return Err("the password file cannot be read, so it is left untouched".into());
        }
        let plain = serde_json::to_vec(&self.logins).map_err(|e| e.to_string())?;
        let sealed = win::protect(&plain, true).ok_or("Windows could not encrypt it")?;
        let temp = self.path.with_extension("tmp");
        std::fs::write(&temp, sealed)
            .and_then(|()| std::fs::rename(&temp, &self.path))
            .map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_damaged_file() {
        let dir = std::env::temp_dir().join(format!("browser-vault-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let _ = std::fs::remove_file(dir.join("passwords.dat"));
        let mut vault = Vault::open(&dir);
        vault.save("https://a.test", "sam", "one").unwrap();
        vault.save("https://a.test", "sam", "two").unwrap();
        let again = Vault::open(&dir);
        assert_eq!(again.for_origin("https://a.test").len(), 1);
        assert_eq!(again.for_origin("https://a.test")[0].password, "two");
        assert!(again.for_origin("https://b.test").is_empty());
        std::fs::write(dir.join("passwords.dat"), b"not sealed").unwrap();
        assert!(Vault::open(&dir).save("https://a.test", "x", "y").is_err());
        assert_eq!(std::fs::read(dir.join("passwords.dat")).unwrap(), b"not sealed");
    }
}
