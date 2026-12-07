//! Incremental parsers for streamed HTTP bodies.
//!
//! Network chunks can end in the middle of a line or even in the middle of a
//! UTF-8 character, so both parsers buffer bytes and only decode whole lines.

/// Splits a byte stream into complete lines (without `\n` or `\r\n`).
#[derive(Debug, Default)]
pub struct LineSplitter {
    buf: Vec<u8>,
}

impl LineSplitter {
    pub fn push(&mut self, chunk: &[u8]) -> Vec<String> {
        self.buf.extend_from_slice(chunk);
        let mut lines = Vec::new();
        while let Some(pos) = self.buf.iter().position(|&b| b == b'\n') {
            let mut line: Vec<u8> = self.buf.drain(..=pos).collect();
            line.pop(); // '\n'
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            lines.push(String::from_utf8_lossy(&line).into_owned());
        }
        lines
    }

    /// Whatever is left after the stream ends (a last line without `\n`).
    pub fn finish(&mut self) -> Option<String> {
        if self.buf.is_empty() {
            return None;
        }
        let rest = std::mem::take(&mut self.buf);
        let text = String::from_utf8_lossy(&rest)
            .trim_end_matches('\r')
            .to_string();
        Some(text)
    }
}

/// One server-sent event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SseEvent {
    pub event: Option<String>,
    pub data: String,
}

/// Server-sent events parser (the subset the Messages API uses).
#[derive(Debug, Default)]
pub struct SseParser {
    lines: LineSplitter,
    event: Option<String>,
    data: Vec<String>,
}

impl SseParser {
    pub fn push(&mut self, chunk: &[u8]) -> Vec<SseEvent> {
        let mut events = Vec::new();
        for line in self.lines.push(chunk) {
            self.feed_line(&line, &mut events);
        }
        events
    }

    /// Flush a final event that was not followed by a blank line.
    pub fn finish(&mut self) -> Vec<SseEvent> {
        let mut events = Vec::new();
        if let Some(line) = self.lines.finish() {
            self.feed_line(&line, &mut events);
        }
        self.dispatch(&mut events);
        events
    }

    fn feed_line(&mut self, line: &str, events: &mut Vec<SseEvent>) {
        if line.is_empty() {
            self.dispatch(events);
            return;
        }
        if line.starts_with(':') {
            return; // comment / keep-alive
        }
        let (field, value) = match line.split_once(':') {
            Some((field, value)) => (field, value.strip_prefix(' ').unwrap_or(value)),
            None => (line, ""),
        };
        match field {
            "event" => self.event = Some(value.to_string()),
            "data" => self.data.push(value.to_string()),
            _ => {} // id, retry: not needed
        }
    }

    fn dispatch(&mut self, events: &mut Vec<SseEvent>) {
        if self.data.is_empty() {
            self.event = None;
            return;
        }
        events.push(SseEvent {
            event: self.event.take(),
            data: std::mem::take(&mut self.data).join("\n"),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_lines_across_chunks() {
        let mut s = LineSplitter::default();
        assert_eq!(s.push(b"ab"), Vec::<String>::new());
        assert_eq!(s.push(b"c\nde"), vec!["abc"]);
        assert_eq!(s.push(b"f\r\n\n"), vec!["def", ""]);
        assert_eq!(s.finish(), None);
    }

    #[test]
    fn keeps_utf8_split_in_the_middle_of_a_character() {
        let text = "héllo ✓\n".as_bytes();
        let mut s = LineSplitter::default();
        let mut out = Vec::new();
        for byte in text {
            out.extend(s.push(std::slice::from_ref(byte)));
        }
        assert_eq!(out, vec!["héllo ✓"]);
    }

    #[test]
    fn finish_returns_last_line_without_newline() {
        let mut s = LineSplitter::default();
        assert!(s.push(b"{\"done\":true}").is_empty());
        assert_eq!(s.finish().as_deref(), Some("{\"done\":true}"));
        assert_eq!(s.finish(), None);
    }

    #[test]
    fn parses_named_events() {
        let mut p = SseParser::default();
        let events = p.push(b"event: message_start\ndata: {\"a\":1}\n\nevent: ping\ndata: {}\n\n");
        assert_eq!(
            events,
            vec![
                SseEvent {
                    event: Some("message_start".into()),
                    data: "{\"a\":1}".into()
                },
                SseEvent {
                    event: Some("ping".into()),
                    data: "{}".into()
                },
            ]
        );
    }

    #[test]
    fn joins_multi_line_data_and_ignores_comments() {
        let mut p = SseParser::default();
        let events = p.push(b": keep-alive\ndata: one\ndata:two\nid: 7\n\n");
        assert_eq!(
            events,
            vec![SseEvent {
                event: None,
                data: "one\ntwo".into()
            }]
        );
    }

    #[test]
    fn events_survive_arbitrary_chunk_boundaries() {
        let body = "event: content_block_delta\r\ndata: {\"text\":\"Halo ✓\"}\r\n\r\nevent: message_stop\r\ndata: {}\r\n\r\n";
        for size in 1..body.len() {
            let mut p = SseParser::default();
            let mut events = Vec::new();
            for chunk in body.as_bytes().chunks(size) {
                events.extend(p.push(chunk));
            }
            events.extend(p.finish());
            assert_eq!(events.len(), 2, "chunk size {size}");
            assert_eq!(events[0].data, "{\"text\":\"Halo ✓\"}");
            assert_eq!(events[1].event.as_deref(), Some("message_stop"));
        }
    }

    #[test]
    fn finish_flushes_event_without_trailing_blank_line() {
        let mut p = SseParser::default();
        assert!(p.push(b"event: x\ndata: 1").is_empty());
        assert_eq!(
            p.finish(),
            vec![SseEvent {
                event: Some("x".into()),
                data: "1".into()
            }]
        );
    }

    #[test]
    fn blank_lines_without_data_dispatch_nothing() {
        let mut p = SseParser::default();
        assert!(p.push(b"event: lonely\n\n\n").is_empty());
    }
}
