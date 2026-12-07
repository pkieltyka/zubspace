//! The zone's news, shown when a player enters the zone.
//!
//! The original client opened a news window on entering a zone. Here the
//! client asks the server for the news (`0x0d`) once per arena join, after the
//! map is ready, and the server answers with a `0x10` file transfer. The page
//! shows the text in a panel (`zubspaceCreateNewsPanel` in
//! `js/zubspace_menu.js`) as plain text, so a news file can never inject
//! markup; long news wraps and scrolls. The panel never blocks game input: the
//! next key press closes it and still reaches the game. The page opens it by
//! itself only when this browser has not seen that exact news for the zone
//! yet. Esc menu I reopens it.

use super::*;
use crate::protocol::ServerFileTransfer;

/// Most news text the client keeps and shows. Bundled news may be up to
/// 256 KiB, but a news window that long is never meant to be read.
pub(crate) const MAX_ZONE_NEWS_TEXT_BYTES: usize = 64 * 1024;

#[derive(Debug, Default)]
pub(crate) struct ZoneNews {
    /// Ask the server for the news once this join's map is ready.
    request_pending: bool,
    /// The answer to a join's request may open the dialog by itself.
    open_automatically: bool,
    /// The player asked to see news that had not arrived yet.
    open_on_arrival: bool,
    /// This join's news text, once received.
    text: Option<String>,
}

impl ZoneNews {
    /// A new arena join: forget the previous zone's news and ask again.
    pub(crate) fn observe_joined_arena(&mut self) {
        *self = Self {
            request_pending: true,
            open_automatically: true,
            ..Self::default()
        };
    }

    /// Whether to send the news request now. It stays pending until it is
    /// sent, so a full outgoing queue only delays it.
    pub(crate) fn request_due(&self, map_ready: bool) -> bool {
        self.request_pending && map_ready
    }

    pub(crate) fn mark_requested(&mut self) {
        self.request_pending = false;
    }

    /// Stores a received news file. Returns the text to show and whether the
    /// page may open it by itself, or `None` when nothing should open.
    pub(crate) fn receive(&mut self, file: &ServerFileTransfer) -> Option<(&str, bool)> {
        if !is_news_file(&file.filename) {
            return None;
        }
        let automatic = std::mem::take(&mut self.open_automatically);
        let requested = std::mem::take(&mut self.open_on_arrival);
        self.text = Some(news_text(&file.data));
        (automatic || requested).then(|| (self.text.as_deref().unwrap_or_default(), !requested))
    }

    /// Esc menu I. Returns the text to show, or `None` (and remembers to show
    /// it on arrival) when the news has not arrived yet.
    pub(crate) fn open(&mut self) -> Option<&str> {
        if self.text.is_none() {
            self.open_on_arrival = true;
        }
        self.text.as_deref()
    }
}

/// The server sends only news through `0x10`; any `.txt` it sends is news.
/// An empty name parses as the protocol's default `News.txt`.
fn is_news_file(filename: &str) -> bool {
    filename
        .rsplit_once('.')
        .is_some_and(|(stem, extension)| !stem.is_empty() && extension.eq_ignore_ascii_case("txt"))
}

/// Decodes news bytes for display. SubSpace news files are 8-bit text, so
/// each byte maps to the Latin-1 character with that value, which also
/// covers plain ASCII. Line ends become `\n`; other control characters are
/// dropped, keeping tabs; trailing blank space is trimmed; and the text is
/// capped at [`MAX_ZONE_NEWS_TEXT_BYTES`].
pub(crate) fn news_text(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len().min(MAX_ZONE_NEWS_TEXT_BYTES));
    let mut previous_cr = false;
    for &byte in bytes {
        let character = match byte {
            b'\r' => '\n',
            b'\n' if previous_cr => {
                previous_cr = false;
                continue;
            }
            b'\n' | b'\t' => char::from(byte),
            0x00..=0x1f | 0x7f..=0x9f => {
                previous_cr = false;
                continue;
            }
            _ => char::from(byte),
        };
        previous_cr = byte == b'\r';
        if text.len() + character.len_utf8() > MAX_ZONE_NEWS_TEXT_BYTES {
            break;
        }
        text.push(character);
    }
    text.truncate(text.trim_end().len());
    text
}

