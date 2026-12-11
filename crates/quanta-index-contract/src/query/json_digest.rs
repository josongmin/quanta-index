//! Canonical JSON hashing without a serialized scratch buffer.

use sha2::{Digest as _, Sha256};

#[derive(Debug)]
pub enum QueryJsonDigestErrorV1<E> {
    Encode(serde_json::Error),
    Work(E),
}

/// Call the work sink before hashing each block. A final zero-byte call lets
/// the caller check interruption before accepting the digest.
pub fn query_json_digest_with_work_v1<E>(
    domain: &[u8],
    value: &impl serde::Serialize,
    admit: &mut impl FnMut(usize) -> Result<(), E>,
) -> Result<[u8; 32], QueryJsonDigestErrorV1<E>> {
    struct HashWriter<'a, F, E> {
        hash: Sha256,
        admit: &'a mut F,
        refusal: Option<E>,
    }
    impl<E, F: FnMut(usize) -> Result<(), E>> std::io::Write for HashWriter<'_, F, E> {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            for block in bytes.chunks(1024) {
                if let Err(cause) = (self.admit)(block.len()) {
                    self.refusal = Some(cause);
                    return Err(std::io::ErrorKind::Other.into());
                }
                self.hash.update(block);
            }
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    admit(domain.len()).map_err(QueryJsonDigestErrorV1::Work)?;
    let mut writer = HashWriter {
        hash: Sha256::new(),
        admit,
        refusal: None,
    };
    writer.hash.update(domain);
    let encoded = serde_json::to_writer(&mut writer, value);
    if let Some(cause) = writer.refusal {
        return Err(QueryJsonDigestErrorV1::Work(cause));
    }
    encoded.map_err(QueryJsonDigestErrorV1::Encode)?;
    (writer.admit)(0).map_err(QueryJsonDigestErrorV1::Work)?;
    Ok(writer.hash.finalize().into())
}
