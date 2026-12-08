// The window of pane: an event-driven SDL3 + SDL3_ttf window on its own thread that paints the latest draw list and pushes input events to a port.
#include "pane_fonts.h"
#include <SDL3/SDL.h>
#include <SDL3_ttf/SDL_ttf.h>
#ifdef _WIN32
#include "pane_win32.h"
#define EXPORT __declspec(dllexport)
#define strdup _strdup
typedef PaneThread pane_thread_t;
typedef PaneMutex pane_mutex_t;
typedef PaneCond pane_cond_t;
#define PANE_MUTEX_INIT {NULL}
#define pm_init(m) pw_mutex_init(m)
#define pm_lock(m) pw_mutex_lock(m)
#define pm_unlock(m) pw_mutex_unlock(m)
#define pc_init(c) pw_cond_init(c)
#define pc_wait(c, m) pw_cond_wait(c, m)
#define pc_broadcast(c) pw_cond_broadcast(c)
#define pt_create(t, f, a) pw_thread_create(t, f, a)
#define pt_join(t) pw_thread_join(t)
#else
#include <pthread.h>
#define EXPORT __attribute__((visibility("default")))
typedef pthread_t pane_thread_t;
typedef pthread_mutex_t pane_mutex_t;
typedef pthread_cond_t pane_cond_t;
#define PANE_MUTEX_INIT PTHREAD_MUTEX_INITIALIZER
#define pm_init(m) pthread_mutex_init(m, NULL)
#define pm_lock(m) pthread_mutex_lock(m)
#define pm_unlock(m) pthread_mutex_unlock(m)
#define pc_init(c) pthread_cond_init(c, NULL)
#define pc_wait(c, m) pthread_cond_wait(c, m)
#define pc_broadcast(c) pthread_cond_broadcast(c)
#define pt_create(t, f, a) pthread_create(t, NULL, f, a)
#define pt_join(t) pthread_join(t, NULL)
#endif
#include <math.h>
#ifndef M_PI
#define M_PI 3.14159265358979323846
#endif
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CMD_WIDTH 12
#define ROUND_SEG 8

typedef struct MotePort MotePort;

typedef struct MoteHost {
    uint64_t size;
    int32_t (*port_push)(MotePort *, const uint8_t *, int64_t);
    void (*port_close)(MotePort *);
    int32_t (*fd_wait)(int32_t, int32_t, int64_t);
} MoteHost;

static MoteHost host;

EXPORT void mote_init(const MoteHost *given) { host = *given; }
EXPORT void mote_init_pane(const MoteHost *given) { host = *given; }

// Event kinds in the first of the six little-endian i32 words of a message.
enum {
    EVENT_CLICK = 1,
    EVENT_KEY = 2,
    EVENT_TEXT = 3,
    EVENT_WHEEL = 4,
    EVENT_RESIZED = 5,
    EVENT_CLOSE = 6,
    EVENT_KEY_DOWN = 8,
    EVENT_KEY_UP = 9,
    EVENT_MOUSE_MOVE = 10,
    EVENT_RELEASE = 11
};

typedef struct Window {
    pane_thread_t thread;
    pane_mutex_t lock;
    pane_cond_t started;
    MotePort *events;
    int width, height;
    char *title;
    int state;  // 0 starting, 1 running, -1 failed
    int stop;
    int headless;
    int raw;
    int64_t native_kind;
    int64_t native_display;
    int64_t native_window;
    int pixel_w;
    int pixel_h;
    int want_relative;
    uint32_t evt_present;
    uint32_t evt_close;
    uint32_t evt_relmouse;
    int64_t *commands;
    int64_t count;
    uint8_t *texts;
    int64_t texts_length;
} Window;

static pane_mutex_t only = PANE_MUTEX_INIT;
static int taken;

static void send_event(Window *window, int32_t kind, int32_t a, int32_t b, int32_t c, int32_t d, int32_t e) {
    int32_t words[6] = {kind, a, b, c, d, e};
    uint8_t bytes[24];
    for (int word = 0; word < 6; word++) {
        uint32_t value = (uint32_t)words[word];
        for (int at = 0; at < 4; at++) bytes[word * 4 + at] = (uint8_t)(value >> (8 * at));
    }
    host.port_push(window->events, bytes, 24);
}

