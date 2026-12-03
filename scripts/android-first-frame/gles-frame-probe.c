// Android GLES layer for sampling the Player's real presentation framebuffers.
#include <EGL/egl.h>
#include <GLES3/gl3.h>
#include <android/log.h>
#include <string.h>

typedef void *(*NextAddress)(void *, const char *);
typedef void (*Blit)(GLint, GLint, GLint, GLint, GLint, GLint, GLint, GLint, GLbitfield, GLenum);
typedef void (*Draw)(GLenum, GLint, GLsizei, GLsizei);
typedef void (*DrawElements)(GLenum, GLsizei, GLenum, const void *, GLsizei);
typedef void (*Clear)(GLenum, GLint, const GLfloat *);
typedef EGLBoolean (*Swap)(EGLDisplay, EGLSurface);

static void *layer;
static NextAddress next;
static Blit blit;
static Draw draw_instanced;
static DrawElements draw_elements_instanced;
static Clear clear_buffer;
static Swap swap;
static _Thread_local unsigned frame;
static _Thread_local EGLSurface last_surface;
static _Thread_local unsigned sampled_draws;
static _Thread_local unsigned sampled_clears;
static _Thread_local unsigned sampled_indexed;

static void sample(const char *stage, GLint width, GLint height) {
    GLubyte pixels[5][4] = {{0}};
    GLenum status = glCheckFramebufferStatus(GL_READ_FRAMEBUFFER);
    GLint framebuffer = 0;
    glGetIntegerv(GL_READ_FRAMEBUFFER_BINDING, &framebuffer);
    for (int i = 0; i < 3; ++i) {
        glReadPixels(width * (i + 1) / 4, height * (i + 1) / 4, 1, 1, GL_RGBA, GL_UNSIGNED_BYTE, pixels[i]);
    }
    // The ordinary fixture draws near the top. Include both Y orientations of that region.
    glReadPixels(width / 6, height / 9, 1, 1, GL_RGBA, GL_UNSIGNED_BYTE, pixels[3]);
    glReadPixels(width / 6, height * 8 / 9, 1, 1, GL_RGBA, GL_UNSIGNED_BYTE, pixels[4]);
    __android_log_print(ANDROID_LOG_INFO, "MEngineGlesProbe",
        "stage=%s fbo=%d status=0x%x error=0x%x rgba=%u,%u,%u,%u/%u,%u,%u,%u/%u,%u,%u,%u/%u,%u,%u,%u/%u,%u,%u,%u",
        stage, framebuffer, status, glGetError(),
        pixels[0][0], pixels[0][1], pixels[0][2], pixels[0][3],
        pixels[1][0], pixels[1][1], pixels[1][2], pixels[1][3],
        pixels[2][0], pixels[2][1], pixels[2][2], pixels[2][3],
        pixels[3][0], pixels[3][1], pixels[3][2], pixels[3][3],
        pixels[4][0], pixels[4][1], pixels[4][2], pixels[4][3]);
}

static void trace_blit(GLint sx0, GLint sy0, GLint sx1, GLint sy1, GLint dx0, GLint dy0,
                       GLint dx1, GLint dy1, GLbitfield mask, GLenum filter) {
    EGLSurface surface = eglGetCurrentSurface(EGL_DRAW);
    if (surface != last_surface && surface != EGL_NO_SURFACE) {
        frame = 0;
        last_surface = surface;
        sampled_draws = 0;
    }
    GLint draw = -1;
    if (surface != EGL_NO_SURFACE && frame == 0) glGetIntegerv(GL_DRAW_FRAMEBUFFER_BINDING, &draw);
    GLenum previous = draw == 0 ? glGetError() : GL_NO_ERROR;
    blit(sx0, sy0, sx1, sy1, dx0, dy0, dx1, dy1, mask, filter);
    if (draw == 0) {
        GLenum error = glGetError();
        GLint read = 0;
        glGetIntegerv(GL_READ_FRAMEBUFFER_BINDING, &read);
        __android_log_print(ANDROID_LOG_INFO, "MEngineGlesProbe", "blit error=0x%x prior=0x%x source=%d size=%dx%d",
            error, previous, read, dx1, dy1);
        glBindFramebuffer(GL_READ_FRAMEBUFFER, 0);
        sample("egl_window", dx1, dy1);
        glBindFramebuffer(GL_READ_FRAMEBUFFER, read);
        sample("wgpu_present_target", sx1, sy0 > sy1 ? sy0 : sy1);
    }
}

