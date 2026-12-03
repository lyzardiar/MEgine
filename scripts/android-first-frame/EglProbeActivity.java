package com.mengine.eglprobe;

import android.app.Activity;
import android.graphics.PixelFormat;
import android.opengl.GLSurfaceView;
import android.os.Bundle;
import android.util.Log;
import java.nio.ByteBuffer;
import javax.microedition.khronos.egl.EGLConfig;
import javax.microedition.khronos.opengles.GL10;

import static android.opengl.GLES30.*;

public final class EglProbeActivity extends Activity {
    @Override
    public void onCreate(Bundle state) {
        super.onCreate(state);
        String mode = getIntent().getStringExtra("mode");
        boolean rgb565 = getIntent().getBooleanExtra("rgb565", false);
        GLSurfaceView view = new GLSurfaceView(this);
        view.setEGLContextClientVersion(3);
        if (rgb565) {
            view.getHolder().setFormat(PixelFormat.RGB_565);
            view.setEGLConfigChooser(5, 6, 5, 0, 0, 0);
        } else {
            view.getHolder().setFormat(PixelFormat.RGBX_8888);
            view.setEGLConfigChooser(8, 8, 8, 0, 0, 0);
        }
        view.setRenderer(new Probe(mode));
        view.setRenderMode(GLSurfaceView.RENDERMODE_WHEN_DIRTY);
        setContentView(view);
    }

    private static final class Probe implements GLSurfaceView.Renderer {
        private final String mode;
        private int width;
        private int height;

        Probe(String mode) {
            this.mode = mode;
        }

        @Override
        public void onSurfaceCreated(GL10 gl, EGLConfig config) {
            int[] bits = new int[4];
            glGetIntegerv(GL_RED_BITS, bits, 0);
            glGetIntegerv(GL_GREEN_BITS, bits, 1);
            glGetIntegerv(GL_BLUE_BITS, bits, 2);
            glGetIntegerv(GL_ALPHA_BITS, bits, 3);
            Log.i("EglFrameProbe", "renderer=" + glGetString(GL_RENDERER) + " version=" + glGetString(GL_VERSION)
                + " window_rgba_bits=" + bits[0] + "," + bits[1] + "," + bits[2] + "," + bits[3]);
        }

        @Override
        public void onSurfaceChanged(GL10 gl, int width, int height) {
            this.width = width;
            this.height = height;
        }

        @Override
        public void onDrawFrame(GL10 gl) {
            glViewport(0, 0, width, height);
            if ("direct".equals(mode)) {
                paint();
                Log.i("EglFrameProbe", "mode=direct window=" + pixel() + " error=" + glGetError());
                return;
            }
            int[] framebuffer = new int[1];
            int[] buffer = new int[1];
            glGenFramebuffers(1, framebuffer, 0);
            glGenRenderbuffers(1, buffer, 0);
            glBindFramebuffer(GL_FRAMEBUFFER, framebuffer[0]);
            glBindRenderbuffer(GL_RENDERBUFFER, buffer[0]);
            glRenderbufferStorage(GL_RENDERBUFFER, GL_RGBA8, width, height);
            glFramebufferRenderbuffer(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_RENDERBUFFER, buffer[0]);
            int status = glCheckFramebufferStatus(GL_FRAMEBUFFER);
            paint();
            String source = pixel();
            int sourceError = glGetError();
            glBindFramebuffer(GL_DRAW_FRAMEBUFFER, 0);
            boolean flipped = "flipped".equals(mode);
            glBlitFramebuffer(0, flipped ? height : 0, width, flipped ? 0 : height,
                              0, 0, width, height, GL_COLOR_BUFFER_BIT, GL_NEAREST);
            int blitError = glGetError();
            glBindFramebuffer(GL_READ_FRAMEBUFFER, 0);
            String window = pixel();
            Log.i("EglFrameProbe", "mode=" + mode + " framebuffer=" + status + " source=" + source + " source_error=" + sourceError
                + " window=" + window + " blit_error=" + blitError + " read_error=" + glGetError());
            glDeleteFramebuffers(1, framebuffer, 0);
            glDeleteRenderbuffers(1, buffer, 0);
        }

        private void paint() {
            glClearColor(0.25f, 0.65f, 0.9f, 1.0f);
            glClear(GL_COLOR_BUFFER_BIT);
        }

        private String pixel() {
            ByteBuffer rgb = ByteBuffer.allocateDirect(4);
            glReadPixels(width / 2, height / 2, 1, 1, GL_RGBA, GL_UNSIGNED_BYTE, rgb);
            return (rgb.get(0) & 255) + "," + (rgb.get(1) & 255) + "," + (rgb.get(2) & 255);
        }
    }
}
