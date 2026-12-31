#[cfg(target_os = "windows")]
mod imp {
    use alloc::{sync::Arc, vec::Vec};
    use ash::vk;
    use std::{
        sync::{Condvar, Mutex as StdMutex},
        thread::{self, JoinHandle},
    };

    use super::super::{command::ALLOCATION_GRANULARITY, DeviceShared};

    // Three allocation batches (48 CBs) cover two 32-CB driver slabs on AMD Windows.
    const PREWARM_COMMAND_BUFFERS: u32 = ALLOCATION_GRANULARITY * 3;
    // Record enough commands and inline bytes so AMD PAL allocates IB and embedded-data
    // chunks off the render thread before the pool is reset and handed out.
    const PREWARM_UPDATE_BYTES: usize = 65536;
    const PREWARM_UPDATES: u32 = 16;
    const TARGET_READY: usize = 16;
    const LOW_WATER: usize = 12;
    const MAX_WORKERS: usize = 1;

    struct ScratchBuffer {
        buffer: vk::Buffer,
        memory: vk::DeviceMemory,
        bytes: Vec<u8>,
    }

    impl ScratchBuffer {
        fn new(shared: &DeviceShared) -> Option<Self> {
            let buf_info = vk::BufferCreateInfo::default()
                .size(PREWARM_UPDATE_BYTES as u64)
                .usage(vk::BufferUsageFlags::TRANSFER_DST)
                .sharing_mode(vk::SharingMode::EXCLUSIVE);
            let buffer = unsafe { shared.raw.create_buffer(&buf_info, None) }.ok()?;
            let req = unsafe { shared.raw.get_buffer_memory_requirements(buffer) };
            let props = unsafe {
                shared
                    .instance
                    .raw
                    .get_physical_device_memory_properties(shared.physical_device)
            };
            let mem_type = (0..props.memory_type_count).find(|&i| {
                (req.memory_type_bits & (1 << i)) != 0
                    && props.memory_types[i as usize]
                        .property_flags
                        .contains(vk::MemoryPropertyFlags::DEVICE_LOCAL)
            });
            let Some(memory_type_index) = mem_type else {
                unsafe { shared.raw.destroy_buffer(buffer, None) };
                return None;
            };
            let alloc_info = vk::MemoryAllocateInfo::default()
                .allocation_size(req.size)
                .memory_type_index(memory_type_index);
            let Ok(memory) = (unsafe { shared.raw.allocate_memory(&alloc_info, None) }) else {
                unsafe { shared.raw.destroy_buffer(buffer, None) };
                return None;
            };
            if unsafe { shared.raw.bind_buffer_memory(buffer, memory, 0) }.is_err() {
                unsafe {
                    shared.raw.destroy_buffer(buffer, None);
                    shared.raw.free_memory(memory, None);
                }
                return None;
            }
            Some(Self {
                buffer,
                memory,
                bytes: alloc::vec![0u8; PREWARM_UPDATE_BYTES],
            })
        }

        fn destroy(self, shared: &DeviceShared) {
            unsafe {
                shared.raw.destroy_buffer(self.buffer, None);
                shared.raw.free_memory(self.memory, None);
            }
        }
    }

    struct State {
        ready: Vec<(vk::CommandPool, Vec<vk::CommandBuffer>)>,
        in_flight: usize,
        stop: bool,
        started: bool,
    }

    pub(in super::super) struct CommandPoolWarmer {
        enabled: bool,
        state: Arc<(StdMutex<State>, Condvar)>,
        workers: parking_lot::Mutex<Vec<JoinHandle<()>>>,
    }

    impl CommandPoolWarmer {
        pub(in super::super) fn new(vendor_id: u32) -> Self {
            Self {
                enabled: vendor_id == crate::auxil::db::amd::VENDOR,
                state: Arc::new((
                    StdMutex::new(State {
                        ready: Vec::with_capacity(TARGET_READY),
                        in_flight: 0,
                        stop: false,
                        started: false,
                    }),
                    Condvar::new(),
                )),
                workers: parking_lot::Mutex::new(Vec::new()),
            }
        }

        pub(in super::super) fn take(
            &self,
            shared: &Arc<DeviceShared>,
            family_index: u32,
        ) -> Option<(vk::CommandPool, Vec<vk::CommandBuffer>)> {
            if !self.enabled || family_index != shared.family_index {
                return None;
            }
            let (popped, should_start, should_notify) = {
                let mut guard = self.state.0.lock().ok()?;
                let popped = guard.ready.pop();
                let should_start = !guard.started && !guard.stop;
                if should_start {
                    guard.started = true;
                }
                let should_notify = !guard.stop && guard.ready.len() + guard.in_flight < LOW_WATER;
                (popped, should_start, should_notify)
            };
            if should_start {
                self.start_workers(shared);
            } else if should_notify {
                self.state.1.notify_all();
            }
            popped
        }

