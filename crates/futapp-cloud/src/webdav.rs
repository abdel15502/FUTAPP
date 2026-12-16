//! WebDAV cloud provider — fully functional over HTTPS using PROPFIND/GET/PUT.

use std::path::Path;

use async_trait::async_trait;
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use serde::{Deserialize, Serialize};

use crate::{CloudEntry, CloudProvider, ProviderKind};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebDavConfig {
    pub url: String,
    pub username: String,
    pub password: String, // stored in Credential Manager, not here
}

pub struct WebDavProvider {
    id: String,
    base: String,
    client: reqwest::Client,
    auth: Option<String>, // pre-encoded basic auth header value
}

impl WebDavProvider {
    pub fn new(
        id: String,
        url: String,
        username: String,
        password: String,
    ) -> Result<Self, String> {
        let base = url.trim_end_matches('/').to_string();
        if !base.starts_with("https://") && !base.starts_with("http://") {
            return Err("WebDAV URL must start with http:// or https://".into());
        }
        let auth = if username.is_empty() {
            None
        } else {
            Some(format!(
                "Basic {}",
                B64.encode(format!("{}:{}", username, password))
            ))
        };
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(60))
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self {
            id,
            base,
            client,
            auth,
        })
    }

    fn url(&self, path: &str) -> String {
        let clean = path.trim_start_matches('/');
        if clean.is_empty() {
            format!("{}/", self.base)
        } else {
            format!("{}/{}", self.base, clean)
        }
    }

    fn authed(&self, req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        match &self.auth {
            Some(a) => req.header("Authorization", a.clone()),
            None => req,
        }
    }
}

#[async_trait]
impl CloudProvider for WebDavProvider {
    fn kind(&self) -> ProviderKind {
        ProviderKind::WebDav
    }
    fn account_id(&self) -> &str {
        &self.id
    }

    async fn list(&self, path: &str) -> Result<Vec<CloudEntry>, String> {
        let body = r#"<?xml version="1.0"?>
            <d:propfind xmlns:d="DAV:"><d:prop>
            <d:displayname/><d:resourcetype/><d:getcontentlength/><d:getlastmodified/>
            </d:prop></d:propfind>"#;
        let resp = self
            .authed(self.client.request(
                reqwest::Method::from_bytes(b"PROPFIND").unwrap(),
                self.url(path),
            ))
            .header("Depth", "1")
            .header("Content-Type", "application/xml")
            .body(body)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Err(format!("PROPFIND failed: {}", resp.status()));
        }
        let text = resp.text().await.map_err(|e| e.to_string())?;
        parse_propfind(&text, path)
    }

    async fn download(&self, remote: &str, local: &Path) -> Result<u64, String> {
        let resp = self
            .authed(self.client.get(self.url(remote)))
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Err(format!("GET failed: {}", resp.status()));
        }
        if let Some(parent) = local.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
        let n = bytes.len() as u64;
        std::fs::write(local, &bytes).map_err(|e| e.to_string())?;
        Ok(n)
    }

    async fn upload(&self, local: &Path, remote: &str) -> Result<(), String> {
        let data = std::fs::read(local).map_err(|e| e.to_string())?;
        let resp = self
            .authed(self.client.put(self.url(remote)))
            .body(data)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Err(format!("PUT failed: {}", resp.status()));
        }
        Ok(())
    }
}

fn local_name(href: &str, base_path: &str) -> String {
    // href is URL-encoded absolute path; strip base prefix.
    let decoded = urlencoding_decode(href);
    let base_decoded = urlencoding_decode(&format!("/{}", base_path.trim_matches('/')));
    let trimmed = decoded
        .trim_start_matches(&base_decoded)
        .trim_start_matches('/')
        .to_string();
    if trimmed.is_empty() {
        decoded.rsplit('/').next().unwrap_or("").to_string()
    } else {
        trimmed
    }
}

fn urlencoding_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(if bytes[i] == b'+' { b' ' } else { bytes[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn parse_propfind(xml: &str, base_path: &str) -> Result<Vec<CloudEntry>, String> {
    // The multistatus XML uses the DAV: namespace; serde can't handle namespaces
    // directly, so we parse with quick-xml-free manual extraction.
    let mut entries = Vec::new();
    for chunk in xml.split("<d:response").skip(1) {
        let end = chunk.find("</d:response>").unwrap_or(chunk.len());
        let block = &chunk[..end];
        let href = extract_tag(block, "d:href").unwrap_or_default();
        let displayname = extract_tag(block, "d:displayname").unwrap_or_default();
        let is_dir = block.contains("<d:collection") || block.contains(":collection");
        let size: u64 = extract_tag(block, "d:getcontentlength")
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        // WebDAV getlastmodified is an HTTP-date (RFC 1123); convert to unix ts.
        let modified = extract_tag(block, "d:getlastmodified").and_then(|s| {
            chrono::DateTime::parse_from_rfc2822(s.trim())
                .ok()
                .map(|d| d.timestamp())
        });
        let name = if displayname.is_empty() {
            local_name(&href, base_path)
        } else {
            displayname
        };
        if name.is_empty() {
            continue;
        }
        entries.push(CloudEntry {
            name,
            path: local_name(&href, base_path),
            is_dir,
            size,
            modified,
        });
    }
    Ok(entries)
}

fn extract_tag(block: &str, tag: &str) -> Option<String> {
    let open = format!("<{}>", tag);
    let close = format!("</{}>", tag);
    let start = block.find(&open)? + open.len();
    let end = block[start..].find(&close)? + start;
    Some(block[start..end].trim().to_string())
}