static SDL_FColor fcolor_of(int64_t value) {
    return (SDL_FColor){
        (float)((value >> 24) & 0xff) / 255.0f,
        (float)((value >> 16) & 0xff) / 255.0f,
        (float)((value >> 8) & 0xff) / 255.0f,
        (float)(value & 0xff) / 255.0f
    };
}

static void set_draw_color(SDL_Renderer *r, int64_t value) {
    SDL_SetRenderDrawColor(
        r,
        (Uint8)((value >> 24) & 0xff),
        (Uint8)((value >> 16) & 0xff),
        (Uint8)((value >> 8) & 0xff),
        (Uint8)(value & 0xff)
    );
}

static void fill_rounded_rect(SDL_Renderer *r, float x, float y, float w, float h, float rad, int64_t color_val) {
    float max_r = (w < h ? w : h) * 0.5f;
    if (rad > max_r) rad = max_r;
    if (rad <= 0.5f) {
        SDL_FRect rect = {x, y, w, h};
        set_draw_color(r, color_val);
        SDL_RenderFillRect(r, &rect);
        return;
    }
    SDL_FColor col = fcolor_of(color_val);
    enum { N_PERIM = 4 * (ROUND_SEG + 1) };
    SDL_Vertex verts[N_PERIM + 1];
    int indices[N_PERIM * 3];
    float cx[4] = {x + w - rad, x + rad, x + rad, x + w - rad};
    float cy[4] = {y + h - rad, y + h - rad, y + rad, y + rad};
    float a0[4] = {0.0f, (float)M_PI * 0.5f, (float)M_PI, (float)M_PI * 1.5f};
    int v = 0;
    verts[v++] = (SDL_Vertex){{x + w * 0.5f, y + h * 0.5f}, col, {0, 0}};
    for (int corner = 0; corner < 4; corner++) {
        for (int s = 0; s <= ROUND_SEG; s++) {
            float ang = a0[corner] + ((float)M_PI * 0.5f) * ((float)s / (float)ROUND_SEG);
            verts[v++] = (SDL_Vertex){{cx[corner] + cosf(ang) * rad, cy[corner] + sinf(ang) * rad}, col, {0, 0}};
        }
    }
    for (int i = 0; i < N_PERIM; i++) {
        indices[i * 3 + 0] = 0;
        indices[i * 3 + 1] = 1 + i;
        indices[i * 3 + 2] = 1 + ((i + 1) % N_PERIM);
    }
    SDL_RenderGeometry(r, NULL, verts, N_PERIM + 1, indices, N_PERIM * 3);
}

static void draw_rounded_border(SDL_Renderer *r, float x, float y, float w, float h, float rad, float bw, int64_t color_val) {
    if (bw <= 0.0f || w <= 0.0f || h <= 0.0f) return;
    float max_r = (w < h ? w : h) * 0.5f;
    if (rad > max_r) rad = max_r;
    if (bw > max_r) bw = max_r;
    if (rad <= 0.5f) {
        set_draw_color(r, color_val);
        SDL_FRect edges[4] = {
            {x, y, w, bw},
            {x, y + h - bw, w, bw},
            {x, y + bw, bw, h - 2.0f * bw},
            {x + w - bw, y + bw, bw, h - 2.0f * bw}
        };
        SDL_RenderFillRects(r, edges, 4);
        return;
    }
    SDL_FColor col = fcolor_of(color_val);
    enum { N_PERIM = 4 * (ROUND_SEG + 1) };
    SDL_Vertex verts[N_PERIM * 2];
    int indices[N_PERIM * 6];
    float irad = rad - bw;
    if (irad < 0.0f) irad = 0.0f;
    float cx[4] = {x + w - rad, x + rad, x + rad, x + w - rad};
    float cy[4] = {y + h - rad, y + h - rad, y + rad, y + rad};
    float ix[4] = {x + w - bw - irad, x + bw + irad, x + bw + irad, x + w - bw - irad};
    float iy[4] = {y + h - bw - irad, y + h - bw - irad, y + bw + irad, y + bw + irad};
    float a0[4] = {0.0f, (float)M_PI * 0.5f, (float)M_PI, (float)M_PI * 1.5f};
    int k = 0;
    for (int corner = 0; corner < 4; corner++) {
        for (int s = 0; s <= ROUND_SEG; s++) {
            float ang = a0[corner] + ((float)M_PI * 0.5f) * ((float)s / (float)ROUND_SEG);
            float cs = cosf(ang), sn = sinf(ang);
            verts[k * 2 + 0] = (SDL_Vertex){{cx[corner] + cs * rad, cy[corner] + sn * rad}, col, {0, 0}};
            verts[k * 2 + 1] = (SDL_Vertex){{ix[corner] + cs * irad, iy[corner] + sn * irad}, col, {0, 0}};
            k++;
        }
    }
    for (int i = 0; i < N_PERIM; i++) {
        int next = (i + 1) % N_PERIM;
        int o0 = i * 2, i0 = i * 2 + 1;
        int o1 = next * 2, i1 = next * 2 + 1;
        indices[i * 6 + 0] = o0;
        indices[i * 6 + 1] = o1;
        indices[i * 6 + 2] = i0;
        indices[i * 6 + 3] = o1;
        indices[i * 6 + 4] = i1;
        indices[i * 6 + 5] = i0;
    }
    SDL_RenderGeometry(r, NULL, verts, N_PERIM * 2, indices, N_PERIM * 6);
}

