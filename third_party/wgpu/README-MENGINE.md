# wgpu 30.0.2 integration

These local Cargo patches use the published crates.io sources.

| Package | Published archive SHA-256 |
| --- | --- |
| wgpu 30.0.2 | 146fc3d654250e6207921a66c87534c621bc886c70df83dcf466c1d66813810e |
| wgpu-core 30.0.2 | ad661da2ee99f208c30090b585284b2ab5b8bf2358ddf2d2215592808ec62f1a |

The native buffer mapping entry accepts an owned atomic completion word and delivers it through the existing mapping lifecycle. A compare-and-exchange validates the reservation before publishing success or failure. The regular callback and WebGPU Promise paths retain their existing behavior.

The first four scheduled buffers and map completions use inline storage. Larger groups still grow dynamically. Keep the buffer-map adaptation in wgpu's API/dispatch layer and wgpu-core's buffer and queue lifecycle when updating the dependency. The integration test in crates/me-gpu/tests/timestamp_readback_heap.rs measures both idle and submitted requests.

The WebGPU backend reads the granted device limits once when the device is created. Clones share the immutable snapshot, so per-frame limit checks avoid repeated calls into JavaScript. A replacement device reads its own limits. Adapter queries stay independent.
