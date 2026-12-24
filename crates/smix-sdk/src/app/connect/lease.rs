use crate::*;

impl App {
    /// Take the device's lease for the life of this session.
    ///
    /// Returns what settling a previous holder's abandoned session
    /// produced, so the caller can report it rather than have it happen
    /// invisibly. Empty when the device was already free.
    ///
    /// Refuses, naming the holder, while somebody else's session is live.
    /// That refusal is the whole point: a `smix run` and a
    /// `smix sim uninstall` aimed at the same device used to proceed side
    /// by side, and whichever landed second won.
    ///
    /// # Errors
    ///
    /// [`leased::AdmissionError::InUse`] when another live session holds
    /// the device; [`leased::AdmissionError::NotSettled`] when a dead
    /// holder's leftovers could not be closed.
    pub fn hold_device_lease(
        &mut self,
        lease_dir: &smix_lease::store::LeaseDir,
        device_id: &str,
        executor: &dyn smix_lease::CleanupExecutor,
    ) -> Result<Vec<smix_lease::CleanupReport>, leased::AdmissionError> {
        // The guard lives only for the check. `Leased` borrows the
        // device control, which this struct owns, so keeping it would
        // make `App` self-referential; what outlives the block is the
        // receipt. Releasing is [`Self::release_device_lease`], not a
        // `Drop` on the guard — so ending the borrow here gives nothing
        // away.
        let (settled, adopted) = {
            let leased =
                leased::Leased::acquire(self.device.as_ref(), lease_dir, device_id, executor)?;
            (leased.settled().to_vec(), leased.adopted().clone())
        };
        self.lease = Some(LeaseHold {
            lease_dir: lease_dir.clone(),
            device_id: device_id.to_string(),
            adopted,
        });
        Ok(settled)
    }

    /// Whether this `App` currently holds a device lease.
    #[must_use]
    pub fn holds_device_lease(&self) -> bool {
        self.lease.is_some()
    }

    /// Give the device back.
    ///
    /// Idempotent, and safe to skip: an unreleased lease is not a leak,
    /// because the next process finds it, sees the holder is gone, and
    /// settles it. Releasing simply makes the device available sooner.
    ///
    /// A runner that was on the device before this took it stays, and stays
    /// recorded, also when its supervisor has restarted it since. An iOS
    /// runner that has ended is recorded no longer, unless its supervisor was
    /// recorded with it and still runs.
    ///
    /// # Errors
    ///
    /// Propagates a ledger write failure, which the caller should report
    /// rather than swallow — the device stays marked as held until it is
    /// fixed or this process exits.
    pub fn release_device_lease(&mut self) -> Result<(), smix_lease::store::LeaseError> {
        let Some(hold) = self.lease.take() else {
            return Ok(());
        };
        hold.adopted.give_back(&hold.lease_dir, &hold.device_id)
    }

    /// Give the device's lease back and leave what runs on the device as it
    /// is, recorded for whoever takes the device next: also a runner this
    /// process started, whose row [`Self::release_device_lease`] drops.
    /// Nothing is sent to the device.
    ///
    /// # Errors
    ///
    /// The ledger could not be read or written; the lease is still held.
    pub fn leave_device_lease(&mut self) -> Result<(), smix_lease::store::LeaseError> {
        if let Some(hold) = &self.lease {
            leased::leave_running(&hold.adopted, &hold.lease_dir, &hold.device_id)?;
        }
        self.lease = None;
        Ok(())
    }
}
