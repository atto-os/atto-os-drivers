//! Integration: driver registry bindings against attos-hal's
//! `Device` implementations.
//!
//! A `DriverBinding` is named after the device it drives, and hal's
//! `Device::describe()` is the device's canonical name. Binding a
//! driver under `describe()` and probing it `Present` must agree
//! with the device registered in hal's `DeviceTable` under the same
//! name.

use attos_drivers::{DriverRegistry, ProbeResult};
use attos_hal::{Device, DeviceTable, FakeClock, FakeUart};

#[test]
fn driver_names_match_device_descriptions() {
    let clock = FakeClock::new(0);
    let uart = FakeUart::new();
    assert_eq!(clock.describe(), "fake-clock");
    assert_eq!(uart.describe(), "fake-uart");

    let mut registry = DriverRegistry::new();
    registry.bind(1, clock.describe()).unwrap();
    registry.bind(2, uart.describe()).unwrap();
    registry.probe(1, ProbeResult::Present).unwrap();
    registry.probe(2, ProbeResult::Present).unwrap();
    assert_eq!(registry.get(1).unwrap().name, "fake-clock");
    assert_eq!(registry.get(1).unwrap().probe, ProbeResult::Present);
    assert_eq!(registry.get(2).unwrap().name, "fake-uart");
}

#[test]
fn device_table_lookup_agrees_with_driver_binding() {
    let mut clock = FakeClock::new(0);
    let mut uart = FakeUart::new();
    let mut table = DeviceTable::new();
    table.insert(clock.describe(), &mut clock).unwrap();
    table.insert(uart.describe(), &mut uart).unwrap();

    let mut registry = DriverRegistry::new();
    registry.bind(1, "fake-clock").unwrap();
    registry.bind(2, "fake-uart").unwrap();

    for (id, name) in [(1, "fake-clock"), (2, "fake-uart")] {
        assert_eq!(registry.get(id).unwrap().name, name);
        assert_eq!(table.get(name).unwrap().describe(), name);
    }
}

#[test]
fn unbinding_frees_the_device_for_rebinding() {
    let mut registry = DriverRegistry::new();
    registry.bind(1, "fake-clock").unwrap();
    registry.unbind(1).unwrap();
    assert!(registry.is_empty());
    registry.bind(1, "fake-clock").unwrap();
    assert_eq!(registry.len(), 1);
}
