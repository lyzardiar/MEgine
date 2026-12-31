// Forward fragment entry points that also write the decal receiver attachment.

struct ReceiverOut {
    @location(0) color: vec4<f32>,
    @location(1) layer: vec4<f32>,
};

struct ReceiverCutoutOut {
    @location(0) color: vec4<f32>,
    @location(1) layer: vec4<f32>,
    @builtin(sample_mask) mask: u32,
};

fn receiver_layer_index(in: VsOut) -> vec4<f32> {
    // Zero means no receiver. Rgba16Float stores every layer index exactly.
    return vec4<f32>(f32(countTrailingZeros(objects[in.obj_idx].skin_info.w) + 1u), 0.0, 0.0, 0.0);
}

@fragment
fn fs_main_receiver(in: VsOut, @builtin(front_facing) front_facing: bool) -> ReceiverOut {
    return ReceiverOut(fs_main_impl(in, front_facing), receiver_layer_index(in));
}

@fragment
fn fs_opaque_msaa_receiver(in: VsOut, @builtin(front_facing) front_facing: bool) -> ReceiverOut {
    return ReceiverOut(shade_surface(in, front_facing, prepare_surface(in, front_facing), 1.0, true), receiver_layer_index(in));
}

@fragment
fn fs_main_a2c_receiver(in: VsOut, @builtin(front_facing) front_facing: bool) -> ReceiverCutoutOut {
    let cutout = cutout_msaa(in, front_facing);
    return ReceiverCutoutOut(cutout.color, receiver_layer_index(in), cutout.mask);
}