enum { FONT_SLOTS = 32 };

typedef struct Sized {
    int font_id;
    int size;
    TTF_Font *font;
} Sized;

static Sized fonts[FONT_SLOTS];
static int fonts_used;
static int fonts_next;

static TTF_Font *font_for(int font_id, int size) {
    if (font_id < 0 || font_id >= PANE_FONT_COUNT) font_id = PANE_FONT_SANS;
    for (int at = 0; at < fonts_used; at++) {
        if (fonts[at].font_id == font_id && fonts[at].size == size) return fonts[at].font;
    }
    int data_len = 0;
    const uint8_t *data = pf_bytes(font_id, &data_len);
    float pt = (float)size * pf_line_ratio(font_id);
    if (pt < 1.0f) pt = 1.0f;
    SDL_IOStream *io = SDL_IOFromConstMem(data, (size_t)data_len);
    if (!io) return NULL;
    TTF_Font *font = TTF_OpenFontIO(io, true, pt);
    if (!font) return NULL;
    int slot = fonts_used < FONT_SLOTS ? fonts_used++ : fonts_next++ % FONT_SLOTS;
    if (fonts[slot].font) TTF_CloseFont(fonts[slot].font);
    fonts[slot] = (Sized){font_id, size, font};
    return font;
}

static void clear_fonts(void) {
    for (int at = 0; at < fonts_used; at++) {
        if (fonts[at].font) {
            TTF_CloseFont(fonts[at].font);
            fonts[at].font = NULL;
        }
    }
    fonts_used = 0;
    fonts_next = 0;
}

static void draw_text(TTF_TextEngine *engine, const char *text, int length, int64_t x, int64_t y, int size, int font_id, int64_t color_val) {
    if (length <= 0 || !engine) return;
    TTF_Font *font = font_for(font_id, size);
    if (!font) return;
    TTF_Text *t = TTF_CreateText(engine, font, text, (size_t)length);
    if (!t) return;
    TTF_SetTextColor(t, (Uint8)((color_val >> 24) & 0xff), (Uint8)((color_val >> 16) & 0xff), (Uint8)((color_val >> 8) & 0xff), (Uint8)(color_val & 0xff));
    int fh = TTF_GetFontHeight(font);
    float top = (float)y - (float)(fh - size) * 0.5f;
    TTF_DrawRendererText(t, (float)x, top);
    TTF_DestroyText(t);
}

static void apply_clip(SDL_Renderer *r, const SDL_Rect *stack, int depth) {
    SDL_SetRenderClipRect(r, depth > 0 ? &stack[depth - 1] : NULL);
}

