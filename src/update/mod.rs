//! Signed auto-update from GitHub Releases.
use crate::config::{REPO, VERSION};
use anyhow::{anyhow, bail, Context, Result};
use minisign_verify::{PublicKey, Signature};
use semver::Version;
use serde::Deserialize;

const PUBLIC_KEY: &str = include_str!("../../assets/update.pub");
pub const SETUP_NAME: &str = "Glasswave-setup.exe";

#[derive(Debug, Clone)]
pub struct Update {
    pub version: String,
    pub notes: String,
    setup_url: String,
    signature_url: String,
}

#[cfg(feature = "demo")]
impl Update {
    pub fn sample() -> Self {
        Self {
            version: "1.1.0".into(),
            notes: "Faster search and a fix for lyrics scrolling.".into(),
            setup_url: String::new(),
            signature_url: String::new(),
        }
    }
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    body: Option<String>,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

fn newer(tag: &str, current: &str) -> bool {
    match (
        Version::parse(tag.trim_start_matches('v')),
        Version::parse(current),
    ) {
        (Ok(a), Ok(b)) => a > b,
        _ => false,
    }
}

pub async fn check(http: &reqwest::Client) -> Result<Option<Update>> {
    let response = http
        .get(format!(
            "https://api.github.com/repos/{REPO}/releases/latest"
        ))
        .header("Accept", "application/vnd.github+json")
        .send()
        .await?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None); // nothing released yet
    }
    let release: Release = response.error_for_status()?.json().await?;
    if !newer(&release.tag_name, VERSION) {
        return Ok(None);
    }
    let url = |name: &str| {
        release
            .assets
            .iter()
            .find(|a| a.name == name && a.browser_download_url.starts_with("https://github.com/"))
            .map(|a| a.browser_download_url.clone())
    };
    let (Some(setup_url), Some(signature_url)) =
        (url(SETUP_NAME), url(&format!("{SETUP_NAME}.minisig")))
    else {
        return Ok(None); // release still uploading
    };
    Ok(Some(Update {
        version: release.tag_name.trim_start_matches('v').to_string(),
        notes: release.body.unwrap_or_default(),
        setup_url,
        signature_url,
    }))
}

/// Rejects anything not signed by our key *for this exact version*.
pub fn verify(public_key: &str, data: &[u8], signature: &str, version: &str) -> Result<()> {
    let key = PublicKey::decode(public_key).map_err(|e| anyhow!("bad public key: {e}"))?;
    let signature = Signature::decode(signature).map_err(|e| anyhow!("bad signature file: {e}"))?;
    key.verify(data, &signature, false)
        .map_err(|_| anyhow!("the update's signature does not match; it was not installed"))?;
    if signature.trusted_comment() != format!("v{version}") {
        bail!("the update's signature is for a different version");
    }
    Ok(())
}

/// Downloads, verifies and launches the installer. The caller should then quit.
pub async fn install(http: &reqwest::Client, update: &Update) -> Result<()> {
    let data = http
        .get(&update.setup_url)
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    let signature = http
        .get(&update.signature_url)
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    verify(PUBLIC_KEY, &data, &signature, &update.version)?;
    let path = crate::config::data_dir().join(SETUP_NAME);
    std::fs::write(&path, &data)?;
    std::process::Command::new(&path)
        .args(["/S", "/RELAUNCH"])
        .spawn()
        .context("could not start the installer")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_order() {
        assert!(newer("v1.10.0", "1.9.0"));
        assert!(!newer("v1.0.0", "1.0.0"));
        assert!(!newer("junk", "1.0.0"));
    }

    #[test]
    fn signature_checks() {
        let key = include_str!("../../tests/fixtures/test.pub");
        let sig = include_str!("../../tests/fixtures/payload.minisig");
        let data = include_bytes!("../../tests/fixtures/payload");
        assert!(verify(key, data, sig, "9.9.9").is_ok());
        assert!(verify(key, data, sig, "9.9.8").is_err());
        assert!(verify(key, b"tampered", sig, "9.9.9").is_err());
        assert!(verify(PUBLIC_KEY, data, sig, "9.9.9").is_err());
    }
}
