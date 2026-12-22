# Driver Model

`attos-drivers` models how concrete device drivers attach to an Atto machine.
It is foundation-only: no hardware, no allocation, no external dependencies.

## Concepts

- **`DriverRegistry`** — fixed-capacity (`MAX_DRIVERS = 8`) set of bindings.
  Each binding records a `DeviceId`, a driver name, the latest `ProbeResult`,
  and an optional claimed IRQ line.
- **`ProbeResult`** — `Present` / `Absent` / `Broken`. Bindings start `Absent`;
  `probe()` re-runs the outcome and never panics. A `Broken` device stays
  bound — removal is an explicit `unbind`, not a probe side effect.
- **IRQ line map** — `MAX_IRQ_LINES = 16` lines. `assign_irq` rejects a line
  already claimed by *another* device (`DuplicateIrq`) and an out-of-range
  index (`IrqOutOfRange`). A device re-claiming its own line is a no-op.
  `unbind` frees the line; `free_irq` is idempotent.

## Error semantics (reject, don't wrap)

| Error | When |
| --- | --- |
| `NotFound` | `get` / `unbind` / `probe` / `assign_irq` / `free_irq` on an unknown device id |
| `AlreadyBound` | `bind` on a device id that is already taken |
| `Full` | `bind` when the registry is at capacity |
| `DuplicateIrq` | IRQ line claimed by a different device |
| `IrqOutOfRange` | IRQ line index `>= MAX_IRQ_LINES` |

Unbinding frees the slot for reuse; the registry never silently evicts.

## Status

Foundation only. The QEMU device models (tracked in the HAL repo's issues)
will register against this model; a model check here is not an implementation
proof — the evidence class is the conformance receipt.