static void paint(SDL_Renderer *r, TTF_TextEngine *engine, const int64_t *commands, int64_t count, const uint8_t *texts) {
    SDL_Rect stack[64];
    int depth = 0;
    for (int64_t index = 0; index < count; index++) {
        const int64_t *c = commands + index * CMD_WIDTH;
        switch (c[0]) {
        case 1:
            fill_rounded_rect(r, (float)c[1], (float)c[2], (float)c[3], (float)c[4], (float)c[6], c[5]);
            break;
        case 2:
            draw_text(engine, (const char *)texts + c[8], (int)c[9], c[1], c[2], (int)c[10], (int)c[11], c[5]);
            break;
        case 3:
            draw_rounded_border(r, (float)c[1], (float)c[2], (float)c[3], (float)c[4], (float)c[6], (float)c[7], c[5]);
            break;
        case 4:
            if (depth < 64) {
                SDL_Rect next = {(int)c[1], (int)c[2], (int)c[3], (int)c[4]};
                if (depth > 0) {
                    SDL_Rect top = stack[depth - 1];
                    int left = next.x > top.x ? next.x : top.x;
                    int upper = next.y > top.y ? next.y : top.y;
                    int right = next.x + next.w < top.x + top.w ? next.x + next.w : top.x + top.w;
                    int lower = next.y + next.h < top.y + top.h ? next.y + next.h : top.y + top.h;
                    next = (SDL_Rect){left, upper, right > left ? right - left : 0, lower > upper ? lower - upper : 0};
                }
                stack[depth++] = next;
                apply_clip(r, stack, depth);
            }
            break;
        case 5:
            if (depth > 0) depth--;
            apply_clip(r, stack, depth);
            break;
        }
    }
    SDL_SetRenderClipRect(r, NULL);
}

static int map_key(SDL_Keycode key) {
    if (key == SDLK_SPACE) return 32;
    if (key == SDLK_ESCAPE) return 256;
    if (key == SDLK_RETURN || key == SDLK_KP_ENTER) return 257;
    if (key == SDLK_TAB) return 258;
    if (key == SDLK_BACKSPACE) return 259;
    if (key == SDLK_RIGHT) return 262;
    if (key == SDLK_LEFT) return 263;
    if (key == SDLK_DOWN) return 264;
    if (key == SDLK_UP) return 265;
    if (key == SDLK_LSHIFT) return 340;
    if (key == SDLK_LCTRL) return 341;
    if (key == SDLK_LALT) return 342;
    if (key == SDLK_RSHIFT) return 344;
    if (key == SDLK_RCTRL) return 345;
    if (key == SDLK_RALT) return 346;
    if (key >= 'a' && key <= 'z') return (int)(key - 'a' + 'A');
    if (key >= 32 && key <= 126) return (int)key;
    return 0;
}

static void emit_utf8(Window *window, const char *s) {
    if (!s) return;
    const unsigned char *p = (const unsigned char *)s;
    while (*p) {
        int32_t cp = 0;
        if (p[0] < 0x80) {
            cp = p[0];
            p += 1;
        } else if ((p[0] & 0xE0) == 0xC0 && p[1]) {
            cp = ((p[0] & 0x1F) << 6) | (p[1] & 0x3F);
            p += 2;
        } else if ((p[0] & 0xF0) == 0xE0 && p[1] && p[2]) {
            cp = ((p[0] & 0x0F) << 12) | ((p[1] & 0x3F) << 6) | (p[2] & 0x3F);
            p += 3;
        } else if ((p[0] & 0xF8) == 0xF0 && p[1] && p[2] && p[3]) {
            cp = ((p[0] & 0x07) << 18) | ((p[1] & 0x3F) << 12) | ((p[2] & 0x3F) << 6) | (p[3] & 0x3F);
            p += 4;
        } else {
            p += 1;
            continue;
        }
        send_event(window, EVENT_TEXT, cp, 0, 0, 0, 0);
    }
}