        fn start_workers(&self, shared: &Arc<DeviceShared>) {
            let count = thread::available_parallelism()
                .map_or(1, |n| if n.get() >= 4 { MAX_WORKERS } else { 1 });
            let mut workers = self.workers.lock();
            for index in 0..count {
                let shared = Arc::clone(shared);
                let state = Arc::clone(&self.state);
                let spawned = thread::Builder::new()
                    .name(alloc::format!("wgpu-vk-pool-warmer-{index}"))
                    .spawn(move || worker_loop(shared, state));
                if let Ok(handle) = spawned {
                    workers.push(handle);
                }
            }
        }

        pub(in super::super) fn shutdown(&self, shared: &DeviceShared) {
            if !self.enabled {
                return;
            }
            let leftovers = {
                let mut guard = match self.state.0.lock() {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
                guard.stop = true;
                self.state.1.notify_all();
                core::mem::take(&mut guard.ready)
            };
            for handle in self.workers.lock().drain(..) {
                let _ = handle.join();
            }
            for (pool, _) in leftovers {
                unsafe { shared.raw.destroy_command_pool(pool, None) };
            }
        }
    }

    fn worker_loop(shared: Arc<DeviceShared>, state: Arc<(StdMutex<State>, Condvar)>) {
        let scratch = ScratchBuffer::new(&shared);
        loop {
            {
                let mut guard = match state.0.lock() {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
                while !guard.stop && guard.ready.len() + guard.in_flight >= TARGET_READY {
                    guard = match state.1.wait(guard) {
                        Ok(guard) => guard,
                        Err(poisoned) => poisoned.into_inner(),
                    };
                }
                if guard.stop {
                    break;
                }
                guard.in_flight += 1;
            }

            let warmed = warm_one(&shared, scratch.as_ref());
            let discard = {
                let mut guard = match state.0.lock() {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
                guard.in_flight -= 1;
                match warmed {
                    Some((pool, bufs)) if !guard.stop && guard.ready.len() < TARGET_READY => {
                        guard.ready.push((pool, bufs));
                        None
                    }
                    Some((pool, _)) => Some(pool),
                    None => {
                        guard.stop = true;
                        state.1.notify_all();
                        break;
                    }
                }
            };
            if let Some(pool) = discard {
                unsafe { shared.raw.destroy_command_pool(pool, None) };
            }
        }
        if let Some(scratch) = scratch {
            scratch.destroy(&shared);
        }
    }

    fn warm_one(
        shared: &DeviceShared,
        scratch: Option<&ScratchBuffer>,
    ) -> Option<(vk::CommandPool, Vec<vk::CommandBuffer>)> {
        let pool_info = vk::CommandPoolCreateInfo::default()
            .queue_family_index(shared.family_index)
            .flags(vk::CommandPoolCreateFlags::TRANSIENT);
        let pool = unsafe { shared.raw.create_command_pool(&pool_info, None) }.ok()?;
        let alloc_info = vk::CommandBufferAllocateInfo::default()
            .command_pool(pool)
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_buffer_count(PREWARM_COMMAND_BUFFERS);
        let Ok(bufs) = (unsafe { shared.raw.allocate_command_buffers(&alloc_info) }) else {
            unsafe { shared.raw.destroy_command_pool(pool, None) };
            return None;
        };
        let begin_info = vk::CommandBufferBeginInfo::default()
            .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
        let barrier = [vk::MemoryBarrier::default()];
        for (i, &cb) in bufs.iter().enumerate() {
            if unsafe { shared.raw.begin_command_buffer(cb, &begin_info) }.is_err() {
                unsafe { shared.raw.destroy_command_pool(pool, None) };
                return None;
            }
            unsafe {
                shared.raw.cmd_pipeline_barrier(
                    cb,
                    vk::PipelineStageFlags::TOP_OF_PIPE,
                    vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                    vk::DependencyFlags::empty(),
                    &barrier,
                    &[],
                    &[],
                );
                if i == 0 {
                    if let Some(scratch) = scratch {
                        for _ in 0..PREWARM_UPDATES {
                            shared
                                .raw
                                .cmd_update_buffer(cb, scratch.buffer, 0, &scratch.bytes);
                        }
                    }
                }
            }
            if unsafe { shared.raw.end_command_buffer(cb) }.is_err() {
                unsafe { shared.raw.destroy_command_pool(pool, None) };
                return None;
            }
        }
        if unsafe {
            shared
                .raw
                .reset_command_pool(pool, vk::CommandPoolResetFlags::default())
        }
        .is_err()
        {
            unsafe { shared.raw.destroy_command_pool(pool, None) };
            return None;
        }
        Some((pool, bufs))
    }
}

#[cfg(not(target_os = "windows"))]
mod imp {
    use alloc::{sync::Arc, vec::Vec};
    use ash::vk;

    use super::super::DeviceShared;

    pub(in super::super) struct CommandPoolWarmer;

    impl CommandPoolWarmer {
        #[inline]
        pub(in super::super) fn new(_vendor_id: u32) -> Self {
            Self
        }

        #[inline]
        pub(in super::super) fn take(
            &self,
            _shared: &Arc<DeviceShared>,
            _family_index: u32,
        ) -> Option<(vk::CommandPool, Vec<vk::CommandBuffer>)> {
            None
        }

        #[inline]
        pub(in super::super) fn shutdown(&self, _shared: &DeviceShared) {}
    }
}

pub(super) use imp::CommandPoolWarmer;
