use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;

/// The payload of `onMicrophoneData`: little-endian 16-bit PCM, base64 encoded.
pub fn encode_pcm16(pcm: &[i16]) -> String {
    let bytes: Vec<u8> = pcm.iter().flat_map(|sample| sample.to_le_bytes()).collect();
    STANDARD.encode(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(encoded: &str) -> Vec<u8> {
        STANDARD.decode(encoded).expect("base64")
    }

    #[test]
    fn samples_are_little_endian() {
        assert_eq!(
            decode(&encode_pcm16(&[1, -2, 0x1234])),
            vec![0x01, 0x00, 0xFE, 0xFF, 0x34, 0x12]
        );
    }

    #[test]
    fn a_frame_is_two_bytes_per_sample() {
        assert_eq!(decode(&encode_pcm16(&[0; 640])).len(), 1280);
    }

    #[test]
    fn no_samples_encode_to_nothing() {
        assert_eq!(encode_pcm16(&[]), "");
    }
}
