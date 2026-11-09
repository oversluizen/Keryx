//! Podcast RSS 2.0 feed generator and Cloudflare R2 / S3 object upload descriptors (`TC-KRX-024`).
//!
//! Generates an iTunes/Spotify-compliant RSS 2.0 XML document (`podcast.xml`) anchored to
//! [`ChurchProfile`] metadata (`Evangelische Baptistengemeente Het Baken`, `www.ebghetbaken.nl`)
//! so episodes syndicate automatically to Spotify, Apple Podcasts, YouTube Music, and the church website.

use crate::config::{ChurchProfile, TimeScales};
use crate::domain::ChapterItem;
use crate::error::KeryxError;
use serde::{Deserialize, Serialize};

/// Metadata for a single published sermon podcast episode.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PodcastEpisodeMeta {
    /// Globally unique identifier for the episode (`<guid isPermaLink="false">`).
    pub episode_guid: String,
    /// Episode title.
    pub title: String,
    /// Preacher / speaker name (`<itunes:author>`).
    pub speaker: String,
    /// Episode summary / notes.
    pub description: String,
    /// Publication date in RFC 2822 format.
    pub pub_date_rfc2822: String,
    /// Public HTTPS URL of the restored MP3 file on R2/S3.
    pub audio_url: String,
    /// Size of the MP3 file in bytes.
    pub audio_length_bytes: u64,
    /// Total duration of the restored sermon audio in seconds.
    pub duration_seconds: u64,
    /// Chronological chapter markers included in show notes.
    pub chapters: Vec<ChapterItem>,
}

/// Target podcast syndication channels enabled in Keryx Studio.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PodcastChannelTargets {
    /// Syndicate to Spotify for Podcasters via RSS.
    pub spotify_enabled: bool,
    /// Syndicate to Apple Podcasts Connect via RSS.
    pub apple_podcasts_enabled: bool,
    /// Syndicate to YouTube Music (Podcast playlist & RSS).
    pub youtube_music_enabled: bool,
    /// Publish feed on `ebghetbaken.nl`.
    pub website_rss_enabled: bool,
}

/// Object upload descriptor for Cloudflare R2 / S3 compatible storage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct R2UploadDescriptor {
    /// Target R2/S3 bucket name.
    pub bucket: String,
    /// Object key inside the bucket.
    pub object_key: String,
    /// MIME Content-Type header.
    pub content_type: String,
    /// Publicly reachable HTTPS URL after upload.
    pub public_url: String,
}

/// Builder for iTunes/Spotify RSS 2.0 XML feeds and R2/S3 upload descriptors.
pub struct PodcastFeedBuilder;

impl PodcastFeedBuilder {
    /// Formats a duration in seconds as `HH:MM:SS` for `<itunes:duration>`.
    pub fn format_itunes_duration(duration_seconds: u64) -> String {
        let total_minutes = duration_seconds / TimeScales::seconds_per_minute();
        let secs = duration_seconds % TimeScales::seconds_per_minute();
        let hours = total_minutes / TimeScales::minutes_per_hour();
        let mins = total_minutes % TimeScales::minutes_per_hour();
        format!("{hours:02}:{mins:02}:{secs:02}")
    }

    /// Escapes special XML characters (`&`, `<`, `>`, `"`, `'`).
    pub fn escape_xml(input: &str) -> String {
        input
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
            .replace('\'', "&apos;")
    }

