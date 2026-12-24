//! Deterministic thread-local fault-injection hooks for 2PC rollback, CAS-transition crash
//! safety, directory-fsync durability, recovery retry, and barrier-synchronized destination locks.
//!
//! Hosted in `dotwork-workspace-store` (and re-exported by `dotwork-server::sessions`) so both
//! the OS-boundary store and legacy callers share ONE single thread-local fault slot with zero
//! dual state.

use std::path::PathBuf;
use std::sync::{Arc, Barrier};

/// Thread-local deterministic fault-injection actions for testing 2PC rollback, CAS-transition
/// crash safety, directory-fsync durability, recovery retry, and barrier-synchronized destination locks.
#[doc(hidden)]
#[derive(Debug, Clone)]
pub enum TestDiskBatchFault {
    FailAfterDiskOp(usize),
    SimulateCrashAfterFirstOp,
    FailBeforeCasRename,
    FailCasDirSync,
    FailPendingUnlinkAfterCas,
    FailJournalDirSync,
    FailRecoveryParentDirSync,
    BarrierAfterDestLock(Arc<Barrier>),
    TwoStageDestLockBarrier {
        arrived: Arc<Barrier>,
        release: Arc<Barrier>,
    },
    ExternalEditBeforeRollback {
        after_op: usize,
        target: PathBuf,
        bytes: Vec<u8>,
    },
}

std::thread_local! {
    static TEST_DISK_BATCH_FAULT: std::cell::RefCell<Option<TestDiskBatchFault>> =
        const { std::cell::RefCell::new(None) };
}

/// RAII guard that installs a thread-local fault for the current test scope and clears it on drop
/// (even if the test panics), preventing cross-thread or cross-test contamination.
#[doc(hidden)]
pub struct TestDiskBatchFaultGuard;

impl Drop for TestDiskBatchFaultGuard {
    fn drop(&mut self) {
        TEST_DISK_BATCH_FAULT.with(|cell| {
            *cell.borrow_mut() = None;
        });
    }
}

#[doc(hidden)]
pub fn __test_install_disk_batch_fault(fault: TestDiskBatchFault) -> TestDiskBatchFaultGuard {
    TEST_DISK_BATCH_FAULT.with(|cell| {
        *cell.borrow_mut() = Some(fault);
    });
    TestDiskBatchFaultGuard
}

#[doc(hidden)]
pub fn maybe_inject_test_cas_pre_rename_fault() -> Result<(), String> {
    TEST_DISK_BATCH_FAULT.with(|cell| {
        let mut slot = cell.borrow_mut();
        if matches!(&*slot, Some(TestDiskBatchFault::FailBeforeCasRename)) {
            *slot = None;
            return Err("Injected test failure before CAS head rename".to_string());
        }
        Ok(())
    })
}

#[doc(hidden)]
pub fn maybe_inject_test_cas_dir_sync_fault() -> Result<(), String> {
    TEST_DISK_BATCH_FAULT.with(|cell| {
        let mut slot = cell.borrow_mut();
        if matches!(&*slot, Some(TestDiskBatchFault::FailCasDirSync)) {
            *slot = None;
            return Err("Injected test failure on CAS directory fsync".to_string());
        }
        Ok(())
    })
}

#[doc(hidden)]
pub fn maybe_inject_test_journal_dir_sync_fault() -> Result<(), String> {
    TEST_DISK_BATCH_FAULT.with(|cell| {
        let mut slot = cell.borrow_mut();
        if matches!(&*slot, Some(TestDiskBatchFault::FailJournalDirSync)) {
            *slot = None;
            return Err("Injected test failure on disk-tx journal directory fsync".to_string());
        }
        Ok(())
    })
}

#[doc(hidden)]
pub fn maybe_inject_test_recovery_parent_sync_fault() -> Result<(), String> {
    TEST_DISK_BATCH_FAULT.with(|cell| {
        let mut slot = cell.borrow_mut();
        if matches!(&*slot, Some(TestDiskBatchFault::FailRecoveryParentDirSync)) {
            *slot = None;
            return Err("Injected test failure on recovery destination parent fsync".to_string());
        }
        Ok(())
    })
}

#[doc(hidden)]
pub fn maybe_inject_test_pending_unlink_after_cas_fault() -> Result<(), String> {
    TEST_DISK_BATCH_FAULT.with(|cell| {
        let mut slot = cell.borrow_mut();
        if matches!(&*slot, Some(TestDiskBatchFault::FailPendingUnlinkAfterCas)) {
            *slot = None;
            return Err("Injected test failure unlinking pending.json after CAS".to_string());
        }
        Ok(())
    })
}

#[doc(hidden)]
pub fn maybe_trigger_test_dest_lock_barrier() {
    let maybe_action = TEST_DISK_BATCH_FAULT.with(|cell| {
        let mut slot = cell.borrow_mut();
        match slot.as_ref() {
            Some(TestDiskBatchFault::BarrierAfterDestLock(b)) => {
                let cloned = b.clone();
                *slot = None;
                Some((cloned, None))
            }
            Some(TestDiskBatchFault::TwoStageDestLockBarrier { arrived, release }) => {
                let a = arrived.clone();
                let r = release.clone();
                *slot = None;
                Some((a, Some(r)))
            }
            _ => None,
        }
    });
    if let Some((first, second)) = maybe_action {
        first.wait();
        if let Some(rel) = second {
            rel.wait();
        }
    }
}

#[doc(hidden)]
pub fn take_disk_op_fault_if_matching(op_idx: usize) -> Option<TestDiskBatchFault> {
    TEST_DISK_BATCH_FAULT.with(|cell| {
        let mut slot = cell.borrow_mut();
        let matches = match slot.as_ref() {
            Some(TestDiskBatchFault::FailAfterDiskOp(n)) => *n == op_idx,
            Some(TestDiskBatchFault::SimulateCrashAfterFirstOp) => op_idx == 1,
            Some(TestDiskBatchFault::ExternalEditBeforeRollback { after_op, .. }) => {
                *after_op == op_idx
            }
            _ => false,
        };
        if matches {
            slot.take()
        } else {
            None
        }
    })
}

#[doc(hidden)]
pub fn maybe_inject_pre_op_disk_fault(applied_count: usize) -> Option<String> {
    TEST_DISK_BATCH_FAULT.with(|cell| {
        let mut slot = cell.borrow_mut();
        match slot.as_ref() {
            Some(TestDiskBatchFault::FailAfterDiskOp(target)) if *target == applied_count => {
                *slot = None;
                Some(format!("Injected test failure after op #{applied_count}"))
            }
            Some(TestDiskBatchFault::ExternalEditBeforeRollback {
                after_op,
                target,
                bytes,
            }) if *after_op == applied_count => {
                let _ = std::fs::write(target, bytes);
                *slot = None;
                Some(format!(
                    "Injected test failure with external post-rename edit after op #{applied_count}"
                ))
            }
            _ => None,
        }
    })
}

#[doc(hidden)]
pub fn maybe_inject_crash_after_first_op() -> bool {
    TEST_DISK_BATCH_FAULT.with(|cell| {
        let mut slot = cell.borrow_mut();
        if matches!(&*slot, Some(TestDiskBatchFault::SimulateCrashAfterFirstOp)) {
            *slot = None;
            true
        } else {
            false
        }
    })
}
