# Picture tracing engine

- `crates/kh-trace` is copied code with clippy style lints turned off for the whole crate. Turning them back on means a large rewrite that would make later updates from the source harder.
- The release build stops the whole app on a panic. The engine has about 20 places that assume a list is not empty. They are covered by random picture tests, not by proof. Running the tracer in a separate process would remove the risk.
- Only logo and line art modes are offered. Photo and gradient modes make too many shapes, or use masks and blur that the SVG importer drops.
- Unused parts of the engine (mesh, gradients, paint by numbers) are still compiled.