    /// Generates a complete iTunes & Spotify compliant RSS 2.0 XML document.
    pub fn build_rss_xml(
        profile: &ChurchProfile,
        feed_url: &str,
        cover_image_url: &str,
        episodes: &[PodcastEpisodeMeta],
    ) -> Result<String, KeryxError> {
        if feed_url.trim().is_empty() {
            return Err(KeryxError::Validation(
                "Podcast feed_url must not be empty".to_string(),
            ));
        }
        if episodes.is_empty() {
            return Err(KeryxError::Validation(
                "Podcast feed requires at least one episode".to_string(),
            ));
        }

        let church_title = Self::escape_xml(&format!("Preken — {}", profile.church_name));
        let church_name = Self::escape_xml(&profile.church_name);
        let website = Self::escape_xml(&profile.website_url);
        let feed_href = Self::escape_xml(feed_url);
        let cover_href = Self::escape_xml(cover_image_url);

        let mut items_xml = String::new();
        for ep in episodes {
            let ep_title = Self::escape_xml(&ep.title);
            let ep_speaker = Self::escape_xml(&ep.speaker);
            let ep_guid = Self::escape_xml(&ep.episode_guid);
            let ep_audio = Self::escape_xml(&ep.audio_url);
            let ep_duration = Self::format_itunes_duration(ep.duration_seconds);

            let mut full_desc = ep.description.clone();
            if !ep.chapters.is_empty() {
                full_desc.push_str("\n\nHoofdstukken:\n");
                for ch in &ep.chapters {
                    full_desc.push_str(&format!("{} {}\n", ch.timestamp_str, ch.title));
                }
            }
            let escaped_desc = Self::escape_xml(full_desc.trim());

            items_xml.push_str(&format!(
                "    <item>\n\
                 \x20     <title>{ep_title}</title>\n\
                 \x20     <itunes:author>{ep_speaker}</itunes:author>\n\
                 \x20     <description>{escaped_desc}</description>\n\
                 \x20     <pubDate>{}</pubDate>\n\
                 \x20     <guid isPermaLink=\"false\">{ep_guid}</guid>\n\
                 \x20     <enclosure url=\"{ep_audio}\" length=\"{}\" type=\"audio/mpeg\"/>\n\
                 \x20     <itunes:duration>{ep_duration}</itunes:duration>\n\
                 \x20     <itunes:explicit>false</itunes:explicit>\n\
                 \x20   </item>\n",
                ep.pub_date_rfc2822, ep.audio_length_bytes
            ));
        }

        let xml = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <rss version=\"2.0\" xmlns:itunes=\"http://www.itunes.com/dtds/podcast-1.0.dtd\" xmlns:atom=\"http://www.w3.org/2005/Atom\">\n\
             \x20 <channel>\n\
             \x20   <title>{church_title}</title>\n\
             \x20   <link>{website}</link>\n\
             \x20   <language>nl-NL</language>\n\
             \x20   <itunes:author>{church_name}</itunes:author>\n\
             \x20   <description>Wekelijkse preken en bijbelstudies van {church_name} ({website}).</description>\n\
             \x20   <itunes:explicit>false</itunes:explicit>\n\
             \x20   <itunes:category text=\"Religion &amp; Spirituality\">\n\
             \x20     <itunes:category text=\"Christianity\"/>\n\
             \x20   </itunes:category>\n\
             \x20   <itunes:image href=\"{cover_href}\"/>\n\
             \x20   <atom:link href=\"{feed_href}\" rel=\"self\" type=\"application/rss+xml\"/>\n\
             {items_xml}\
             \x20 </channel>\n\
             </rss>\n"
        );

        Ok(xml)
    }

    /// Builds the R2/S3 upload descriptors for both the episode MP3 and `podcast.xml`.
    pub fn build_r2_upload_descriptors(
        bucket: &str,
        public_base_url: &str,
        episode_slug: &str,
    ) -> Result<(R2UploadDescriptor, R2UploadDescriptor), KeryxError> {
        if bucket.trim().is_empty() || episode_slug.trim().is_empty() {
            return Err(KeryxError::Validation(
                "R2 bucket and episode_slug must not be empty".to_string(),
            ));
        }
        let base = public_base_url.trim_end_matches('/');
        let mp3_key = format!("episodes/{episode_slug}.mp3");
        let mp3_desc = R2UploadDescriptor {
            bucket: bucket.to_string(),
            object_key: mp3_key.clone(),
            content_type: "audio/mpeg".to_string(),
            public_url: format!("{base}/{mp3_key}"),
        };
        let xml_desc = R2UploadDescriptor {
            bucket: bucket.to_string(),
            object_key: "podcast.xml".to_string(),
            content_type: "application/rss+xml".to_string(),
            public_url: format!("{base}/podcast.xml"),
        };
        Ok((mp3_desc, xml_desc))
    }
}
