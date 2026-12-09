//! A vendor write keeps its input custody until terminal completion.

use std::future::Future;

use arrow_array::{RecordBatch, RecordBatchIterator};
use arrow_schema::ArrowError;
use lance::{Dataset, dataset::write::WriteParams};
use quanta_index_contract::SearchPlaneErrorCodeV2;
use quanta_index_core::{BudgetInterruptionV1, CoreError, RequestBudgetV1, index::IndexError};
use tokio::sync::oneshot;

use super::{AnnMemoryStore, settle_private_reads};

pub(super) fn checkpoint(request: &RequestBudgetV1) -> Result<(), IndexError> {
    match request.interruption() {
        None => Ok(()),
        Some(BudgetInterruptionV1::Cancelled) => Err(IndexError::Cancelled),
        Some(BudgetInterruptionV1::DeadlineExceeded { .. }) => Err(IndexError::ResourceLimited),
    }
}

pub(super) async fn wait_for_interruption(
    request: &RequestBudgetV1,
    lane: &'static str,
) -> IndexError {
    match crate::budget::wait_for_request_interruption(request, lane).await {
        CoreError::Typed {
            code: SearchPlaneErrorCodeV2::RequestCancelled,
            ..
        } => IndexError::Cancelled,
        _ => IndexError::ResourceLimited,
    }
}

struct RegionWriteInput {
    batch: Option<RecordBatch>,
    request: RequestBudgetV1,
    retired: Option<oneshot::Sender<()>>,
}

impl Iterator for RegionWriteInput {
    type Item = Result<RecordBatch, ArrowError>;

    fn next(&mut self) -> Option<Self::Item> {
        let batch = self.batch.take()?;
        Some(
            checkpoint(&self.request)
                .map(|()| batch)
                .map_err(|error| ArrowError::ExternalError(Box::new(error))),
        )
    }
}

impl Drop for RegionWriteInput {
    fn drop(&mut self) {
        drop(self.batch.take());
        if let Some(retired) = self.retired.take() {
            let _sent = retired.send(());
        }
    }
}

