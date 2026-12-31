package com.mengine.player;

import android.app.AlertDialog;
import android.app.NativeActivity;
import android.content.pm.PackageManager;
import android.graphics.Insets;
import android.os.Build;
import android.os.Bundle;
import android.view.DisplayCutout;
import android.view.SurfaceHolder;
import android.view.View;
import android.view.Window;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.WindowManager;

import java.util.LinkedHashSet;

public final class MEngineActivity extends NativeActivity {
    private static final int PERMISSION_REQUEST_CODE = 0x4d45;
    private final LinkedHashSet<String> permissionQueue = new LinkedHashSet<>();
    private String requestingPermission;
    private volatile int[] insets = new int[7];
    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        View decor = getWindow().getDecorView();
        decor.setOnApplyWindowInsetsListener((view, applied) -> {
            updateInsets(view, applied);
            return view.onApplyWindowInsets(applied);
        });
        decor.addOnLayoutChangeListener((view, l, t, r, b, oldL, oldT, oldR, oldB) ->
            updateInsets(view, view.getRootWindowInsets()));
        enterFullscreen();
        decor.requestApplyInsets();
    }
    @Override
    protected void onResume() {
        super.onResume();
        enterFullscreen();
    }
    @Override
    public void onWindowFocusChanged(boolean focused) {
        super.onWindowFocusChanged(focused);
        if (focused) enterFullscreen();
    }
    private void enterFullscreen() {
        Window window = getWindow();
        if (Build.VERSION.SDK_INT >= 28) {
            WindowManager.LayoutParams params = window.getAttributes();
            params.layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES;
            window.setAttributes(params);
        }
        if (Build.VERSION.SDK_INT >= 30) {
            window.setDecorFitsSystemWindows(false);
            WindowInsetsController controller = window.getInsetsController();
            if (controller != null) {
                controller.setSystemBarsBehavior(WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
                controller.hide(WindowInsets.Type.systemBars());
            }
        } else {
            window.getDecorView().setSystemUiVisibility(View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY
                | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
                | View.SYSTEM_UI_FLAG_FULLSCREEN | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION);
        }
    }
    @Override
    public void surfaceChanged(SurfaceHolder holder, int format, int width, int height) {
        View decor = getWindow().getDecorView();
        updateInsets(decor, decor.getRootWindowInsets());
        super.surfaceChanged(holder, format, width, height);
    }

    @Override
    public void surfaceDestroyed(SurfaceHolder holder) {
        insets = new int[7];
        super.surfaceDestroyed(holder);
    }

    private void updateInsets(View decor, WindowInsets applied) {
        if (applied == null) return;
        int[] next = new int[7];
        // Decor insets are relative to the window frame and already account for window clipping.
        if (Build.VERSION.SDK_INT >= 35) {
            android.util.Size frame = applied.getFrame();
            next[5] = frame.getWidth();
            next[6] = frame.getHeight();
        } else {
            next[5] = decor.getWidth();
            next[6] = decor.getHeight();
        }
        if (Build.VERSION.SDK_INT >= 28) {
            DisplayCutout cutout = applied.getDisplayCutout();
            if (cutout != null) {
                next[0] = cutout.getSafeInsetLeft();
                next[1] = cutout.getSafeInsetTop();
                next[2] = cutout.getSafeInsetRight();
                next[3] = cutout.getSafeInsetBottom();
            }
        }
        if (Build.VERSION.SDK_INT >= 29) {
            Insets gestures = applied.getMandatorySystemGestureInsets();
            next[0] = Math.max(next[0], gestures.left);
            next[1] = Math.max(next[1], gestures.top);
            next[2] = Math.max(next[2], gestures.right);
            next[3] = Math.max(next[3], gestures.bottom);
        }
        if (Build.VERSION.SDK_INT >= 30) next[4] = applied.getInsets(WindowInsets.Type.ime()).bottom;
        insets = next;
    }
    public int[] getSafeAreaInsetsPx() {
        int[] current = insets;
        return new int[] {current[0], current[1], current[2], current[3]};
    }

    public int[] getSafeAreaSnapshotPx() {
        return insets.clone();
    }

    public int getImeBottomInsetPx() {
        return insets[4];
    }

    public synchronized int getEnginePermissionStatus(String name) {
        if (checkSelfPermission(name) == PackageManager.PERMISSION_GRANTED) return 1;
        if (name.equals(requestingPermission) || permissionQueue.contains(name)) return 2;
        return 0;
    }

    public void requestEnginePermission(String name) {
        synchronized (this) {
            if (getEnginePermissionStatus(name) != 0) return;
            permissionQueue.add(name);
        }
        runOnUiThread(this::requestNextEnginePermission);
    }

    private synchronized void requestNextEnginePermission() {
        if (requestingPermission != null) return;
        while (!permissionQueue.isEmpty()) {
            String name = permissionQueue.iterator().next();
            permissionQueue.remove(name);
            if (isFinishing() || isDestroyed() || checkSelfPermission(name) == PackageManager.PERMISSION_GRANTED) continue;
            requestingPermission = name;
            try {
                requestPermissions(new String[] {name}, PERMISSION_REQUEST_CODE);
                return;
            } catch (RuntimeException exception) {
                requestingPermission = null;
                android.util.Log.w("MEngine", "Could not request permission " + name, exception);
            }
        }
    }

    @Override
    public void onRequestPermissionsResult(int requestCode, String[] permissions, int[] grantResults) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults);
        if (requestCode != PERMISSION_REQUEST_CODE) return;
        synchronized (this) { requestingPermission = null; }
        getWindow().getDecorView().post(this::requestNextEnginePermission);
    }

    public void showFatalErrorDialog(String code, String message) {
        runOnUiThread(() -> {
            if (!isFinishing() && !isDestroyed()) new AlertDialog.Builder(this)
                .setTitle(code).setMessage(message).setPositiveButton(android.R.string.ok, (dialog, which) -> finish()).show();
        });
    }
}