static void *run(void *argument) {
    Window *window = argument;
    if (!SDL_Init(SDL_INIT_VIDEO) || (!window->raw && !TTF_Init())) {
        pm_lock(&window->lock);
        window->state = -1;
        pc_broadcast(&window->started);
        pm_unlock(&window->lock);
        return NULL;
    }
    uint32_t base_evt = SDL_RegisterEvents(3);
    window->evt_present = base_evt;
    window->evt_close = base_evt + 1;
    window->evt_relmouse = base_evt + 2;
    SDL_WindowFlags flags = SDL_WINDOW_RESIZABLE | SDL_WINDOW_HIGH_PIXEL_DENSITY;
#ifndef _WIN32
    if (window->raw) flags |= SDL_WINDOW_VULKAN;
#endif
    SDL_Window *sdl_win = SDL_CreateWindow(window->title, window->width, window->height, flags);
    SDL_Renderer *renderer = (!window->raw && sdl_win) ? SDL_CreateRenderer(sdl_win, NULL) : NULL;
    TTF_TextEngine *engine = (!window->raw && renderer) ? TTF_CreateRendererTextEngine(renderer) : NULL;
    if (!sdl_win || (!window->raw && (!renderer || !engine))) {
        if (engine) TTF_DestroyRendererTextEngine(engine);
        if (renderer) SDL_DestroyRenderer(renderer);
        if (sdl_win) SDL_DestroyWindow(sdl_win);
        if (!window->raw) TTF_Quit();
        SDL_Quit();
        pm_lock(&window->lock);
        window->state = -1;
        pc_broadcast(&window->started);
        pm_unlock(&window->lock);
        return NULL;
    }
    if (renderer) {
        SDL_SetRenderVSync(renderer, 1);
        SDL_SetRenderDrawBlendMode(renderer, SDL_BLENDMODE_BLEND);
    }
    SDL_StartTextInput(sdl_win);
    SDL_PropertiesID props = SDL_GetWindowProperties(sdl_win);
    int pw = window->width, ph = window->height;
    SDL_GetWindowSizeInPixels(sdl_win, &pw, &ph);
    int64_t n_kind = 0, n_disp = 0, n_win = 0;
#ifdef _WIN32
    void *hwnd = SDL_GetPointerProperty(props, SDL_PROP_WINDOW_WIN32_HWND_POINTER, NULL);
    void *hinst = SDL_GetPointerProperty(props, SDL_PROP_WINDOW_WIN32_INSTANCE_POINTER, NULL);
    if (hwnd) {
        n_kind = 1;
        n_disp = (int64_t)(intptr_t)hinst;
        n_win = (int64_t)(intptr_t)hwnd;
    }
#else
    void *wl_surf = SDL_GetPointerProperty(props, SDL_PROP_WINDOW_WAYLAND_SURFACE_POINTER, NULL);
    void *wl_disp = SDL_GetPointerProperty(props, SDL_PROP_WINDOW_WAYLAND_DISPLAY_POINTER, NULL);
    if (wl_surf && wl_disp) {
        n_kind = 3;
        n_disp = (int64_t)(intptr_t)wl_disp;
        n_win = (int64_t)(intptr_t)wl_surf;
    } else {
        void *xdisp = SDL_GetPointerProperty(props, SDL_PROP_WINDOW_X11_DISPLAY_POINTER, NULL);
        Sint64 xwin = SDL_GetNumberProperty(props, SDL_PROP_WINDOW_X11_WINDOW_NUMBER, 0);
        if (xdisp && xwin) {
            n_kind = 2;
            n_disp = (int64_t)(intptr_t)xdisp;
            n_win = (int64_t)xwin;
        }
    }
#endif
    pm_lock(&window->lock);
    window->native_kind = n_kind;
    window->native_display = n_disp;
    window->native_window = n_win;
    window->pixel_w = pw;
    window->pixel_h = ph;
    window->state = 1;
    pc_broadcast(&window->started);
    pm_unlock(&window->lock);

    int closing = 0;
    int needs_paint = 1;
    for (;;) {
        SDL_Event ev;
        if (!SDL_WaitEvent(&ev)) break;
        int quit_loop = 0;
        int has_motion = 0;
        float mot_x = 0.0f, mot_y = 0.0f, mot_dx = 0.0f, mot_dy = 0.0f;
        do {
            if (ev.type == window->evt_close) {
                quit_loop = 1;
                break;
            } else if (ev.type == window->evt_present || ev.type == SDL_EVENT_WINDOW_EXPOSED) {
                needs_paint = 1;
            } else if (ev.type == window->evt_relmouse) {
                pm_lock(&window->lock);
                int rel = window->want_relative;
                pm_unlock(&window->lock);
                SDL_SetWindowRelativeMouseMode(sdl_win, rel != 0);
            } else if (ev.type == SDL_EVENT_QUIT || ev.type == SDL_EVENT_WINDOW_CLOSE_REQUESTED) {
                if (!closing) {
                    closing = 1;
                    send_event(window, EVENT_CLOSE, 0, 0, 0, 0, 0);
                }
            } else if (ev.type == SDL_EVENT_WINDOW_RESIZED || ev.type == SDL_EVENT_WINDOW_PIXEL_SIZE_CHANGED) {
                int lw = 0, lh = 0, pw = 0, ph = 0;
                SDL_GetWindowSize(sdl_win, &lw, &lh);
                SDL_GetWindowSizeInPixels(sdl_win, &pw, &ph);
                pm_lock(&window->lock);
                window->pixel_w = pw;
                window->pixel_h = ph;
                pm_unlock(&window->lock);
                if (ev.type == SDL_EVENT_WINDOW_RESIZED) {
                    send_event(window, EVENT_RESIZED, lw, lh, 0, 0, 0);
                }
                needs_paint = 1;
            } else if (ev.type == SDL_EVENT_MOUSE_BUTTON_DOWN) {
                int btn = ev.button.button == SDL_BUTTON_LEFT ? 0 : ev.button.button == SDL_BUTTON_RIGHT ? 1 : 2;
                send_event(window, EVENT_CLICK, (int32_t)ev.button.x, (int32_t)ev.button.y, btn, 0, 0);
            } else if (ev.type == SDL_EVENT_MOUSE_BUTTON_UP) {
                int btn = ev.button.button == SDL_BUTTON_LEFT ? 0 : ev.button.button == SDL_BUTTON_RIGHT ? 1 : 2;
                send_event(window, EVENT_RELEASE, (int32_t)ev.button.x, (int32_t)ev.button.y, btn, 0, 0);
            } else if (ev.type == SDL_EVENT_MOUSE_MOTION) {
                has_motion = 1;
                mot_x = ev.motion.x;
                mot_y = ev.motion.y;
                mot_dx += ev.motion.xrel;
                mot_dy += ev.motion.yrel;
            } else if (ev.type == SDL_EVENT_MOUSE_WHEEL) {
                float mx = 0.0f, my = 0.0f;
                SDL_GetMouseState(&mx, &my);
                send_event(window, EVENT_WHEEL, (int32_t)mx, (int32_t)my, (int32_t)(ev.wheel.x * 100.0f), (int32_t)(ev.wheel.y * 100.0f), 0);
            } else if (ev.type == SDL_EVENT_KEY_DOWN) {
                int code = map_key(ev.key.key);
                if (code != 0) {
                    send_event(window, EVENT_KEY, code, 0, 0, 0, 0);
                    send_event(window, EVENT_KEY_DOWN, code, ev.key.repeat ? 1 : 0, 0, 0, 0);
                }
            } else if (ev.type == SDL_EVENT_KEY_UP) {
                int code = map_key(ev.key.key);
                if (code != 0) send_event(window, EVENT_KEY_UP, code, 0, 0, 0, 0);
            } else if (ev.type == SDL_EVENT_TEXT_INPUT) {
                emit_utf8(window, ev.text.text);
            }
        } while (SDL_PollEvent(&ev));

        if (has_motion && !quit_loop) {
            send_event(window, EVENT_MOUSE_MOVE, (int32_t)mot_x, (int32_t)mot_y, (int32_t)(mot_dx * 100.0f), (int32_t)(mot_dy * 100.0f), 0);
        }

        pm_lock(&window->lock);
        if (window->stop) quit_loop = 1;
        pm_unlock(&window->lock);
        if (quit_loop) break;

        if (needs_paint && !window->raw) {
            needs_paint = 0;
            SDL_SetRenderDrawColor(renderer, 255, 255, 255, 255);
            SDL_RenderClear(renderer);
            pm_lock(&window->lock);
            if (window->count > 0) paint(renderer, engine, window->commands, window->count, window->texts);
            pm_unlock(&window->lock);
            SDL_RenderPresent(renderer);
        }
    }

    clear_fonts();
    SDL_StopTextInput(sdl_win);
    if (engine) TTF_DestroyRendererTextEngine(engine);
    if (renderer) SDL_DestroyRenderer(renderer);
    SDL_DestroyWindow(sdl_win);
    if (!window->raw) TTF_Quit();
    SDL_Quit();
    return NULL;
}

