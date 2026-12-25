use std::{net::SocketAddr, path::PathBuf};

use secrecy::SecretString;
use serde::Serialize;
use url::Url;
use utoipa::ToSchema;

const DEFAULT_LISTEN: &str = "0.0.0.0:8080";

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("missing environment variable {0}")]
    Missing(&'static str),
    #[error("invalid value for {name}: {reason}")]
    Invalid { name: &'static str, reason: String },
}

/// Whose residents this Installation may hold (D-65). The inventory sets it,
/// and provisioning refuses `demo` and `real` on a server that does not
/// protect them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum ResidentData {
    /// None: the website only.
    Off,
    /// Invented people only.
    Demo,
    /// A village's own residents.
    Real,
}

/// What `serve` needs. It connects with the app role only; the owner role's
/// URL belongs to [`MigrationConfig`].
#[derive(Clone)]
pub struct Config {
    pub database_url: String,
    pub public_origin: Url,
    pub web_internal_url: Url,
    pub purge_token: SecretString,
    pub media_dir: PathBuf,
    pub listen: SocketAddr,
    pub resident_data: ResidentData,
}

impl std::fmt::Debug for Config {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Config")
            .field("database_url", &"[redacted]")
            .field("public_origin", &self.public_origin)
            .field("web_internal_url", &self.web_internal_url)
            .field("purge_token", &"[redacted]")
            .field("media_dir", &self.media_dir)
            .field("listen", &self.listen)
            .field("resident_data", &self.resident_data)
            .finish()
    }
}

impl Config {
    /// Read the configuration from `PRANATA_*` environment variables.
    ///
    /// # Errors
    /// Returns an error when a required variable is missing or malformed.
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|name| std::env::var(name).ok())
    }

    /// Read the configuration through an arbitrary lookup (testable without
    /// touching the process environment).
    ///
    /// # Errors
    /// Returns an error when a required variable is missing or malformed.
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let required = |name: &'static str| get(name).ok_or(ConfigError::Missing(name));
        let listen = get("PRANATA_LISTEN").unwrap_or_else(|| DEFAULT_LISTEN.to_owned());
        Ok(Self {
            database_url: required("PRANATA_DATABASE_URL")?,
            public_origin: public_origin_from_lookup(&get)?,
            web_internal_url: {
                let url = parse_url(
                    "PRANATA_WEB_INTERNAL_URL",
                    &required("PRANATA_WEB_INTERNAL_URL")?,
                )?;
                // Plain HTTP on the pod network; the purger has no TLS support.
                if url.scheme() != "http" {
                    return Err(ConfigError::Invalid {
                        name: "PRANATA_WEB_INTERNAL_URL",
                        reason: "the scheme must be http".to_owned(),
                    });
                }
                url
            },
            purge_token: SecretString::from(required("PRANATA_PURGE_TOKEN")?),
            media_dir: PathBuf::from(required("PRANATA_MEDIA_DIR")?),
            listen: listen
                .parse()
                .map_err(|e: std::net::AddrParseError| ConfigError::Invalid {
                    name: "PRANATA_LISTEN",
                    reason: e.to_string(),
                })?,
            resident_data: match get("PRANATA_RESIDENT_DATA").as_deref() {
                None | Some("" | "off") => ResidentData::Off,
                Some("demo") => ResidentData::Demo,
                Some("real") => ResidentData::Real,
                Some(_) => {
                    return Err(ConfigError::Invalid {
                        name: "PRANATA_RESIDENT_DATA",
                        reason: "use off, demo or real".to_owned(),
                    });
                }
            },
        })
    }
}

/// What `migrate`, `village init` and `user create-admin` need: the owner
/// role's URL and nothing else, so an Installation can keep it out of the
/// environment of the running server.
#[derive(Clone)]
pub struct MigrationConfig {
    pub migration_database_url: String,
}

impl std::fmt::Debug for MigrationConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MigrationConfig")
            .field("migration_database_url", &"[redacted]")
            .finish()
    }
}

impl MigrationConfig {
    /// Read `PRANATA_MIGRATION_DATABASE_URL` from the environment.
    ///
    /// # Errors
    /// Returns an error when the variable is missing.
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|name| std::env::var(name).ok())
    }

    /// Like [`MigrationConfig::from_env`], through an arbitrary lookup.
    ///
    /// # Errors
    /// Returns an error when the variable is missing.
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let name = "PRANATA_MIGRATION_DATABASE_URL";
        Ok(Self {
            migration_database_url: get(name).ok_or(ConfigError::Missing(name))?,
        })
    }
}

