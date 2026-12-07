//! Zones hosted by other Zubspace instances.
//!
//! A server process plays the zones in its own catalog (its embedded zones and
//! `zone_bundle_root` bundles). Operators can also declare zones that a
//! different, complete Zubspace instance hosts, on the same machine or another
//! one, with `[[remote_zone]]` tables in the server config:
//!
//! ```toml
//! [[remote_zone]]
//! id = "17th-parallel"
//! display_name = "17th Parallel"
//! url = "https://17th.example.com/"
//! server_url = "https://17th-server.example.com"   # optional, for live counts
//! ```
//!
//! `/v1/zones` publishes them as `remote_zones`, and the main menu's Zone
//! picker links to `url` instead of joining here. A remote declaration wins
//! over a local zone with the same id: this server neither lists that local
//! zone nor lets a login switch to it.

use serde_json::{Value, json};

/// Matches the zone catalog's own limit.
pub(crate) const MAX_REMOTE_ZONES: usize = 64;
const MAX_URL_BYTES: usize = 512;
const MAX_ZONE_ID_BYTES: usize = 15;
const MAX_DISPLAY_NAME_BYTES: usize = 32;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct RemoteZone {
    /// Zone id on the remote instance, passed there as `?zone=<id>`.
    pub(crate) id: String,
    /// Name the picker shows.
    pub(crate) display_name: String,
    /// The remote instance's page; the picker navigates here.
    pub(crate) url: String,
    /// The remote instance's game server, whose public `/v1/zones/<id>` the
    /// menu reads for a live player count. Optional.
    pub(crate) server_url: Option<String>,
}

impl RemoteZone {
    /// Applies one `key = value` line of a `[[remote_zone]]` table. The value
    /// is already unquoted.
    pub(crate) fn set(&mut self, key: &str, value: String) -> Result<(), String> {
        match key {
            "id" => self.id = value,
            "display_name" => self.display_name = value,
            "url" => self.url = value,
            "server_url" => {
                self.server_url =
                    Some(value.trim_end_matches('/').to_string()).filter(|value| !value.is_empty());
            }
            _ => return Err(format!("unsupported remote_zone key {key:?}")),
        }
        Ok(())
    }

    fn validate(&self) -> Result<(), String> {
        let label = if self.id.is_empty() {
            "remote_zone".to_string()
        } else {
            format!("remote_zone {:?}", self.id)
        };
        if self.id.is_empty() || self.display_name.is_empty() || self.url.is_empty() {
            return Err(format!("{label} needs id, display_name and url"));
        }
        if self.id.len() > MAX_ZONE_ID_BYTES
            || self.id.starts_with('-')
            || self.id.ends_with('-')
            || !self
                .id
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        {
            return Err(format!(
                "{label}: id must be 1-15 lowercase letters, digits or hyphens, not starting or ending with a hyphen"
            ));
        }
        if self.display_name.len() > MAX_DISPLAY_NAME_BYTES
            || !self
                .display_name
                .bytes()
                .all(|byte| (0x20..0x7f).contains(&byte))
            || self.display_name.trim() != self.display_name
        {
            return Err(format!(
                "{label}: display_name must be 1-32 printable ASCII characters without edge spaces"
            ));
        }
        validate_http_url(&label, "url", &self.url)?;
        if let Some(server_url) = &self.server_url {
            validate_http_url(&label, "server_url", server_url)?;
        }
        Ok(())
    }

    fn catalog_json(&self) -> Value {
        let mut zone = json!({
            "id": self.id,
            "display_name": self.display_name,
            "url": self.url,
        });
        if let Some(server_url) = &self.server_url {
            zone["server_url"] = json!(server_url);
        }
        zone
    }
}

fn validate_http_url(label: &str, key: &str, url: &str) -> Result<(), String> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"));
    let host = rest.and_then(|rest| rest.split(['/', '?', '#']).next());
    if url.len() > MAX_URL_BYTES
        || host.is_none_or(str::is_empty)
        || url.bytes().any(|byte| !(0x21..0x7f).contains(&byte))
    {
        return Err(format!(
            "{label}: {key} must be an absolute http:// or https:// URL of at most {MAX_URL_BYTES} bytes"
        ));
    }
    Ok(())
}

/// Checks every declaration and that ids are unique. Collisions with local
/// zone ids are allowed; the remote declaration wins.
pub(crate) fn validate_remote_zones(zones: &[RemoteZone]) -> Result<(), String> {
    if zones.len() > MAX_REMOTE_ZONES {
        return Err(format!(
            "at most {MAX_REMOTE_ZONES} remote_zone entries are allowed, got {}",
            zones.len()
        ));
    }
    for (index, zone) in zones.iter().enumerate() {
        zone.validate()?;
        if zones[..index].iter().any(|other| other.id == zone.id) {
            return Err(format!("remote_zone {:?} is declared twice", zone.id));
        }
    }
    Ok(())
}

/// The `remote_zones` array of `/v1/zones`, in declaration order.
pub(crate) fn remote_zones_json(zones: &[RemoteZone]) -> Value {
    Value::Array(zones.iter().map(RemoteZone::catalog_json).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zone(id: &str, url: &str) -> RemoteZone {
        RemoteZone {
            id: id.into(),
            display_name: "Remote Zone".into(),
            url: url.into(),
            server_url: None,
        }
    }

    #[test]
    fn declarations_are_validated() {
        assert!(validate_remote_zones(&[zone("far-zone", "https://far.example.com/")]).is_ok());
        assert!(validate_remote_zones(&[zone("far-zone", "http://127.0.0.1:7200/")]).is_ok());
        for bad_url in [
            "javascript:alert(1)",
            "ftp://far.example.com/",
            "https://",
            "https:///path",
            "https://far example.com/",
        ] {
            assert!(
                validate_remote_zones(&[zone("far-zone", bad_url)]).is_err(),
                "{bad_url}"
            );
        }
        for bad_id in [
            "",
            "Far",
            "-far",
            "far-",
            "way-too-long-zone-id",
            "far_zone",
        ] {
            assert!(
                validate_remote_zones(&[zone(bad_id, "https://far.example.com/")]).is_err(),
                "{bad_id:?}"
            );
        }
        let twice = [
            zone("far-zone", "https://a.example.com/"),
            zone("far-zone", "https://b.example.com/"),
        ];
        assert!(validate_remote_zones(&twice).unwrap_err().contains("twice"));
        let mut missing_name = zone("far-zone", "https://far.example.com/");
        missing_name.display_name.clear();
        assert!(validate_remote_zones(&[missing_name]).is_err());
    }

    #[test]
    fn server_url_is_optional_and_published_without_a_trailing_slash() {
        let mut far = zone("far-zone", "https://far.example.com/");
        far.set("server_url", "https://far-server.example.com/".into())
            .unwrap();
        assert!(far.set("color", "blue".into()).is_err());
        assert_eq!(
            remote_zones_json(&[far, zone("near", "http://127.0.0.1:7200/")]),
            json!([
                {"id":"far-zone","display_name":"Remote Zone","url":"https://far.example.com/","server_url":"https://far-server.example.com"},
                {"id":"near","display_name":"Remote Zone","url":"http://127.0.0.1:7200/"}
            ])
        );
    }
}
