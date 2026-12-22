//! `attos-drivers` — driver registry foundation for the Atto OS.
//!
//! A small, allocation-free [`DriverRegistry`] that models how concrete device
//! drivers attach to a machine:
//!
//! - **bind/unbind lifecycle** — a driver occupies a device id until unbound;
//!   duplicate binds and an overflowing registry are rejected explicitly.
//! - **probe results** — each binding carries a [`ProbeResult`]
//!   (`Present` / `Absent` / `Broken`); probes are re-runnable and never panic.
//! - **IRQ line map** — each binding may claim one IRQ line; a line can be
//!   claimed by at most one device, and unbinding frees it.
//!
//! Conventions follow the fleet-wide rules: zero external dependencies,
//! edition 2021, reject-not-wrap errors, and receipts over silent success.

/// Stable numeric identity of a device slot.
pub type DeviceId = u32;

/// An interrupt-request line the registry hands out.
pub type IrqLine = u32;

/// Maximum number of drivers the registry can hold at once.
pub const MAX_DRIVERS: usize = 8;

/// Number of IRQ lines in the map.
pub const MAX_IRQ_LINES: usize = 16;

/// Outcome of probing a device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeResult {
    /// The device answered the probe.
    Present,
    /// Nothing answered; the slot is free to re-probe or unbind.
    Absent,
    /// The device answered but misbehaved.
    Broken,
}

/// Errors returned by the registry. Nothing is wrapped or defaulted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriverError {
    /// No binding carries the given device id.
    NotFound,
    /// A binding with that device id already exists.
    AlreadyBound,
    /// The registry is at capacity.
    Full,
    /// That IRQ line is already claimed by another device.
    DuplicateIrq,
    /// The IRQ line index is outside the map.
    IrqOutOfRange,
}

/// One driver binding in the registry.
#[derive(Debug, Clone)]
pub struct DriverBinding {
    /// Device this driver is bound to.
    pub device_id: DeviceId,
    /// Human-readable driver name (e.g. `"uart-pl011"`).
    pub name: &'static str,
    /// Latest probe outcome for this binding.
    pub probe: ProbeResult,
    /// The IRQ line claimed by this binding, if any.
    pub irq: Option<IrqLine>,
}

/// A fixed-capacity registry of driver bindings.
#[derive(Debug)]
pub struct DriverRegistry {
    slots: [Option<DriverBinding>; MAX_DRIVERS],
    len: usize,
}

impl DriverRegistry {
    /// An empty registry.
    pub fn new() -> Self {
        Self {
            slots: core::array::from_fn(|_| None),
            len: 0,
        }
    }

    /// Number of live bindings.
    pub fn len(&self) -> usize {
        self.len
    }

    /// Whether the registry holds no bindings.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Bind `name` to `device_id` with an initial [`ProbeResult::Absent`].
    ///
    /// # Errors
    /// [`DriverError::AlreadyBound`] if the device id is taken,
    /// [`DriverError::Full`] if the registry is at capacity.
    pub fn bind(
        &mut self,
        device_id: DeviceId,
        name: &'static str,
    ) -> Result<&DriverBinding, DriverError> {
        if self.slots.iter().flatten().any(|b| b.device_id == device_id) {
            return Err(DriverError::AlreadyBound);
        }
        let slot = self.slots.iter_mut().find(|s| s.is_none());
        let slot = slot.ok_or(DriverError::Full)?;
        *slot = Some(DriverBinding {
            device_id,
            name,
            probe: ProbeResult::Absent,
            irq: None,
        });
        self.len += 1;
        Ok(self.get(device_id).expect("just bound"))
    }

    /// Remove the binding for `device_id`, freeing its IRQ line.
    ///
    /// # Errors
    /// [`DriverError::NotFound`] if no binding carries that device id.
    pub fn unbind(&mut self, device_id: DeviceId) -> Result<DriverBinding, DriverError> {
        let idx = self
            .slots
            .iter()
            .position(|s| s.as_ref().is_some_and(|b| b.device_id == device_id))
            .ok_or(DriverError::NotFound)?;
        let binding = self.slots[idx].take().expect("located above");
        self.len -= 1;
        Ok(binding)
    }

    /// Look up a binding by device id.
    ///
    /// # Errors
    /// [`DriverError::NotFound`] if no binding carries that device id.
    pub fn get(&self, device_id: DeviceId) -> Result<&DriverBinding, DriverError> {
        self.slots
            .iter()
            .flatten()
            .find(|b| b.device_id == device_id)
            .ok_or(DriverError::NotFound)
    }

    /// Re-probe a bound device and record the outcome.
    ///
    /// # Errors
    /// [`DriverError::NotFound`] if no binding carries that device id.
    pub fn probe(&mut self, device_id: DeviceId, result: ProbeResult) -> Result<(), DriverError> {
        self.get_mut(device_id)?.probe = result;
        Ok(())
    }

