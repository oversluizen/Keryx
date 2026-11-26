//! Live Cloudflare R2 / S3 AWS SigV4 Presigned Podcast Uploader (`rusty-s3`)
//! and Lossless RSS 2.0 XML Episode Merger (`quick-xml`) (`WP-4.1 / TC-KRX-045`).
//!
//! Normative References:
//! - SPEC-001 §3.1 & §14 (`REQ-KRX-045-01`, `REQ-KRX-045-02`, `REQ-KRX-045-04`)
//! - GL-1015 (Zero Secret Leakage, Zero Unwrap, eSLOC < 300)

use crate::config::{ChurchProfile, TimeScales};
use crate::error::KeryxError;
use crate::services::{
    HttpBody, HttpMethod, HttpRequest, HttpTransport, PodcastEpisodeMeta, PodcastFeedBuilder,
};
use quick_xml::events::Event;
use quick_xml::Reader;
use rusty_s3::{Bucket, Credentials, S3Action, UrlStyle};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::time::Duration;

/// Connection and credential configuration for Cloudflare R2 / S3 (`REQ-KRX-045-01`).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct R2StorageConfig {
    /// S3-compatible endpoint URL (e.g. `"https://<account>.r2.cloudflarestorage.com"`).
    pub endpoint_url: String,
    /// Target bucket name.
    pub bucket: String,
    /// S3 region (typically `"auto"` for Cloudflare R2).
    pub region: String,
    /// Access key ID.
    pub access_key_id: String,
    /// Secret access key (redacted in `Debug` output).
    pub secret_access_key: String,
    /// Publicly reachable CDN/custom-domain base URL.
    pub public_base_url: String,
}

impl fmt::Debug for R2StorageConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("R2StorageConfig")
            .field("endpoint_url", &self.endpoint_url)
            .field("bucket", &self.bucket)
            .field("region", &self.region)
            .field("access_key_id", &self.access_key_id)
            .field("secret_access_key", &"<redacted>")
            .field("public_base_url", &self.public_base_url)
            .finish()
    }
}

impl PodcastFeedBuilder {
    /// Generates an AWS Signature V4 presigned `PUT` URL via COTS `rusty-s3` (`REQ-KRX-045-01`).
    pub fn presign_r2_put_url(
        r2_cfg: &R2StorageConfig,
        object_key: &str,
        ttl_secs: u64,
    ) -> Result<String, KeryxError> {
        let endpoint = url::Url::parse(&r2_cfg.endpoint_url).map_err(|e| {
            KeryxError::Validation(format!(
                "Ongeldige R2 endpoint_url '{}': {e}",
                r2_cfg.endpoint_url
            ))
        })?;
        let bucket = Bucket::new(
            endpoint,
            UrlStyle::Path,
            r2_cfg.bucket.clone(),
            r2_cfg.region.clone(),
        )
        .map_err(|e| KeryxError::Validation(format!("Ongeldige R2 bucket configuratie: {e}")))?;
        let creds = Credentials::new(
            r2_cfg.access_key_id.clone(),
            r2_cfg.secret_access_key.clone(),
        );
        let action = bucket.put_object(Some(&creds), object_key);
        Ok(action.sign(Duration::from_secs(ttl_secs)).to_string())
    }

    /// Parses `<item>` episodes from an RSS 2.0 XML document via COTS `quick-xml` (`REQ-KRX-045-02`).
    pub fn parse_episodes_from_rss_xml(xml: &str) -> Result<Vec<PodcastEpisodeMeta>, KeryxError> {
        let mut reader = Reader::from_str(xml);
        reader.config_mut().trim_text(true);
        let mut episodes = Vec::new();
        let mut in_item = false;
        let mut cur_tag = String::new();
        let mut cur = Self::empty_episode_meta();

        loop {
            match reader.read_event() {
                Ok(Event::Start(e)) => {
                    let name = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                    if name == "item" {
                        in_item = true;
                        cur = Self::empty_episode_meta();
                    } else if in_item {
                        if name == "enclosure" {
                            Self::extract_enclosure_attrs(&e, &mut cur);
                        }
                        cur_tag = name;
                    }
                }
                Ok(Event::Empty(e)) if in_item => {
                    if e.name().as_ref() == b"enclosure" {
                        Self::extract_enclosure_attrs(&e, &mut cur);
                    }
                }
                Ok(Event::Text(t)) if in_item => {
                    let text = t.unescape().map_err(|e| {
                        KeryxError::Validation(format!("Ongeldige XML tekst-entiteit: {e}"))
                    })?;
                    match cur_tag.as_str() {
                        "title" => cur.title = text.into_owned(),
                        "itunes:author" => cur.speaker = text.into_owned(),
                        "description" => cur.description = text.into_owned(),
                        "pubDate" => cur.pub_date_rfc2822 = text.into_owned(),
                        "guid" => cur.episode_guid = text.into_owned(),
                        "itunes:duration" => cur.duration_seconds = Self::parse_hh_mm_ss(&text),
                        _ => {}
                    }
                }
                Ok(Event::End(e)) => {
                    let name = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                    if name == "item" && in_item {
                        in_item = false;
                        episodes.push(cur.clone());
                    }
                    cur_tag.clear();
                }
                Ok(Event::Eof) => break,
                Err(e) => {
                    return Err(KeryxError::Validation(format!(
                        "Ongeldige RSS 2.0 XML syntaxis: {e}"
                    )))
                }
                _ => {}
            }
        }
        Ok(episodes)
    }