static int64_t fail(uint8_t *error, int64_t error_length, const char *message) {
    int64_t length = (int64_t)strlen(message);
    if (length > error_length) length = error_length;
    memcpy(error, message, (size_t)length);
    return -length - 1;
}

static int64_t open_window(int64_t width, int64_t height, const char *title, MotePort *events, uint8_t *error, int64_t error_length, int raw) {
    pm_lock(&only);
    if (taken) {
        pm_unlock(&only);
        host.port_close(events);
        return fail(error, error_length, "a window is already open");
    }
    taken = 1;
    pm_unlock(&only);
    Window *window = calloc(1, sizeof(Window));
    window->width = (int)width;
    window->height = (int)height;
    window->title = strdup(title);
    window->events = events;
    window->raw = raw;
    pm_init(&window->lock);
    pc_init(&window->started);
    if (pt_create(&window->thread, run, window) != 0) {
        host.port_close(events);
        free(window->title);
        free(window);
        pm_lock(&only);
        taken = 0;
        pm_unlock(&only);
        return fail(error, error_length, "the window thread did not start");
    }
    pm_lock(&window->lock);
    while (window->state == 0) pc_wait(&window->started, &window->lock);
    int state = window->state;
    pm_unlock(&window->lock);
    if (state < 0) {
        pt_join(window->thread);
        host.port_close(events);
        free(window->title);
        free(window);
        pm_lock(&only);
        taken = 0;
        pm_unlock(&only);
        return fail(error, error_length, "the window could not be opened");
    }
    return (int64_t)(intptr_t)window;
}

