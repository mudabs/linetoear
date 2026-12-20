//! The Azure Speech key lives in Windows Credential Manager (via `keyring`),
//! never in settings files, logs, or the frontend after it has been entered.

const SERVICE: &str = "line-to-ear";
const AZURE_ACCOUNT: &str = "azure-speech-key";

fn entry() -> Result<keyring::Entry, String> {
    keyring::Entry::new(SERVICE, AZURE_ACCOUNT).map_err(|e| e.to_string())
}

pub fn set_azure_key(key: &str) -> Result<(), String> {
    let key = key.trim();
    if key.is_empty() || key.len() > 256 || !key.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err(
            "That doesn't look like an Azure Speech key (expected letters and digits).".into(),
        );
    }
    entry()?.set_password(key).map_err(|e| e.to_string())
}

pub fn azure_key() -> Option<String> {
    entry().ok()?.get_password().ok().filter(|k| !k.is_empty())
}

pub fn clear_azure_key() -> Result<(), String> {
    match entry()?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

/// e.g. "••••••••3f9a" — enough to recognise which key is stored.
pub fn masked(key: &str) -> String {
    let tail: String = key
        .chars()
        .rev()
        .take(4)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("••••••••{tail}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_all_but_last_four() {
        assert_eq!(masked("abcdef123456"), "••••••••3456");
    }

    #[test]
    fn rejects_obviously_bad_keys_without_touching_the_store() {
        assert!(set_azure_key("").is_err());
        assert!(set_azure_key("has spaces in it").is_err());
        assert!(set_azure_key("<script>").is_err());
    }
}
