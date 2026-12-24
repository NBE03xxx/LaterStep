// Synthetic lock client for the diskless guest only. No credentials or key logging.
#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>
#include <wayland-client.h>
#include "ext-session-lock-v1.h"

static struct ext_session_lock_manager_v1 *manager;
static struct ext_session_lock_v1 *lock;
static struct wl_seat *seat;
static struct wl_compositor *compositor;
static struct wl_shm *shm;
static int locked, rate = -1;
static struct head {
    uint32_t id;
    struct wl_output *output;
    struct wl_surface *surface;
    struct ext_session_lock_surface_v1 *role;
} heads[2];

static void configured(void *data, struct ext_session_lock_surface_v1 *role,
                       uint32_t serial, uint32_t w, uint32_t h) {
    struct head *head = data;
    int index = head - heads;
    if (!w || !h || w > 4096 || h > 4096) exit(8);
    int size = w * h * 4;
    int fd = memfd_create("lock-test", MFD_CLOEXEC);
    if (fd < 0 || ftruncate(fd, size)) exit(9);
    uint32_t *pixels = mmap(NULL, size, PROT_WRITE, MAP_SHARED, fd, 0);
    if (pixels == MAP_FAILED) exit(10);
    for (unsigned i = 0; i < w * h; i++)
        pixels[i] = index ? 0xff267254 : 0xff704060;
    munmap(pixels, size);
    struct wl_shm_pool *pool = wl_shm_create_pool(shm, fd, size);
    close(fd);
    struct wl_buffer *b = wl_shm_pool_create_buffer(pool, 0, w, h, w * 4, WL_SHM_FORMAT_XRGB8888);
    wl_shm_pool_destroy(pool);
    ext_session_lock_surface_v1_ack_configure(role, serial);
    wl_surface_attach(head->surface, b, 0, 0);
    wl_surface_damage(head->surface, 0, 0, w, h);
    wl_surface_commit(head->surface);
    wl_buffer_destroy(b);
    printf("lock-output=%d logical=%ux%u\n", index + 1, w, h);
}
static const struct ext_session_lock_surface_v1_listener configure = { configured };

static void attach(struct head *head) {
    head->surface = wl_compositor_create_surface(compositor);
    head->role = ext_session_lock_v1_get_lock_surface(lock, head->surface, head->output);
    ext_session_lock_surface_v1_add_listener(head->role, &configure, head);
}

static void global(void *d, struct wl_registry *reg, uint32_t id, const char *iface, uint32_t v) {
#define BIND(type, name) if (!strcmp(iface, #type)) name = wl_registry_bind(reg, id, &type##_interface, 1)
    BIND(wl_compositor, compositor);
    BIND(wl_shm, shm);
    BIND(ext_session_lock_manager_v1, manager);
#undef BIND
    if (!strcmp(iface, "wl_seat") && v >= 4)
        seat = wl_registry_bind(reg, id, &wl_seat_interface, 4);
    if (!strcmp(iface, "wl_output")) {
        for (int i = 0; i < 2; i++) {
            if (heads[i].output) continue;
            heads[i].id = id;
            heads[i].output = wl_registry_bind(reg, id, &wl_output_interface, 1);
            if (lock) attach(&heads[i]);
            return;
        }
        exit(11);
    }
}

static void removed(void *d, struct wl_registry *r, uint32_t id) {
    for (int i = 0; i < 2; i++) {
        struct head *h = &heads[i];
        if (h->id != id) continue;
        if (h->role) ext_session_lock_surface_v1_destroy(h->role);
        if (h->surface) wl_surface_destroy(h->surface);
        wl_output_destroy(h->output);
        *h = (struct head){0};
    }
}

static void keymap(void *d, struct wl_keyboard *k, uint32_t format, int fd, uint32_t size) { close(fd); }
static void repeat(void *d, struct wl_keyboard *k, int32_t value, int32_t delay) { rate = value; }
static void enter(void *d, struct wl_keyboard *k, uint32_t s, struct wl_surface *surf, struct wl_array *keys) {
    for (int i = 0; i < 2; i++)
        if (heads[i].surface == surf) printf("lock-focus=%d\n", i + 1);
}
static void leave(void *d, struct wl_keyboard *k, uint32_t s, struct wl_surface *surf) {}
static void key(void *d, struct wl_keyboard *k, uint32_t serial, uint32_t time,
                uint32_t code, uint32_t state) {}
static void mods(void *d, struct wl_keyboard *k, uint32_t s, uint32_t dep, uint32_t lat,
                 uint32_t locked_mods, uint32_t group) {}
static const struct wl_keyboard_listener keys = {
    .key = key, .keymap = keymap, .repeat_info = repeat, .enter = enter, .leave = leave, .modifiers = mods
};
static const struct wl_registry_listener registry = { global, removed };
static void confirmed(void *d, struct ext_session_lock_v1 *l) { locked = 1; }
static void finished(void *d, struct ext_session_lock_v1 *l) { locked = -1; }
static const struct ext_session_lock_v1_listener listener = { confirmed, finished };

int main(int argc, char **argv) {
    setbuf(stdout, NULL);
    struct wl_display *display = wl_display_connect(NULL);
    if (!display) return 1;
    wl_registry_add_listener(wl_display_get_registry(display), &registry, NULL);
    if (wl_display_roundtrip(display) < 0) return 2;
    if (argc == 1) return manager ? 5 : 0;
    if (!manager || !seat || !compositor || !shm || !heads[0].output) return 3;
    wl_keyboard_add_listener(wl_seat_get_keyboard(seat), &keys, NULL);
    if (wl_display_roundtrip(display) < 0 || rate != 0) return 6;
    lock = ext_session_lock_manager_v1_lock(manager);
    ext_session_lock_v1_add_listener(lock, &listener, NULL);
    while (!locked && wl_display_dispatch(display) >= 0) {}
    if (locked != 1) return 4;
    for (int i = 0; i < 2; i++) if (heads[i].output) attach(&heads[i]);
    if (wl_display_roundtrip(display) < 0 || wl_display_roundtrip(display) < 0) return 12;
    FILE *ready = fopen("/run/test-lock-ready", "w");
    if (!ready) return 13;
    fclose(ready);
    while (access("/run/test-lock-release", F_OK)) {
        usleep(100000);
        if (wl_display_roundtrip(display) < 0) return 14;
    }
    ext_session_lock_v1_unlock_and_destroy(lock);
    if (wl_display_roundtrip(display) < 0 || rate != 25) return 7;
    static const char restored[] = "repeat-restored\n";
    if (write(STDOUT_FILENO, restored, sizeof restored - 1) < 0) return 15;
    return 0;
}