impl Game {
    /// Sends this join's news request once the zone map is ready.
    #[cfg(target_arch = "wasm32")]
    pub(in crate::game) fn send_zone_news_request_if_due(
        &mut self,
        browser: &mut BrowserNetworkClient,
    ) {
        if !browser.login_sent || !self.zone_news.request_due(self.network_zone_map_ready) {
            return;
        }
        match browser.client.send_news_request() {
            Ok(()) => self.zone_news.mark_requested(),
            Err(error) => tracing::debug!(%error, "zone news request deferred by transport"),
        }
    }

    pub(in crate::game) fn receive_zone_news(&mut self, file: &ServerFileTransfer) {
        if let Some((text, automatic)) = self.zone_news.receive(file) {
            crate::browser_metrics::show_zone_news(text, automatic);
        }
    }

    /// Esc menu I: shows the zone news.
    pub(in crate::game) fn open_zone_news(&mut self) {
        match self.zone_news.open() {
            Some(text) => crate::browser_metrics::show_zone_news(text, false),
            None => self.push_notification("The zone news has not arrived yet.", ORANGE),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, data: &[u8]) -> ServerFileTransfer {
        ServerFileTransfer {
            filename: name.to_string(),
            data: data.to_vec(),
        }
    }

    #[test]
    fn news_text_is_plain_latin1_with_unix_line_ends() {
        assert_eq!(news_text(b"Hello\r\nworld\rthere\n"), "Hello\nworld\nthere");
        assert_eq!(news_text(b"a\tb\x00c\x1bd\x7fe"), "a\tbcde");
        assert_eq!(news_text(b"caf\xe9 \xa9"), "caf\u{e9} \u{a9}");
        assert_eq!(news_text(b"<b>tag</b> & stuff"), "<b>tag</b> & stuff");
        assert_eq!(news_text(b"news\n\n  \n"), "news");
        let long = vec![b'x'; MAX_ZONE_NEWS_TEXT_BYTES + 100];
        assert_eq!(news_text(&long).len(), MAX_ZONE_NEWS_TEXT_BYTES);
        let long_latin1 = vec![0xe9; MAX_ZONE_NEWS_TEXT_BYTES];
        let decoded = news_text(&long_latin1);
        assert!(decoded.len() <= MAX_ZONE_NEWS_TEXT_BYTES);
        assert_eq!(decoded.len(), MAX_ZONE_NEWS_TEXT_BYTES);
    }

    #[test]
    fn news_files_are_text_files() {
        assert!(is_news_file("news.txt"));
        assert!(is_news_file("News.TXT"));
        assert!(is_news_file("17th.txt"));
        assert!(!is_news_file("pub.lvl"));
        assert!(!is_news_file(".txt"));
        assert!(!is_news_file("news"));
    }

    #[test]
    fn each_join_requests_news_once_the_map_is_ready() {
        let mut news = ZoneNews::default();
        assert!(!news.request_due(true));
        news.observe_joined_arena();
        assert!(!news.request_due(false));
        assert!(news.request_due(true));
        news.mark_requested();
        assert!(!news.request_due(true));
        news.observe_joined_arena();
        assert!(news.request_due(true));
    }

    #[test]
    fn join_news_opens_automatically_and_menu_news_on_request() {
        let mut news = ZoneNews::default();
        news.observe_joined_arena();
        assert_eq!(
            news.receive(&file("news.txt", b"Hi\r\n")),
            Some(("Hi", true))
        );
        // A later copy (for example a repeat request) does not reopen it.
        assert_eq!(news.receive(&file("news.txt", b"Hi")), None);
        assert_eq!(news.open(), Some("Hi"));
        assert_eq!(news.receive(&file("pub.lvl", b"map")), None);

        // Asking from the menu before the news arrives opens it on arrival,
        // as an explicit request rather than an automatic one.
        news.observe_joined_arena();
        assert_eq!(news.open(), None);
        assert_eq!(
            news.receive(&file("news.txt", b"Later")),
            Some(("Later", false))
        );
    }
}