fn writer_failure(error: lance::Error) -> IndexError {
    let mut cause: &(dyn std::error::Error + 'static) = &error;
    loop {
        if let Some(refusal) = cause.downcast_ref::<IndexError>() {
            return refusal.clone();
        }
        let parent = cause
            .downcast_ref::<lance::Error>()
            .and_then(lance::Error::external_source)
            .map(|source| source.as_ref() as &(dyn std::error::Error + 'static))
            .or_else(|| cause.source());
        let Some(parent) = parent else {
            return super::backend(error);
        };
        cause = parent;
    }
}

pub(super) async fn write_region(
    batch: RecordBatch,
    params: WriteParams,
    store: &AnnMemoryStore,
    request: &RequestBudgetV1,
) -> Result<Dataset, IndexError> {
    let schema = batch.schema();
    let (retired, input_done) = oneshot::channel();
    let reader = RecordBatchIterator::new(
        RegionWriteInput {
            batch: Some(batch),
            request: request.clone(),
            retired: Some(retired),
        },
        schema,
    );
    let result = settle_write(store, request, async move {
        Dataset::write(reader, super::ANN_DATASET_URI, Some(params))
            .await
            .map_err(writer_failure)
    })
    .await;
    // Lance's background iterator can outlive the outer write on error. Keep
    // the observed outcome and hold execution until it relinquishes input.
    let retired = input_done.await;
    let dataset = result?;
    retired.map_err(|_closed| {
        IndexError::BackendViolation(
            "ANN write input retired without completion".into(),
        )
    })?;
    checkpoint(request)?;
    Ok(dataset)
}

async fn settle_write<T>(
    store: &AnnMemoryStore,
    request: &RequestBudgetV1,
    future: impl Future<Output = Result<T, IndexError>>,
) -> Result<T, IndexError> {
    checkpoint(request)?;
    // Lance moves its input stream into a spawned task. Dropping the outer
    // write on cancellation detaches that task. Keep the write and original
    // input grant alive, then refuse publication under the original request.
    settle_private_reads(store, request, "native ANN write", future).await
}

#[cfg(test)]
mod tests {
    use std::{
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
        time::Duration,
    };

    use super::*;
    use crate::native::ann_store::AnnStoreLimits;
    use quanta_index_core::index::{WorkBudget, WorkLimits};

    fn test_store(request: &RequestBudgetV1) -> Result<Arc<AnnMemoryStore>, IndexError> {
        let mut budget = WorkBudget::with_request(
            WorkLimits {
                reads: 16,
                writes: 16,
                bytes: 8 * 1024 * 1024,
                mutations: 16,
            },
            request.clone(),
        );
        let store = AnnMemoryStore::new(
            AnnStoreLimits {
                max_write_bytes: 1024,
                max_read_bytes: 1024,
                max_ops: 8,
                max_files: 1,
                ..AnnStoreLimits::default()
            },
            &mut budget,
        )?;
        store.enable_read_scope();
        Ok(store)
    }

    #[test]
    #[expect(
        clippy::panic_in_result_fn,
        reason = "the test independently asserts that a cancelled write cannot finish before its spawned input owner"
    )]
    fn cancelled_write_settles_spawned_input_before_returning_refusal()
    -> Result<(), Box<dyn std::error::Error>> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        crate::run_blocking(&runtime, async {
            let request = RequestBudgetV1::for_duration(Duration::from_secs(30));
            let store = test_store(&request)?;
            let (started_tx, started_rx) = tokio::sync::oneshot::channel();
            let (release_tx, release_rx) = tokio::sync::oneshot::channel();
            let finished = Arc::new(AtomicBool::new(false));
            let child_finished = Arc::clone(&finished);
            let mut write = Box::pin(settle_write(&store, &request, async move {
                let child = tokio::spawn(async move {
                    started_tx.send(()).map_err(|_closed| {
                        IndexError::BackendViolation("write fixture start receiver closed".into())
                    })?;
                    release_rx.await.map_err(|_closed| {
                        IndexError::BackendViolation("write fixture release sender closed".into())
                    })?;
                    child_finished.store(true, Ordering::SeqCst);
                    Ok(())
                });
                child
                    .await
                    .map_err(|error| IndexError::Storage(format!("write task: {error}")))?
            }));
            assert!(futures::poll!(write.as_mut()).is_pending());
            started_rx.await?;
            request.cancel_handle().cancel();
            // Pass the old drop-on-cancel wrapper's polling interval before
            // explicitly polling. The child still cannot finish until released.
            tokio::time::sleep(Duration::from_millis(50)).await;
            assert!(futures::poll!(write.as_mut()).is_pending());
            assert!(!finished.load(Ordering::SeqCst));
            release_tx
                .send(())
                .map_err(|_closed| "write child ended early")?;
            assert_eq!(write.await, Err(IndexError::Cancelled));
            assert!(finished.load(Ordering::SeqCst));
            Ok(())
        })
    }

    #[tokio::test]
    async fn vendor_write_error_observed_with_cancel_is_preserved() -> Result<(), IndexError> {
        let request = RequestBudgetV1::for_duration(Duration::from_secs(30));
        let store = test_store(&request)?;
        let failure = IndexError::Storage("ANN vendor write failed".into());
        let result = settle_write(&store, &request, async {
            request.cancel_handle().cancel();
            Err::<(), _>(failure.clone())
        })
        .await;
        if result != Err(failure) {
            return Err(IndexError::BackendViolation(
                "cancellation replaced the observed ANN write failure".into(),
            ));
        }
        Ok(())
    }

    #[test]
    fn writer_refusal_is_recovered_from_the_error_cause() -> Result<(), IndexError> {
        let error = lance::Error::external(Box::new(IndexError::Cancelled));
        if writer_failure(error) != IndexError::Cancelled {
            return Err(IndexError::BackendViolation(
                "Lance write lost the typed input refusal".into(),
            ));
        }
        Ok(())
    }
}