// Opens the window and gives its events to the port; returns a handle, or `-length - 1` with a message in `error`.
EXPORT int64_t pane_open(int64_t width, int64_t height, const char *title, MotePort *events, uint8_t *error, int64_t error_length) {
    return open_window(width, height, title, events, error, error_length, 0);
}

// Opens a raw window without an SDL renderer (for external GPU surface rendering).
EXPORT int64_t pane_open_raw(int64_t width, int64_t height, const char *title, MotePort *events, uint8_t *error, int64_t error_length) {
    return open_window(width, height, title, events, error, error_length, 1);
}

// Writes `[kind, display, window, pixel_w, pixel_h]` into `out` and returns 0, or -1 if unavailable.
EXPORT int64_t pane_native_handle(int64_t handle, int64_t *out, int64_t out_len) {
    Window *window = (Window *)(intptr_t)handle;
    if (!window || window->headless || !out || out_len < 5) return -1;
    pm_lock(&window->lock);
    out[0] = window->native_kind;
    out[1] = window->native_display;
    out[2] = window->native_window;
    out[3] = window->pixel_w;
    out[4] = window->pixel_h;
    pm_unlock(&window->lock);
    return out[0] == 0 ? -1 : 0;
}

// Hands the window the draw list to paint from the next frame on.
EXPORT int64_t pane_present(int64_t handle, const int64_t *commands, int64_t commands_length, const uint8_t *texts, int64_t texts_length, int64_t count) {
    Window *window = (Window *)(intptr_t)handle;
    int64_t *copy = malloc((size_t)(commands_length > 0 ? commands_length : 1) * sizeof(int64_t));
    uint8_t *text_copy = malloc((size_t)(texts_length > 0 ? texts_length : 1));
    if (!copy || !text_copy) {
        free(copy);
        free(text_copy);
        return -1;
    }
    memcpy(copy, commands, (size_t)commands_length * sizeof(int64_t));
    memcpy(text_copy, texts, (size_t)texts_length);
    pm_lock(&window->lock);
    free(window->commands);
    free(window->texts);
    window->commands = copy;
    window->texts = text_copy;
    window->texts_length = texts_length;
    window->count = count;
    uint32_t evt = window->evt_present;
    pm_unlock(&window->lock);
    if (evt != 0) {
        SDL_Event wake;
        SDL_zero(wake);
        wake.type = evt;
        SDL_PushEvent(&wake);
    }
    return 0;
}

// Stops the thread of a window, closes it and gives the port back; a headless window only gives the port back.
EXPORT void pane_close(int64_t handle) {
    Window *window = (Window *)(intptr_t)handle;
    if (!window->headless) {
        pm_lock(&window->lock);
        window->stop = 1;
        uint32_t evt = window->evt_close;
        pm_unlock(&window->lock);
        if (evt != 0) {
            SDL_Event stop_ev;
            SDL_zero(stop_ev);
            stop_ev.type = evt;
            SDL_PushEvent(&stop_ev);
        }
        pt_join(window->thread);
        pm_lock(&only);
        taken = 0;
        pm_unlock(&only);
    }
    host.port_close(window->events);
    free(window->commands);
    free(window->texts);
    free(window->title);
    free(window);
}

