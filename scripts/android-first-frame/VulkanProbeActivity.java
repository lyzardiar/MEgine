package com.mengine.vkprobe;

import android.app.Activity;
import android.os.Bundle;
import android.view.Surface;
import android.view.SurfaceHolder;
import android.view.SurfaceView;

public final class VulkanProbeActivity extends Activity implements SurfaceHolder.Callback {
    static {
        System.loadLibrary("vk_probe");
    }

    private boolean started;

    @Override public void onCreate(Bundle savedState) {
        super.onCreate(savedState);
        SurfaceView view = new SurfaceView(this);
        view.getHolder().addCallback(this);
        setContentView(view);
    }

    @Override public void surfaceCreated(SurfaceHolder holder) {
        if (started) return;
        started = true;
        String mode = getIntent().getStringExtra("mode");
        Surface surface = holder.getSurface();
        new Thread(() -> runProbe(surface, mode), "vulkan-probe").start();
    }

    @Override public void surfaceChanged(SurfaceHolder holder, int format, int width, int height) {}
    @Override public void surfaceDestroyed(SurfaceHolder holder) {}
    private static native void runProbe(Surface surface, String mode);
}
