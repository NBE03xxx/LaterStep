// Only for the diskless VKMS guest. Compare synthetic colours in place, save no images.
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>
#include <xf86drm.h>
#include <xf86drmMode.h>

// The caption is white text composited over a known opaque probe colour.
// Admit only that blend, only within the scaled caption bounds. Keep hashing
// the whole frame so that S3 and hotplug must preserve the exact glyphs.
static int caption_pixel(uint32_t pixel, uint32_t base) {
    int r = (pixel >> 16) & 255, g = (pixel >> 8) & 255, b = pixel & 255;
    int br = (base >> 16) & 255, bg = (base >> 8) & 255, bb = base & 255;
    return r >= br && g >= bg && b >= bb &&
        abs((g-bg)*(255-br) - (r-br)*(255-bg)) <= 3*255 &&
        abs((b-bb)*(255-br) - (r-br)*(255-bb)) <= 3*255;
}

static int check(int fd, drmModeConnector *con, const char *stage, int locked) {
    drmModeEncoder *enc = drmModeGetEncoder(fd, con->encoder_id);
    if (!enc) return 0;
    drmModeCrtc *crtc = drmModeGetCrtc(fd, enc->crtc_id);
    drmModeFreeEncoder(enc);
    if (!crtc || !crtc->mode_valid) return 0;
    drmModeFB *fb = drmModeGetFB(fd, crtc->buffer_id);
    drmModeFreeCrtc(crtc);
    if (!fb || !fb->handle || fb->bpp != 32 || fb->width != 1024 || fb->height != 768) return 0;
    struct drm_mode_map_dumb map = { .handle = fb->handle };
    if (drmIoctl(fd, DRM_IOCTL_MODE_MAP_DUMB, &map)) return 0;
    size_t size = fb->pitch * fb->height;
    unsigned char *data = mmap(NULL, size, PROT_READ, MAP_SHARED, fd, map.offset);
    if (data == MAP_FAILED) return 0;
    uint32_t colour = con->connector_type_id == 1 ? 0x704060 : 0x267254;
    int different = 0, inner = 0, caption = 0;
    int scale100 = con->connector_type_id == 1 ? 125 : 150;
    uint32_t hash = 2166136261u;
    unsigned left = fb->width, top = fb->height, right = 0, bottom = 0;
    for (unsigned y = 0; y < fb->height; y++) {
        uint32_t *row = (void *)(data + y * fb->pitch);
        for (unsigned x = 0; x < fb->width; x++) {
            hash = (hash ^ (row[x] & 0xffffff)) * 16777619u;
            if ((row[x] & 0xffffff) == colour) continue;
            different++;
            if (x && y && x + 1 < fb->width && y + 1 < fb->height) {
                int dx = abs((int)x - (int)fb->width / 2);
                int dy = (int)y - (int)fb->height / 2;
                if (locked && dx <= 210 * scale100 / 100 + 2 &&
                    dy >= 80 * scale100 / 100 - 2 && dy <= 110 * scale100 / 100 + 2 &&
                    caption_pixel(row[x], colour)) {
                    caption++;
                    continue;
                }
                inner++;
                if (x < left) left = x;
                if (x > right) right = x;
                if (y < top) top = y;
                if (y > bottom) bottom = y;
            }
        }
    }
    munmap(data, size);
    drmCloseBufferHandle(fd, fb->handle);
    drmModeFreeFB(fb);
    printf("scanout=%s Virtual-%u different=%d inner=%d hash=%08x\n",
           stage, con->connector_type_id, different, inner, hash);
    // Bilinear scaling blends the outermost row/column with the cleared background.
    // A software cursor may overlay the lock colour.
    if (!locked) return different > 700000;
    return caption > 100 && (!inner || (right - left < 48 && bottom - top < 48));
}

int main(int argc, char **argv) {
    if (argc != 3 || access("/vkms.ko", F_OK)) return 1;
    int fd = open("/dev/dri/card0", O_RDWR | O_CLOEXEC);
    if (fd < 0) return 2;
    drmVersion *driver = drmGetVersion(fd);
    if (!driver || strcmp(driver->name, "vkms")) return 3;
    drmModeRes *res = drmModeGetResources(fd);
    if (!res) return 4;
    const char *suffix = strrchr(argv[1], '-');
    int locked = strcmp(suffix ? suffix + 1 : argv[1], "unlocked") != 0;
    int mask = 0;
    for (int i = 0; i < res->count_connectors; i++) {
        drmModeConnector *con = drmModeGetConnector(fd, res->connectors[i]);
        if (!con) return 5;
        if (con->connection == DRM_MODE_CONNECTED) {
            if (con->connector_type_id < 1 || con->connector_type_id > 2 ||
                !check(fd, con, argv[1], locked)) return 6;
            mask |= 1 << (con->connector_type_id - 1);
        }
        drmModeFreeConnector(con);
    }
    return mask != atoi(argv[2]);
}