// A window with no screen that holds the port; returns a handle.
EXPORT int64_t pane_headless(MotePort *events) {
    Window *window = calloc(1, sizeof(Window));
    window->headless = 1;
    window->events = events;
    return (int64_t)(intptr_t)window;
}

// Enables or disables relative mouse mode (cursor capture + raw deltas) on the SDL thread.
EXPORT int64_t pane_set_relative_mouse(int64_t handle, int64_t on) {
    Window *window = (Window *)(intptr_t)handle;
    if (!window || window->headless) return -1;
    pm_lock(&window->lock);
    window->want_relative = on ? 1 : 0;
    uint32_t evt = window->evt_relmouse;
    pm_unlock(&window->lock);
    if (evt != 0) {
        SDL_Event rel_ev;
        SDL_zero(rel_ev);
        rel_ev.type = evt;
        SDL_PushEvent(&rel_ev);
    }
    return 0;
}

// Pushes one message into the port of a window as if the user had caused it; returns the push status.
EXPORT int64_t pane_inject(int64_t handle, const uint8_t *bytes, int64_t length) {
    Window *window = (Window *)(intptr_t)handle;
    return host.port_push(window->events, bytes, length);
}

#ifndef _WIN32
typedef struct DialogWait {
    pane_mutex_t lock;
    pane_cond_t done;
    int finished;
    char *path;
} DialogWait;

static void SDLCALL dialog_cb(void *userdata, const char * const *filelist, int filter) {
    (void)filter;
    DialogWait *dw = (DialogWait *)userdata;
    pm_lock(&dw->lock);
    if (filelist && filelist[0]) dw->path = strdup(filelist[0]);
    dw->finished = 1;
    pc_broadcast(&dw->done);
    pm_unlock(&dw->lock);
}

static int64_t finish_dialog(DialogWait *dw, uint8_t *out, int64_t out_length) {
    pm_lock(&dw->lock);
    while (!dw->finished) pc_wait(&dw->done, &dw->lock);
    pm_unlock(&dw->lock);
    if (!dw->path) return 0;
    int64_t len = (int64_t)strlen(dw->path);
    int64_t copy = len < out_length ? len : out_length;
    if (out && copy > 0) memcpy(out, dw->path, (size_t)copy);
    free(dw->path);
    return len;
}

EXPORT int64_t pane_dialog_open(const char *title, const char *filter_ext, uint8_t *out, int64_t out_length) {
    (void)title;
    if (!SDL_WasInit(SDL_INIT_VIDEO)) SDL_Init(SDL_INIT_VIDEO);
    DialogWait dw = {0};
    pm_init(&dw.lock);
    pc_init(&dw.done);
    SDL_DialogFileFilter filter = {"Files", filter_ext};
    const SDL_DialogFileFilter *filters = (filter_ext && *filter_ext) ? &filter : NULL;
    int nfilters = filters ? 1 : 0;
    SDL_ShowOpenFileDialog(dialog_cb, &dw, NULL, filters, nfilters, NULL, false);
    return finish_dialog(&dw, out, out_length);
}

EXPORT int64_t pane_dialog_save(const char *title, const char *filter_ext, const char *default_name, uint8_t *out, int64_t out_length) {
    (void)title;
    if (!SDL_WasInit(SDL_INIT_VIDEO)) SDL_Init(SDL_INIT_VIDEO);
    DialogWait dw = {0};
    pm_init(&dw.lock);
    pc_init(&dw.done);
    SDL_DialogFileFilter filter = {"Files", filter_ext};
    const SDL_DialogFileFilter *filters = (filter_ext && *filter_ext) ? &filter : NULL;
    int nfilters = filters ? 1 : 0;
    const char *def = (default_name && *default_name) ? default_name : NULL;
    SDL_ShowSaveFileDialog(dialog_cb, &dw, NULL, filters, nfilters, def);
    return finish_dialog(&dw, out, out_length);
}
#endif
