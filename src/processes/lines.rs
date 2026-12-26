const LONGEST_LINE: usize = 1024 * 1024;

#[derive(Default)]
pub struct LineBuffer {
    pending: Vec<u8>,
}

impl LineBuffer {
    pub fn push(&mut self, bytes: &[u8]) -> Vec<Vec<u8>> {
        let mut lines = vec![];
        for piece in bytes.split_inclusive(|&byte| byte == b'\n') {
            self.pending.extend_from_slice(piece);
            let ended = self.pending.ends_with(b"\n");
            if ended {
                self.pending.pop();
                if self.pending.last() == Some(&b'\r') {
                    self.pending.pop();
                }
            }
            let may_end_in_a_newline = !ended && self.pending.ends_with(b"\r");
            while self.pending.len() > LONGEST_LINE + usize::from(may_end_in_a_newline) {
                lines.push(self.pending.drain(..LONGEST_LINE).collect());
            }
            if ended {
                lines.push(std::mem::take(&mut self.pending));
            }
        }
        lines
    }

    pub fn finish(&mut self) -> Option<Vec<u8>> {
        (!self.pending.is_empty()).then(|| std::mem::take(&mut self.pending))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_split_across_pushes() {
        let mut buffer = LineBuffer::default();
        assert_eq!(buffer.push(b"one\ntw"), [b"one".to_vec()]);
        assert_eq!(buffer.push(b"o\r\nthree\n"), [b"two".to_vec(), b"three".to_vec()]);
        assert_eq!(buffer.finish(), None);
    }

    #[test]
    fn a_partial_last_line_is_returned_on_finish() {
        let mut buffer = LineBuffer::default();
        assert_eq!(buffer.push(b"tail"), [] as [Vec<u8>; 0]);
        assert_eq!(buffer.finish(), Some(b"tail".to_vec()));
        assert_eq!(buffer.finish(), None);
    }

    #[test]
    fn a_line_of_the_longest_length_is_not_followed_by_an_empty_one() {
        let mut buffer = LineBuffer::default();
        let mut longest = vec![b'x'; LONGEST_LINE];
        longest.push(b'\r');
        assert_eq!(buffer.push(&longest), [] as [Vec<u8>; 0]);
        assert_eq!(buffer.push(b"\n"), [vec![b'x'; LONGEST_LINE]]);
    }

    #[test]
    fn empty_lines_are_kept() {
        let mut buffer = LineBuffer::default();
        assert_eq!(buffer.push(b"\n\na\n"), [b"".to_vec(), b"".to_vec(), b"a".to_vec()]);
    }
}
