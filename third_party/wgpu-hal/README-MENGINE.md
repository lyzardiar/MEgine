# wgpu-hal 30.0.2

The source is the crates.io release `wgpu-hal-30.0.2.crate`, SHA-256 `a57452fe453658e141aafdb09de1028afa498805fab518238ddf372a518813ff`, under the upstream MIT and Apache 2.0 licenses. The workspace resolves it through `[patch.crates-io]` for locked, offline builds. The workspace lockfile supersedes the crate archive's standalone lockfile, and Cargo uses the normalized `Cargo.toml` from the archive.

`src/vulkan/semaphore_list.rs` backports the source change from [gfx-rs/wgpu#10677](https://github.com/gfx-rs/wgpu/pull/10677), commit `f718d4420925da62945c7fdd16459fc0db87e490`. Vulkan ignores the value slots for binary semaphores. Filling those slots when either list uses timeline values prevents affected drivers, including Android 16 gfxstream, from reading past the provided arrays. A binary-only submission still omits the timeline submit structure.

`src/vulkan/adapter.rs` selects the existing Vulkan fence pool for Android gfxstream adapters backed by SwiftShader. The affected SwiftShader driver can time out waiting for a timeline value below its completed counter. At first acquire the swapchain's previous submission index is zero, while startup uploads can already have advanced the timeline.

`src/vulkan/device.rs` uses dedicated image memory for Android gfxstream SwiftShader on Vulkan 1.1 and later, as selected by `src/vulkan/adapter.rs`.

On Android gfxstream SwiftShader, queue uploads carry staging bytes in Vulkan update commands. Aligned buffer writes update the destination directly. Texture uploads update the staging buffer and synchronize its transfer reads before the image copy. This avoids stale host-visible staging bytes during startup.

`src/gles/egl.rs` requests at least eight bits per channel on Android. This keeps the EGL native visual and the advertised RGBA8 surface format at matching precision, including when an sRGB EGL window is unavailable.

Remove the Cargo override and this source copy when updating to a released wgpu version that contains the fixes.
