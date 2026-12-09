use std::io;

use quanta_index_core::index::{IndexError, WorkBudget, WorkUsage};
use serde::Serialize;
use sha2::{Digest as _, Sha256};

struct CountWriter<'a> {
    bytes: usize,
    maximum: usize,
    budget: &'a mut WorkBudget,
    refusal: Option<IndexError>,
}

impl CountWriter<'_> {
    fn accept(&mut self, length: usize) -> Result<(), IndexError> {
        let total = self
            .bytes
            .checked_add(length)
            .filter(|total| *total <= self.maximum)
            .ok_or(IndexError::ResourceLimited)?;
        self.budget.charge(WorkUsage {
            bytes: u64::try_from(length).map_err(|_| IndexError::ResourceLimited)?,
            ..WorkUsage::default()
        })?;
        self.bytes = total;
        Ok(())
    }
}

impl io::Write for CountWriter<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if let Err(error) = self.accept(bytes.len()) {
            self.refusal = Some(error);
            return Err(io::Error::other("Catalog JSON sizing work refused"));
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub(super) fn charged_json_len(
    value: &impl Serialize,
    maximum: usize,
    budget: &mut WorkBudget,
    format_error: impl FnOnce(serde_json::Error) -> IndexError,
) -> Result<usize, IndexError> {
    budget.checkpoint()?;
    let mut writer = CountWriter {
        bytes: 0,
        maximum,
        budget,
        refusal: None,
    };
    let result = serde_json::to_writer(&mut writer, value);
    if let Some(error) = writer.refusal {
        return Err(error);
    }
    result.map_err(format_error)?;
    Ok(writer.bytes)
}

/// Hash canonical JSON without retaining a payload buffer. Every emitted
/// chunk is charged before it reaches SHA-256.
pub(super) fn charged_json_sha256(
    value: &impl Serialize,
    maximum: usize,
    budget: &mut WorkBudget,
    format_error: impl FnOnce(serde_json::Error) -> IndexError,
) -> Result<[u8; 32], IndexError> {
    struct HashWriter<'a> {
        count: CountWriter<'a>,
        digest: Sha256,
    }
    impl io::Write for HashWriter<'_> {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            for chunk in bytes.chunks(65_536) {
                if let Err(error) = self.count.accept(chunk.len()) {
                    self.count.refusal = Some(error);
                    return Err(io::Error::other("Catalog JSON hash work refused"));
                }
                self.digest.update(chunk);
            }
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    budget.checkpoint()?;
    let mut writer = HashWriter {
        count: CountWriter {
            bytes: 0,
            maximum,
            budget,
            refusal: None,
        },
        digest: Sha256::new(),
    };
    let result = serde_json::to_writer(&mut writer, value);
    if let Some(error) = writer.count.refusal {
        return Err(error);
    }
    result.map_err(format_error)?;
    Ok(writer.digest.finalize().into())
}

#[cfg(test)]
mod tests {
    use std::{
        cell::Cell,
        time::{Duration, Instant},
    };

    use quanta_index_core::index::WorkLimits;
    use serde::ser::SerializeSeq as _;

    use super::*;

    #[test]
    fn json_sizing_refuses_before_visiting_remaining_elements() -> Result<(), IndexError> {
        struct Values(Cell<usize>);
        impl Serialize for Values {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                let mut list = serializer.serialize_seq(Some(128))?;
                for _ in 0..128 {
                    self.0.set(self.0.get() + 1);
                    list.serialize_element(&1_u8)?;
                }
                list.end()
            }
        }

        let count = |values, maximum, bytes| {
            let mut budget = WorkBudget::new(
                WorkLimits {
                    bytes,
                    reads: 0,
                    writes: 0,
                    mutations: 0,
                },
                Instant::now() + Duration::from_secs(10),
            );
            let result = charged_json_len(values, maximum, &mut budget, |error| {
                IndexError::Storage(error.to_string())
            });
            (result, budget.usage().bytes)
        };
        let values = Values(Cell::new(0));
        // '[' and ']' plus 128 one-byte values and 127 commas.
        let (result, spent) = count(&values, 257, 257);
        assert_eq!(result?, 257);
        assert_eq!(spent, 257);
        assert_eq!(values.0.get(), 128);

        for (maximum, budget) in [(257, 5), (5, 257)] {
            values.0.set(0);
            let (result, spent) = count(&values, maximum, budget);
            assert!(matches!(result, Err(IndexError::ResourceLimited)));
            assert_eq!(spent, 5);
            assert!(values.0.get() < 128);
        }
        Ok(())
    }
}
