// Wayland client for the isolated KMS test. Keep a mapped window across unplug.
#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>
#include <wayland-client.h>
#include "xdg-shell.h"
#include "idle-inhibit-unstable-v1.h"
static struct zwp_idle_inhibit_manager_v1 *idle;
static int mapped;
#include "fractional-scale-v1.h"

static struct wl_seat *seat;
static struct wl_data_device_manager *devices;
static struct wl_data_offer *png;
static void format(void *data, struct wl_data_offer *offer, const char *mime) {
    if (!strcmp(mime, "image/png")) png = offer;
}
static void offered(void *data, struct wl_data_device *device, struct wl_data_offer *offer) {
    static const struct wl_data_offer_listener listener = { .offer = format };
    wl_data_offer_add_listener(offer, &listener, NULL);
}
static void selection(void *data, struct wl_data_device *device, struct wl_data_offer *offer) {
    if (!offer || offer != png) return;
    int fds[2];
    if (pipe(fds)) exit(4);
    wl_data_offer_receive(offer, "image/png", fds[1]);
    close(fds[1]);
    wl_display_flush(data);
    FILE *out = fopen("/run/pasted.png", "wb");
    if (!out) exit(5);
    char buf[8192];
    ssize_t n;
    while ((n = read(fds[0], buf, sizeof(buf))) > 0)
        if (fwrite(buf, 1, n, out) != (size_t)n) exit(6);
    exit(n < 0 || fclose(out));
}
static struct wl_compositor *compositor;
static struct wl_shm *shm;
static struct xdg_wm_base *shell;
static struct wp_fractional_scale_manager_v1 *manager;
static struct wl_surface *surface;
static struct wl_buffer *buffer;
static void added(void *data, struct wl_registry *registry, uint32_t id,
                  const char *name, uint32_t version) {
#define BIND(type, var) if (!strcmp(name, #type)) var = wl_registry_bind(registry, id, &type##_interface, 1)
    BIND(wl_compositor, compositor);
    BIND(zwp_idle_inhibit_manager_v1, idle);
    BIND(wl_seat, seat);
    BIND(wl_data_device_manager, devices);
    BIND(wl_shm, shm);
    BIND(xdg_wm_base, shell);
    BIND(wp_fractional_scale_manager_v1, manager);
#undef BIND
    if (!strcmp(name, "wl_output")) printf("output added %u\n", id);
}
static void removed(void *data, struct wl_registry *registry, uint32_t id) {
    printf("global removed %u\n", id);
}
static void preferred(void *data, struct wp_fractional_scale_v1 *obj, uint32_t scale) {
    printf("client scale %u/120\n", scale);
}
static void configure(void *data, struct xdg_surface *xdg, uint32_t serial) {
    xdg_surface_ack_configure(xdg, serial);
    if (buffer) {
        wl_surface_attach(surface, buffer, 0, 0);
        wl_surface_damage(surface, 0, 0, 240, 160);
        buffer = NULL;
    }
    wl_surface_commit(surface);
    mapped = 1;
}
static void ping(void *data, struct xdg_wm_base *wm, uint32_t serial) {
    xdg_wm_base_pong(wm, serial);
}
int main(int argc, char **argv) {
    setbuf(stdout, NULL);
    struct wl_display *display = wl_display_connect(NULL);
    if (!display) return 1;
    struct wl_registry *registry = wl_display_get_registry(display);
    const struct wl_registry_listener globals = { added, removed };
    wl_registry_add_listener(registry, &globals, NULL);
    wl_display_roundtrip(display);
    if (!compositor || !shell || !manager || !shm) return 2;
    if (argc == 2 && !strcmp(argv[1], "paste")) {
        if (!seat || !devices) return 7;
        static const struct wl_data_device_listener events = {
            .data_offer = offered, .selection = selection
        };
        struct wl_data_device *dev = wl_data_device_manager_get_data_device(devices, seat);
        wl_data_device_add_listener(dev, &events, display);
    }
    const int size = 240 * 160 * 4;
    int fd = memfd_create("probe", MFD_CLOEXEC);
    if (fd < 0 || ftruncate(fd, size)) return 3;
    struct wl_shm_pool *pool = wl_shm_create_pool(shm, fd, size);
    buffer = wl_shm_pool_create_buffer(pool, 0, 240, 160, 240*4, WL_SHM_FORMAT_XRGB8888);
    close(fd);
    surface = wl_compositor_create_surface(compositor);
    const struct xdg_wm_base_listener wm = { ping };
    xdg_wm_base_add_listener(shell, &wm, NULL);
    struct xdg_surface *xdg = xdg_wm_base_get_xdg_surface(shell, surface);
    const struct xdg_surface_listener listener = { configure };
    xdg_surface_add_listener(xdg, &listener, NULL);
    xdg_toplevel_set_title(xdg_surface_get_toplevel(xdg), "Output probe");
    struct wp_fractional_scale_v1 *fractional =
        wp_fractional_scale_manager_v1_get_fractional_scale(manager, surface);
    const struct wp_fractional_scale_v1_listener scales = { preferred };
    wp_fractional_scale_v1_add_listener(fractional, &scales, NULL);
    wl_surface_commit(surface);
    if (argc == 2 && !strcmp(argv[1], "inhibit")) {
        if (!idle) return 8;
        while (!mapped) if (wl_display_dispatch(display) < 0) return 9;
        struct zwp_idle_inhibitor_v1 *guard =
            zwp_idle_inhibit_manager_v1_create_inhibitor(idle, surface);
        if (wl_display_roundtrip(display) < 0) return 10;
        puts("inhibitor-held");
        // Longer than the smoke build's three-second blanking deadline.
        for (int n = 0; n < 5; n++) {
            sleep(1);
            if (wl_display_roundtrip(display) < 0) return 11;
        }
        zwp_idle_inhibitor_v1_destroy(guard);
        return wl_display_roundtrip(display) < 0;
    }
    while (wl_display_dispatch(display) >= 0) {}
    return 0;
}