static void trace_draw(GLenum mode, GLint first, GLsizei count, GLsizei instances) {
    GLuint coverage_query = 0;
    if (sampled_draws < 2 && mode == GL_TRIANGLES && count == 3 && instances == 1) {
        glGenQueries(1, &coverage_query);
        glBeginQuery(GL_ANY_SAMPLES_PASSED, coverage_query);
    }
    draw_instanced(mode, first, count, instances);
    if (coverage_query) {
        GLuint covered = 0;
        glEndQuery(GL_ANY_SAMPLES_PASSED);
        glGetQueryObjectuiv(coverage_query, GL_QUERY_RESULT, &covered);
        glDeleteQueries(1, &coverage_query);
        __android_log_print(ANDROID_LOG_INFO, "MEngineGlesProbe", "fullscreen_coverage=%u error=0x%x", covered, glGetError());
    }
    if (sampled_draws >= 12 || mode != GL_TRIANGLES || count != 3 || instances != 1) return;
    GLint type = 0, target = 0;
    glGetIntegerv(GL_DRAW_FRAMEBUFFER_BINDING, &target);
    if (!target) return;
    glGetFramebufferAttachmentParameteriv(GL_DRAW_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_FRAMEBUFFER_ATTACHMENT_OBJECT_TYPE, &type);
    if (type != GL_RENDERBUFFER && type != GL_TEXTURE) return;
    GLint active, source, read, viewport[4];
    glGetIntegerv(GL_ACTIVE_TEXTURE, &active);
    glActiveTexture(GL_TEXTURE0);
    glGetIntegerv(GL_TEXTURE_BINDING_2D, &source);
    glActiveTexture(active);
    if (!source) return;
    ++sampled_draws;
    glGetIntegerv(GL_VIEWPORT, viewport);
    if (sampled_draws <= 2) {
        GLint scissor[4], program, draw_buffer;
        GLboolean color_mask[4];
        glGetIntegerv(GL_SCISSOR_BOX, scissor);
        glGetIntegerv(GL_CURRENT_PROGRAM, &program);
        glGetIntegerv(GL_DRAW_BUFFER0, &draw_buffer);
        glGetBooleanv(GL_COLOR_WRITEMASK, color_mask);
        __android_log_print(ANDROID_LOG_INFO, "MEngineGlesProbe",
            "draw program=%d target=%d source=%d viewport=%d,%d,%d,%d scissor=%d,%d,%d,%d draw_buffer=0x%x mask=%u%u%u%u",
            program, target, source, viewport[0], viewport[1], viewport[2], viewport[3],
            scissor[0], scissor[1], scissor[2], scissor[3], draw_buffer,
            color_mask[0], color_mask[1], color_mask[2], color_mask[3]);
    }
    glGetIntegerv(GL_READ_FRAMEBUFFER_BINDING, &read);
    GLuint probe;
    glGenFramebuffers(1, &probe);
    glBindFramebuffer(GL_READ_FRAMEBUFFER, probe);
    glFramebufferTexture2D(GL_READ_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, source, 0);
    if (type == GL_RENDERBUFFER) sample("scene_srgb_source", viewport[2], viewport[3]);
    else sample("scene_composite_source_origin", 1, 1);
    glBindFramebuffer(GL_READ_FRAMEBUFFER, target);
    sample(type == GL_RENDERBUFFER ? "present_draw" : "scene_composite_output", viewport[2], viewport[3]);
    glBindFramebuffer(GL_READ_FRAMEBUFFER, read);
    glDeleteFramebuffers(1, &probe);
}

static void trace_draw_elements(GLenum mode, GLsizei count, GLenum type, const void *indices, GLsizei instances) {
    draw_elements_instanced(mode, count, type, indices, instances);
    if (sampled_indexed >= 4 || mode != GL_TRIANGLES) return;
    GLint target, read, viewport[4];
    glGetIntegerv(GL_DRAW_FRAMEBUFFER_BINDING, &target);
    if (!target) return;
    ++sampled_indexed;
    glGetIntegerv(GL_READ_FRAMEBUFFER_BINDING, &read);
    glGetIntegerv(GL_VIEWPORT, viewport);
    glBindFramebuffer(GL_READ_FRAMEBUFFER, target);
    sample("scene_indexed_output", viewport[2], viewport[3]);
    glBindFramebuffer(GL_READ_FRAMEBUFFER, read);
}

static void trace_clear(GLenum buffer, GLint drawbuffer, const GLfloat *color) {
    clear_buffer(buffer, drawbuffer, color);
    if (sampled_clears >= 20 || buffer != GL_COLOR || drawbuffer != 0 || !(color[0] || color[1] || color[2])) return;
    GLint target = 0, read = 0;
    glGetIntegerv(GL_DRAW_FRAMEBUFFER_BINDING, &target);
    if (!target) return;
    ++sampled_clears;
    glGetIntegerv(GL_READ_FRAMEBUFFER_BINDING, &read);
    glBindFramebuffer(GL_READ_FRAMEBUFFER, target);
    __android_log_print(ANDROID_LOG_INFO, "MEngineGlesProbe", "clear fbo=%d linear=%f,%f,%f,%f",
        target, color[0], color[1], color[2], color[3]);
    sample("scene_clear", 1, 1);
    glBindFramebuffer(GL_READ_FRAMEBUFFER, read);
}

static EGLBoolean trace_swap(EGLDisplay display, EGLSurface surface) {
    ++frame;
    return swap(display, surface);
}

__attribute__((visibility("default")))
void AndroidGLESLayer_Initialize(void *id, NextAddress address) {
    layer = id;
    next = address;
    __android_log_print(ANDROID_LOG_INFO, "MEngineGlesProbe", "initialized");
}

__attribute__((visibility("default")))
void *AndroidGLESLayer_GetProcAddress(const char *name, void *address) {
    if (!strcmp(name, "glBlitFramebuffer")) {
        blit = (Blit)address;
        return (void *)trace_blit;
    }
    if (!strcmp(name, "eglSwapBuffers")) {
        swap = (Swap)address;
        return (void *)trace_swap;
    }
    if (!strcmp(name, "glDrawArraysInstanced")) {
        draw_instanced = (Draw)address;
        return (void *)trace_draw;
    }
    if (!strcmp(name, "glDrawElementsInstanced")) {
        draw_elements_instanced = (DrawElements)address;
        return (void *)trace_draw_elements;
    }
    if (!strcmp(name, "glClearBufferfv")) {
        clear_buffer = (Clear)address;
        return (void *)trace_clear;
    }
    return address ? address : next(layer, name);
}
