import Observation

/// Reads `read` with observation on, hands the result to `apply`, and does it again after any observed
/// property `read` touched changes. Stops when `read` returns nil, which it should once its owner is gone.
/// `apply` runs untracked, so only what `read` touches can trigger it.
func track<Value>(_ read: @escaping @MainActor @Sendable () -> Value?, _ apply: @escaping @MainActor @Sendable (Value) -> Void) {
    let value = withObservationTracking(read) {
        Task { @MainActor in track(read, apply) }
    }
    if let value { apply(value) }
}