    fn empty_episode_meta() -> PodcastEpisodeMeta {
        PodcastEpisodeMeta {
            episode_guid: String::new(),
            title: String::new(),
            speaker: String::new(),
            description: String::new(),
            pub_date_rfc2822: String::new(),
            audio_url: String::new(),
            audio_length_bytes: 0,
            duration_seconds: 0,
            chapters: Vec::new(),
        }
    }

    fn extract_enclosure_attrs(
        e: &quick_xml::events::BytesStart<'_>,
        cur: &mut PodcastEpisodeMeta,
    ) {
        for attr in e.attributes().flatten() {
            let key = attr.key.as_ref();
            let val = String::from_utf8_lossy(&attr.value).into_owned();
            if key == b"url" {
                cur.audio_url = val;
            } else if key == b"length" {
                cur.audio_length_bytes = val.parse::<u64>().unwrap_or(0);
            }
        }
    }

    fn parse_hh_mm_ss(s: &str) -> u64 {
        let spm = TimeScales::seconds_per_minute();
        let mph = TimeScales::minutes_per_hour();
        let parts: Vec<u64> = s
            .trim()
            .split(':')
            .filter_map(|p| p.parse::<u64>().ok())
            .collect();
        match parts.as_slice() {
            [h, m, sec] => h * mph * spm + m * spm + sec,
            [m, sec] => m * spm + sec,
            [sec] => *sec,
            _ => 0,
        }
    }

    /// Enforces Controle 2 (`gate2_approved`), merges `new_episode` with any existing `podcast.xml` via `quick-xml`,
    /// and uploads the MP3 + `podcast.xml` to Cloudflare R2 / S3 using SigV4 presigned `PUT` URLs (`REQ-KRX-045-01`).
    pub fn publish_episode_and_feed_to_r2(
        transport: &dyn HttpTransport,
        r2_cfg: &R2StorageConfig,
        profile: &ChurchProfile,
        feed_url: &str,
        cover_image_url: &str,
        existing_rss_xml: Option<&str>,
        new_episode: &PodcastEpisodeMeta,
        mp3_bytes: &[u8],
        gate2_approved: bool,
    ) -> Result<String, KeryxError> {
        if !gate2_approved {
            return Err(KeryxError::GateNotApproved {
                gate: "Controle 2 (Tekst & Podcast Metadata)".to_string(),
                details: "Controle 2 moet eerst door een mens worden goedgekeurd vóór R2 Podcast-publicatie"
                    .to_string(),
            });
        }

        let mut merged = vec![new_episode.clone()];
        if let Some(raw_xml) = existing_rss_xml {
            if !raw_xml.trim().is_empty() {
                for ep in Self::parse_episodes_from_rss_xml(raw_xml)? {
                    if ep.episode_guid != new_episode.episode_guid {
                        merged.push(ep);
                    }
                }
            }
        }

        let updated_xml = Self::build_rss_xml(profile, feed_url, cover_image_url, &merged)?;
        let (mp3_desc, xml_desc) = Self::build_r2_upload_descriptors(
            &r2_cfg.bucket,
            &r2_cfg.public_base_url,
            &new_episode.episode_guid,
        )?;
        let ttl = TimeScales::seconds_per_minute() * TimeScales::minutes_per_hour();

        let mp3_put_url = Self::presign_r2_put_url(r2_cfg, &mp3_desc.object_key, ttl)?;
        let mut mp3_req = HttpRequest::new(HttpMethod::Put, mp3_put_url)
            .with_header("Content-Type", &mp3_desc.content_type);
        mp3_req.body = HttpBody::Bytes(mp3_bytes.to_vec());
        let mp3_resp = transport.send(&mp3_req)?;
        if !mp3_resp.is_success() {
            return Err(KeryxError::Validation(format!(
                "R2 MP3 upload mislukt (HTTP {}): {}",
                mp3_resp.status, mp3_resp.body
            )));
        }

        let xml_put_url = Self::presign_r2_put_url(r2_cfg, &xml_desc.object_key, ttl)?;
        let mut xml_req = HttpRequest::new(HttpMethod::Put, xml_put_url)
            .with_header("Content-Type", &xml_desc.content_type);
        xml_req.body = HttpBody::Bytes(updated_xml.as_bytes().to_vec());
        let xml_resp = transport.send(&xml_req)?;
        if !xml_resp.is_success() {
            return Err(KeryxError::Validation(format!(
                "R2 podcast.xml upload mislukt (HTTP {}): {}",
                xml_resp.status, xml_resp.body
            )));
        }

        Ok(updated_xml)
    }
}
