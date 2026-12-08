use super::account::AccountConfig;
use anyhow::{Result, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use url::Url;

pub const APP_ID: &str = "dev.codync.desktop.nsh";
pub const CALLBACK_URI: &str = "dev.codync.desktop.nsh://callback";
const ENVIRONMENT: &str = "main";
const CLOUD_ORIGIN: &str = "https://api.codync.dev";
const PUBLISHABLE_KEY_HASH: [u8; 32] = [
    61, 150, 154, 113, 13, 72, 109, 15, 19, 124, 216, 207, 39, 38, 246, 63, 92, 27, 206, 54, 168,
    249, 82, 125, 92, 31, 120, 101, 34, 54, 50, 246,
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    environment: String,
    #[serde(rename = "clerkPublishableKey")]
    clerk_publishable_key: String,
    #[serde(rename = "cloudURL")]
    cloud_url: String,
    #[serde(rename = "callbackScheme")]
    callback_scheme: String,
    #[serde(rename = "bundleId")]
    bundle_id: String,
}

#[derive(Clone)]
pub struct Configuration {
    account: AccountConfig,
}

impl Configuration {
    pub fn parse(body: Value) -> Result<Self> {
        ensure!(
            serde_json::to_vec(&body)?.len() <= 4096,
            "Configuration exceeds budget"
        );
        let input: Input = serde_json::from_value(body)?;
        ensure!(
            input.environment == ENVIRONMENT
                && input.bundle_id == APP_ID
                && input.callback_scheme == APP_ID,
            "Configuration does not match this application build"
        );
        validate_cloud_origin(&input.cloud_url)?;
        let key_hash: [u8; 32] = Sha256::digest(input.clerk_publishable_key.as_bytes()).into();
        ensure!(
            key_hash == PUBLISHABLE_KEY_HASH,
            "Publishable key does not match this build"
        );
        Ok(Self {
            account: AccountConfig::new(
                &input.clerk_publishable_key,
                CLOUD_ORIGIN,
                CALLBACK_URI,
                APP_ID,
            )?,
        })
    }

    pub(super) fn account(&self) -> AccountConfig {
        self.account.clone()
    }

    pub fn public(&self) -> Value {
        json!({"environment":ENVIRONMENT,"cloudURL":CLOUD_ORIGIN,
            "callbackScheme":APP_ID,"bundleId":APP_ID,"callbackURI":CALLBACK_URI})
    }
}

fn validate_cloud_origin(raw: &str) -> Result<()> {
    ensure!(
        raw.len() <= 256
            && matches!(
                raw,
                "https://api.codync.dev"
                    | "https://api.codync.dev/"
                    | "https://api.codync.dev:443"
                    | "https://api.codync.dev:443/"
            )
            && !raw
                .chars()
                .any(|character| character.is_whitespace() || character.is_control())
            && !raw.contains(['@', '\\', '%']),
        "Invalid configured Cloud origin"
    );
    let url = Url::parse(raw)?;
    ensure!(
        url.scheme() == "https"
            && url.host_str() == Some("api.codync.dev")
            && url.port_or_known_default() == Some(443)
            && url.origin().ascii_serialization() == CLOUD_ORIGIN
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none()
            && url.path() == "/",
        "Cloud origin does not match this application build"
    );
    Ok(())
}

pub fn validate_callback(raw: &str) -> Result<()> {
    ensure!(
        !raw.is_empty()
            && raw.len() <= 16 * 1024
            && !raw
                .chars()
                .any(|character| character.is_whitespace() || character.is_control())
            && !raw.contains('\\'),
        "Invalid native callback"
    );
    let url = Url::parse(raw)?;
    let base = raw.split('?').next().unwrap_or_default();
    let authority = raw
        .split_once("://")
        .map(|(_, tail)| tail.split(['/', '?', '#']).next().unwrap_or_default());
    ensure!(
        matches!(
            base,
            "dev.codync.desktop.nsh://callback" | "dev.codync.desktop.nsh://callback/"
        ) && authority == Some("callback")
            && url.scheme() == APP_ID
            && url.host_str() == Some("callback")
            && url.username().is_empty()
            && url.password().is_none()
            && url.port().is_none()
            && matches!(url.path(), "" | "/")
            && url.fragment().is_none(),
        "Callback does not target this application"
    );
    let nonces: Vec<_> = url
        .query_pairs()
        .filter(|(key, _)| key == "rotating_token_nonce")
        .collect();
    ensure!(
        nonces.len() <= 1
            && nonces.iter().all(|(_, nonce)| !nonce.is_empty()
                && nonce.len() <= 4096
                && !nonce
                    .chars()
                    .any(|character| character.is_whitespace() || character.is_control())),
        "Invalid callback nonce"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_configuration() -> Value {
        let mut body: Value =
            serde_json::from_str(include_str!("fixtures/account-public-config.json"))
                .expect("Bundled public configuration must be valid JSON");
        body["callbackScheme"] = APP_ID.into();
        body["bundleId"] = APP_ID.into();
        body
    }

    fn rejection_message(body: Value) -> String {
        match Configuration::parse(body) {
            Ok(_) => panic!("Changed configuration was unexpectedly accepted"),
            Err(error) => error.to_string(),
        }
    }

    #[test]
    fn configuration_accepts_fixed_public_build_fixture() {
        let configuration = Configuration::parse(valid_configuration())
            .expect("Pinned public build fixture must be accepted");
        assert_eq!(
            configuration.public(),
            json!({"environment":ENVIRONMENT,"cloudURL":CLOUD_ORIGIN,
                "callbackScheme":APP_ID,"bundleId":APP_ID,"callbackURI":CALLBACK_URI})
        );
    }

    #[test]
    fn cloud_origin_is_pinned_including_scheme_port_credentials_and_path() {
        for allowed in [
            CLOUD_ORIGIN,
            "https://api.codync.dev/",
            "https://api.codync.dev:443/",
        ] {
            assert!(validate_cloud_origin(allowed).is_ok(), "{allowed}");
        }
        for rejected in [
            "http://api.codync.dev",
            "https://api.codync.dev:444",
            "https://api.codync.dev.attacker.test",
            "https://other.test",
            "https://127.0.0.1",
            "https://user@api.codync.dev",
            "https://@api.codync.dev",
            "https://api.codync.dev/path",
            "https://api.codync.dev?x=1",
            "https://api.codync.dev#fragment",
            "https://api.codync.dev/..",
            " https://api.codync.dev",
        ] {
            assert!(validate_cloud_origin(rejected).is_err(), "{rejected}");
        }
    }

    #[test]
    fn configuration_refuses_unknown_fields_foreign_identity_and_alternate_key() {
        let body = valid_configuration();
        Configuration::parse(body.clone()).expect("Negative cases require an accepted baseline");
        let mut extra = body.clone();
        extra["unexpectedField"] = true.into();
        assert!(rejection_message(extra).starts_with("unknown field `unexpectedField`"));
        let alternate_key = format!("{}x", body["clerkPublishableKey"].as_str().unwrap());
        for (field, replacement, expected_message) in [
            (
                "environment",
                "other".to_owned(),
                "Configuration does not match this application build",
            ),
            (
                "bundleId",
                "dev.codync.desktop.other".to_owned(),
                "Configuration does not match this application build",
            ),
            (
                "callbackScheme",
                "dev.codync.desktop.other".to_owned(),
                "Configuration does not match this application build",
            ),
            (
                "cloudURL",
                "https://other.invalid".to_owned(),
                "Invalid configured Cloud origin",
            ),
            (
                "clerkPublishableKey",
                alternate_key,
                "Publishable key does not match this build",
            ),
        ] {
            let mut changed = body.clone();
            changed[field] = replacement.into();
            assert_eq!(rejection_message(changed), expected_message, "{field}");
        }
    }

    #[test]
    fn callback_has_fixed_authority_and_single_bounded_nonce() {
        for allowed in [
            CALLBACK_URI.to_owned(),
            format!("{CALLBACK_URI}/"),
            format!("{CALLBACK_URI}?rotating_token_nonce=opaque&status=complete"),
        ] {
            assert!(validate_callback(&allowed).is_ok());
        }
        for suffix in [
            ".attacker",
            "/path",
            "#fragment",
            ":123",
            "?rotating_token_nonce=",
            "?rotating_token_nonce=a&rotating_token_nonce=b",
            "?%72otating_token_nonce=a&rotating_token_nonce=b",
        ] {
            assert!(validate_callback(&format!("{CALLBACK_URI}{suffix}")).is_err());
        }
        for rejected in [
            "dev.codync.desktop.nsh://@callback",
            "dev.codync.desktop.nsh://user@callback",
            "dev.codync.desktop.nsh://%63allback",
            "other://callback",
            "dev.codync.desktop.nsh://callback/../",
        ] {
            assert!(validate_callback(rejected).is_err());
        }
    }
}