    /// Claim `irq` for `device_id`.
    ///
    /// # Errors
    /// [`DriverError::NotFound`] if unbound; [`DriverError::IrqOutOfRange`] if
    /// `irq >= MAX_IRQ_LINES`; [`DriverError::DuplicateIrq`] if the line is
    /// already claimed by another device.
    pub fn assign_irq(&mut self, device_id: DeviceId, irq: IrqLine) -> Result<(), DriverError> {
        if irq >= MAX_IRQ_LINES as IrqLine {
            return Err(DriverError::IrqOutOfRange);
        }
        let taken = self
            .slots
            .iter()
            .flatten()
            .any(|b| b.device_id != device_id && b.irq == Some(irq));
        if taken {
            return Err(DriverError::DuplicateIrq);
        }
        self.get_mut(device_id)?.irq = Some(irq);
        Ok(())
    }

    /// Release the IRQ line claimed by `device_id` (idempotent).
    ///
    /// # Errors
    /// [`DriverError::NotFound`] if no binding carries that device id.
    pub fn free_irq(&mut self, device_id: DeviceId) -> Result<(), DriverError> {
        self.get_mut(device_id)?.irq = None;
        Ok(())
    }

    fn get_mut(&mut self, device_id: DeviceId) -> Result<&mut DriverBinding, DriverError> {
        self.slots
            .iter_mut()
            .flatten()
            .find(|b| b.device_id == device_id)
            .ok_or(DriverError::NotFound)
    }
}

impl Default for DriverRegistry {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bind_and_unbind_lifecycle() {
        let mut r = DriverRegistry::new();
        assert!(r.is_empty());

        let b = r.bind(1, "uart-pl011").unwrap();
        assert_eq!(b.device_id, 1);
        assert_eq!(b.probe, ProbeResult::Absent);
        assert_eq!(b.irq, None);
        assert_eq!(r.len(), 1);

        // Re-binding the same device id is rejected, not wrapped.
        assert_eq!(r.bind(1, "uart-other").err(), Some(DriverError::AlreadyBound));
        assert_eq!(r.len(), 1);

        let removed = r.unbind(1).unwrap();
        assert_eq!(removed.name, "uart-pl011");
        assert!(r.is_empty());
        assert_eq!(r.unbind(1).err(), Some(DriverError::NotFound));

        // The freed slot is reusable.
        assert!(r.bind(1, "uart-pl011-v2").is_ok());
    }

    #[test]
    fn registry_capacity_is_enforced() {
        let mut r = DriverRegistry::new();
        for i in 0..MAX_DRIVERS as DeviceId {
            assert!(r.bind(i, "d").is_ok(), "slot {i} should bind");
        }
        assert_eq!(
            r.bind(MAX_DRIVERS as DeviceId, "extra").err(),
            Some(DriverError::Full)
        );
        assert_eq!(r.len(), MAX_DRIVERS);
    }

    #[test]
    fn probe_states_are_recorded() {
        let mut r = DriverRegistry::new();
        r.bind(7, "nic").unwrap();

        r.probe(7, ProbeResult::Present).unwrap();
        assert_eq!(r.get(7).unwrap().probe, ProbeResult::Present);

        r.probe(7, ProbeResult::Broken).unwrap();
        assert_eq!(r.get(7).unwrap().probe, ProbeResult::Broken);

        r.probe(7, ProbeResult::Absent).unwrap();
        assert_eq!(r.get(7).unwrap().probe, ProbeResult::Absent);

        assert_eq!(r.probe(9, ProbeResult::Present), Err(DriverError::NotFound));
    }

    #[test]
    fn irq_map_rejects_duplicates() {
        let mut r = DriverRegistry::new();
        r.bind(1, "a").unwrap();
        r.bind(2, "b").unwrap();

        r.assign_irq(1, 3).unwrap();
        assert_eq!(r.get(1).unwrap().irq, Some(3));

        // Same line, different device: rejected.
        assert_eq!(r.assign_irq(2, 3), Err(DriverError::DuplicateIrq));
        assert_eq!(r.get(2).unwrap().irq, None);

        // Same device re-claiming its own line is a no-op success.
        assert!(r.assign_irq(1, 3).is_ok());

        // Out-of-range line rejected.
        assert_eq!(
            r.assign_irq(2, MAX_IRQ_LINES as IrqLine),
            Err(DriverError::IrqOutOfRange)
        );
        assert_eq!(r.assign_irq(99, 0), Err(DriverError::NotFound));
    }

    #[test]
    fn unbind_frees_irq_line() {
        let mut r = DriverRegistry::new();
        r.bind(1, "a").unwrap();
        r.bind(2, "b").unwrap();
        r.assign_irq(1, 5).unwrap();

        r.unbind(1).unwrap();
        // Line 5 is free again for device 2.
        assert!(r.assign_irq(2, 5).is_ok());
        assert_eq!(r.get(2).unwrap().irq, Some(5));

        // free_irq is idempotent.
        r.free_irq(2).unwrap();
        r.free_irq(2).unwrap();
        assert_eq!(r.get(2).unwrap().irq, None);
    }
}