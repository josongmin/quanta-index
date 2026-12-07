//! Bounded physical I/O sampling for a synchronous lexical evaluation.

use std::{cell::RefCell, marker::PhantomData, rc::Rc, time::Instant};

const PHASE_COUNT: usize = 8;

#[derive(Clone, Copy)]
pub enum ObjectReadPhase {
    Namespace,
    ShardAndLeafMetadata,
    DirectoryOpen,
    NativeOpening,
    NativePin,
    LeafOpen,
    PostOpenMetadata,
    ReadVerifyDecode,
}

impl ObjectReadPhase {
    pub const NAMES: [&'static str; PHASE_COUNT] = [
        "namespace",
        "shard_and_leaf_metadata",
        "directory_open",
        "native_opening",
        "native_pin",
        "leaf_open",
        "post_open_metadata",
        "read_verify_decode",
    ];

    const fn index(self) -> usize {
        match self {
            Self::Namespace => 0,
            Self::ShardAndLeafMetadata => 1,
            Self::DirectoryOpen => 2,
            Self::NativeOpening => 3,
            Self::NativePin => 4,
            Self::LeafOpen => 5,
            Self::PostOpenMetadata => 6,
            Self::ReadVerifyDecode => 7,
        }
    }
}

#[derive(Default)]
pub struct ObjectReadSample {
    pub calls: [u64; PHASE_COUNT],
    pub succeeded: [u64; PHASE_COUNT],
    /// Inclusive durations. Native opening and pin include their directory opens.
    pub elapsed_ns: [u64; PHASE_COUNT],
    /// Wire length admitted after checking the actual FD. Failed reads may
    /// transfer fewer bytes.
    pub admitted_wire_bytes: u64,
}

thread_local! {
    static SAMPLE: RefCell<Option<ObjectReadSample>> = const { RefCell::new(None) };
}

/// Samples only the current thread, which runs the lexical evaluator and its
/// synchronous object-store calls. Dropping the guard restores any outer sample.
#[must_use]
pub struct ObjectReadProbe {
    previous: Option<ObjectReadSample>,
    _thread: PhantomData<Rc<()>>,
}

impl ObjectReadProbe {
    pub fn start() -> Self {
        Self {
            previous: SAMPLE.replace(Some(ObjectReadSample::default())),
            _thread: PhantomData,
        }
    }

    pub fn finish(self) -> ObjectReadSample {
        SAMPLE.take().unwrap_or_default()
    }
}

impl Drop for ObjectReadProbe {
    fn drop(&mut self) {
        SAMPLE.set(self.previous.take());
    }
}

/// Measure one attempt, preserving its original result and error ordering.
/// With sampling disabled no clock is read.
pub fn measure_object_read<T, E>(
    phase: ObjectReadPhase,
    operation: impl FnOnce() -> Result<T, E>,
) -> Result<T, E> {
    let started = SAMPLE.with_borrow(|sample| sample.is_some().then(Instant::now));
    let result = operation();
    if let Some(started) = started {
        let ns = u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX);
        let index = phase.index();
        SAMPLE.with_borrow_mut(|sample| {
            if let Some(sample) = sample
                && let (Some(calls), Some(succeeded), Some(elapsed_ns)) = (
                    sample.calls.get_mut(index),
                    sample.succeeded.get_mut(index),
                    sample.elapsed_ns.get_mut(index),
                )
            {
                *calls = calls.saturating_add(1);
                *succeeded = succeeded.saturating_add(u64::from(result.is_ok()));
                *elapsed_ns = elapsed_ns.saturating_add(ns);
            }
        });
    }
    result
}

pub fn record_admitted_object_wire_bytes(bytes: u64) {
    SAMPLE.with_borrow_mut(|sample| {
        if let Some(sample) = sample {
            sample.admitted_wire_bytes = sample.admitted_wire_bytes.saturating_add(bytes);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn physical_object_read_probe_restores_outer_sample_and_counts_failures() {
        let outer = ObjectReadProbe::start();
        assert_eq!(
            measure_object_read(ObjectReadPhase::DirectoryOpen, || Ok::<(), ()>(())),
            Ok(())
        );
        record_admitted_object_wire_bytes(7);

        let inner = ObjectReadProbe::start();
        let failed = measure_object_read(ObjectReadPhase::LeafOpen, || Err::<(), _>("leaf"));
        assert_eq!(failed, Err("leaf"));
        record_admitted_object_wire_bytes(9);
        let inner = inner.finish();
        assert_eq!(inner.calls.get(ObjectReadPhase::LeafOpen.index()), Some(&1));
        assert_eq!(
            inner.succeeded.get(ObjectReadPhase::LeafOpen.index()),
            Some(&0)
        );
        assert_eq!(inner.admitted_wire_bytes, 9);

        let outer = outer.finish();
        assert_eq!(
            outer.calls.get(ObjectReadPhase::DirectoryOpen.index()),
            Some(&1)
        );
        assert_eq!(
            outer.succeeded.get(ObjectReadPhase::DirectoryOpen.index()),
            Some(&1)
        );
        assert_eq!(outer.calls.get(ObjectReadPhase::LeafOpen.index()), Some(&0));
        assert_eq!(outer.admitted_wire_bytes, 7);
        assert!(SAMPLE.with_borrow(Option::is_none));
    }
}
