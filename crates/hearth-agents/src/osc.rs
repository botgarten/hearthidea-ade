//! Watches a PTY's output for what Hearth needs outside the terminal: OSC 7501 status records
//! and the bell. Also removes sequences the terminal must never act on (OSC 52 clipboard
//! access, OSC 5522 kitty clipboard), so a sandboxed program can't read or set the clipboard.
//! The scanner is incremental: sequences may be split across reads.

use crate::status::ProgramStatus;

#[derive(Debug, Default)]
pub struct OscScanner {
    /// Bytes of an unfinished escape sequence carried over from the last chunk.
    pending: Vec<u8>,
}

#[derive(Debug, Default, PartialEq)]
pub struct ScanResult {
    /// Output to show in the terminal (blocked sequences removed).
    pub output: Vec<u8>,
    /// OSC 7501 reports, oldest first. `None` = the program cleared its status.
    pub status: Vec<Option<ProgramStatus>>,
    pub bell: bool,
}

const MAX_OSC: usize = 64 * 1024;

impl OscScanner {
    pub fn scan(&mut self, chunk: &[u8]) -> ScanResult {
        let mut data = std::mem::take(&mut self.pending);
        data.extend_from_slice(chunk);
        let mut res = ScanResult { output: Vec::with_capacity(data.len()), ..Default::default() };
        let mut i = 0;
        while i < data.len() {
            let b = data[i];
            if b == 0x07 {
                res.bell = true;
                res.output.push(b);
                i += 1;
                continue;
            }
            if b == 0x1b && i + 1 < data.len() && data[i + 1] == b']' {
                // OSC: ESC ] ... (BEL | ESC \)
                let start = i;
                let mut j = i + 2;
                let mut end = None;
                while j < data.len() {
                    if data[j] == 0x07 {
                        end = Some((j, j + 1));
                        break;
                    }
                    if data[j] == 0x1b && j + 1 < data.len() && data[j + 1] == b'\\' {
                        end = Some((j, j + 2));
                        break;
                    }
                    if data[j] == 0x1b && j + 1 == data.len() {
                        break;
                    }
                    j += 1;
                }
                match end {
                    None => {
                        if data.len() - start > MAX_OSC {
                            // Runaway sequence: pass it through, the terminal will drop it.
                            res.output.extend_from_slice(&data[start..]);
                        } else {
                            self.pending = data[start..].to_vec();
                        }
                        return res;
                    }
                    Some((body_end, next)) => {
                        let body = &data[i + 2..body_end];
                        let text = String::from_utf8_lossy(body);
                        if let Some(payload) = text.strip_prefix("7501;") {
                            res.status.push(ProgramStatus::parse(payload));
                        } else if text == "7501" {
                            res.status.push(None);
                        } else if text.starts_with("52;") || text.starts_with("5522;") {
                            // dropped
                        } else {
                            res.output.extend_from_slice(&data[start..next]);
                        }
                        i = next;
                        continue;
                    }
                }
            }
            if b == 0x1b && i + 1 == data.len() {
                self.pending = vec![b];
                return res;
            }
            res.output.push(b);
            i += 1;
        }
        res
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::status::ProgramState;

    #[test]
    fn extracts_status_and_strips_clipboard() {
        let mut s = OscScanner::default();
        let r = s.scan(b"a\x1b]7501;state=working:progress=5\x1b\\b\x1b]52;c;aGk=\x07c\x1b]0;title\x07");
        assert_eq!(r.output, b"abc\x1b]0;title\x07".to_vec());
        assert_eq!(r.status.len(), 1);
        assert_eq!(r.status[0].as_ref().unwrap().state, ProgramState::Working);
    }

    #[test]
    fn split_sequences() {
        let mut s = OscScanner::default();
        let r1 = s.scan(b"x\x1b]7501;state=do");
        assert_eq!(r1.output, b"x");
        let r2 = s.scan(b"ne\x07y\x07");
        assert_eq!(r2.output, b"y\x07");
        assert!(r2.bell);
        assert_eq!(r2.status[0].as_ref().unwrap().state, ProgramState::Done);
    }

    #[test]
    fn trailing_escape() {
        let mut s = OscScanner::default();
        assert_eq!(s.scan(b"a\x1b").output, b"a");
        assert_eq!(s.scan(b"[31m").output, b"\x1b[31m");
    }
}