/// Read `PRANATA_PUBLIC_ORIGIN` from the environment, for commands that print
/// an address of the Installation.
///
/// # Errors
/// Returns an error when the variable is missing or not a URL.
pub fn public_origin_from_env() -> Result<Url, ConfigError> {
    public_origin_from_lookup(&|name: &str| std::env::var(name).ok())
}

fn public_origin_from_lookup(get: &impl Fn(&str) -> Option<String>) -> Result<Url, ConfigError> {
    let name = "PRANATA_PUBLIC_ORIGIN";
    parse_url(name, &get(name).ok_or(ConfigError::Missing(name))?)
}

fn parse_url(name: &'static str, value: &str) -> Result<Url, ConfigError> {
    value.parse::<Url>().map_err(|e| ConfigError::Invalid {
        name,
        reason: e.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use secrecy::ExposeSecret;

    use super::*;

    fn env() -> HashMap<&'static str, &'static str> {
        HashMap::from([
            ("PRANATA_DATABASE_URL", "postgres://app:apppw@db/pranata"),
            (
                "PRANATA_MIGRATION_DATABASE_URL",
                "postgres://owner:ownerpw@db/pranata",
            ),
            ("PRANATA_PUBLIC_ORIGIN", "https://desa.example"),
            ("PRANATA_WEB_INTERNAL_URL", "http://web:3000"),
            ("PRANATA_PURGE_TOKEN", "s3cret"),
            ("PRANATA_MEDIA_DIR", "/var/lib/pranata/media"),
        ])
    }

    fn load(env: &HashMap<&str, &str>) -> Result<Config, ConfigError> {
        Config::from_lookup(|k| env.get(k).map(|v| (*v).to_owned()))
    }

    #[test]
    fn reads_all_variables_and_defaults_listen() {
        let config = load(&env()).unwrap();
        assert_eq!(config.listen.to_string(), "0.0.0.0:8080");
        assert_eq!(config.purge_token.expose_secret(), "s3cret");
        assert_eq!(config.public_origin.as_str(), "https://desa.example/");
    }

    #[test]
    fn resident_data_is_off_unless_asked_for() {
        let mut env = env();
        assert_eq!(load(&env).unwrap().resident_data, ResidentData::Off);
        for (value, expected) in [
            ("", ResidentData::Off),
            ("off", ResidentData::Off),
            ("demo", ResidentData::Demo),
            ("real", ResidentData::Real),
        ] {
            env.insert("PRANATA_RESIDENT_DATA", value);
            assert_eq!(load(&env).unwrap().resident_data, expected, "{value:?}");
        }
        for value in ["on", "Demo", "true"] {
            env.insert("PRANATA_RESIDENT_DATA", value);
            assert!(matches!(
                load(&env).unwrap_err(),
                ConfigError::Invalid {
                    name: "PRANATA_RESIDENT_DATA",
                    ..
                }
            ));
        }
    }

    #[test]
    fn web_internal_url_must_be_http() {
        let mut env = env();
        env.insert("PRANATA_WEB_INTERNAL_URL", "https://web:3000");
        let err = load(&env).unwrap_err();
        assert!(matches!(
            err,
            ConfigError::Invalid {
                name: "PRANATA_WEB_INTERNAL_URL",
                ..
            }
        ));
    }

    #[test]
    fn missing_variable_is_named() {
        let mut env = env();
        env.remove("PRANATA_PURGE_TOKEN");
        let err = load(&env).unwrap_err();
        assert!(matches!(err, ConfigError::Missing("PRANATA_PURGE_TOKEN")));
    }

    #[test]
    fn serve_config_needs_no_migration_url() {
        let mut env = env();
        env.remove("PRANATA_MIGRATION_DATABASE_URL");
        let config = load(&env).unwrap();
        assert_eq!(config.database_url, "postgres://app:apppw@db/pranata");
    }

    #[test]
    fn migration_config_needs_only_its_url() {
        let only = HashMap::from([(
            "PRANATA_MIGRATION_DATABASE_URL",
            "postgres://owner:ownerpw@db/pranata",
        )]);
        let config =
            MigrationConfig::from_lookup(|k| only.get(k).map(|v| (*v).to_owned())).unwrap();
        assert_eq!(
            config.migration_database_url,
            "postgres://owner:ownerpw@db/pranata"
        );
        let err = MigrationConfig::from_lookup(|_| None).unwrap_err();
        assert!(matches!(
            err,
            ConfigError::Missing("PRANATA_MIGRATION_DATABASE_URL")
        ));
        assert!(!format!("{config:?}").contains("ownerpw"));
    }

    #[test]
    fn debug_output_hides_secrets() {
        let config = load(&env()).unwrap();
        let debug = format!("{config:?}");
        for secret in ["s3cret", "apppw", "ownerpw"] {
            assert!(!debug.contains(secret), "leaked {secret}");
        }
    }
}
