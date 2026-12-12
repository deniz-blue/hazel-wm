const CHANNELS: usize = 3;
const BYTES_PER_ENTRY: usize = size_of::<u16>();

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GammaRamp {
    pub red: Vec<u16>,
    pub green: Vec<u16>,
    pub blue: Vec<u16>,
}

impl GammaRamp {
    pub fn byte_length(entries_per_channel: usize) -> usize {
        entries_per_channel * CHANNELS * BYTES_PER_ENTRY
    }

    pub fn from_bytes(bytes: &[u8], entries_per_channel: usize) -> Option<Self> {
        if bytes.len() != Self::byte_length(entries_per_channel) {
            return None;
        }
        let mut entries = bytes.as_chunks::<BYTES_PER_ENTRY>().0.iter().map(|pair| u16::from_ne_bytes(*pair));
        let mut channel = || entries.by_ref().take(entries_per_channel).collect();
        Some(Self { red: channel(), green: channel(), blue: channel() })
    }

    pub fn linear(entries_per_channel: usize) -> Self {
        let last = entries_per_channel.saturating_sub(1).max(1);
        let channel: Vec<u16> = (0..entries_per_channel).map(|index| u16::try_from(index * usize::from(u16::MAX) / last).unwrap_or(u16::MAX)).collect();
        Self { red: channel.clone(), green: channel.clone(), blue: channel }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes_of(entries: &[u16]) -> Vec<u8> {
        entries.iter().flat_map(|entry| entry.to_ne_bytes()).collect()
    }

    #[test]
    fn bytes_split_into_red_then_green_then_blue() {
        let ramp = GammaRamp::from_bytes(&bytes_of(&[1, 2, 3, 4, 5, 6]), 2).unwrap();
        assert_eq!((ramp.red, ramp.green, ramp.blue), (vec![1, 2], vec![3, 4], vec![5, 6]));
    }

    #[test]
    fn bytes_of_the_wrong_length_are_not_a_ramp() {
        assert!(GammaRamp::from_bytes(&bytes_of(&[1, 2, 3, 4, 5]), 2).is_none());
        assert!(GammaRamp::from_bytes(&bytes_of(&[1, 2, 3, 4, 5, 6, 7]), 2).is_none());
        assert!(GammaRamp::from_bytes(&[], 2).is_none());
    }

    #[test]
    fn a_linear_ramp_runs_from_zero_to_full() {
        let ramp = GammaRamp::linear(256);
        assert_eq!((ramp.red[0], ramp.red[255]), (0, u16::MAX));
        assert_eq!(ramp.red, ramp.blue);
        assert!(ramp.green.windows(2).all(|pair| pair[0] < pair[1]));
    }
}
