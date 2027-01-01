// One private FD per grant. Called only from the compositor thread.
#include <libeis.h>
#include <stdlib.h>
#include <unistd.h>

struct bridge {
    struct eis *ctx;
    unsigned devices;
    int width, height;
    bool bound;
};

struct sample {
    int kind;
    unsigned code;
    double x, y;
};

void ls_eis_close(struct bridge *b) {
    eis_unref(b->ctx);
    free(b);
}

struct bridge *ls_eis_open(unsigned devices, int w, int h, int *fd) {
    struct bridge *b = calloc(1, sizeof(*b));
    if (!b) return NULL;
    b->ctx = eis_new(NULL);
    if (!b->ctx) { free(b); return NULL; }
    if (eis_setup_backend_fd(b->ctx) || (*fd = eis_backend_fd_add_client(b->ctx)) < 0) {
        ls_eis_close(b);
        return NULL;
    }
    b->devices = devices;
    b->width = w;
    b->height = h;
    return b;
}

static const enum eis_device_capability caps[] = {
    EIS_DEVICE_CAP_KEYBOARD, EIS_DEVICE_CAP_POINTER, EIS_DEVICE_CAP_POINTER_ABSOLUTE,
    EIS_DEVICE_CAP_BUTTON, EIS_DEVICE_CAP_SCROLL
};

static int handle(struct bridge *b, struct eis_event *e, struct sample *out) {
    switch (eis_event_get_type(e)) {
    case EIS_EVENT_CLIENT_CONNECT: {
        struct eis_client *c = eis_event_get_client(e);
        if (!eis_client_is_sender(c)) return -1;
        eis_client_connect(c);
        struct eis_seat *seat = eis_client_new_seat(c, "LaterStep");
        if (!seat) return -1;
        for (unsigned i=0; i<sizeof(caps)/sizeof(*caps); ++i)
            if (b->devices & (i ? 2 : 1)) eis_seat_configure_capability(seat, caps[i]);
        eis_seat_add(seat);
        eis_seat_unref(seat);
        break;
    }
    case EIS_EVENT_SEAT_BIND:
        if (b->bound) return -1;
        b->bound = true;
        for (unsigned i=0; i<sizeof(caps)/sizeof(*caps); ++i) {
            if (!(b->devices & (i ? 2 : 1)) || !eis_event_seat_has_capability(e, caps[i])) continue;
            struct eis_device *d = eis_seat_new_device(eis_event_get_seat(e));
            if (!d) return -1;
            eis_device_configure_type(d, EIS_DEVICE_TYPE_VIRTUAL);
            eis_device_configure_name(d, i ? "LaterStep pointer" : "LaterStep keyboard");
            eis_device_configure_capability(d, caps[i]);
            if (caps[i] == EIS_DEVICE_CAP_POINTER_ABSOLUTE) {
                struct eis_region *r = eis_device_new_region(d);
                if (!r) { eis_device_unref(d); return -1; }
                eis_region_set_size(r, b->width, b->height);
                eis_region_set_offset(r, 0, 0);
                eis_region_set_mapping_id(r, "laterstep-output");
                eis_region_add(r);
                eis_region_unref(r);
            }
            eis_device_add(d);
            eis_device_resume(d);
            eis_device_unref(d);
        }
        break;
    case EIS_EVENT_CLIENT_DISCONNECT:
    case EIS_EVENT_DEVICE_CLOSED:
        return -1;
    case EIS_EVENT_POINTER_MOTION:
        *out = (struct sample){1,0,eis_event_pointer_get_dx(e),eis_event_pointer_get_dy(e)};
        break;
    case EIS_EVENT_POINTER_MOTION_ABSOLUTE:
        *out = (struct sample){2,0,eis_event_pointer_get_absolute_x(e),eis_event_pointer_get_absolute_y(e)};
        break;
    case EIS_EVENT_BUTTON_BUTTON:
        *out = (struct sample){3,eis_event_button_get_button(e),eis_event_button_get_is_press(e),0};
        break;
    case EIS_EVENT_KEYBOARD_KEY:
        *out = (struct sample){4,eis_event_keyboard_get_key(e),eis_event_keyboard_get_key_is_press(e),0};
        break;
    case EIS_EVENT_SCROLL_DELTA:
        *out = (struct sample){5,0,eis_event_scroll_get_dx(e),eis_event_scroll_get_dy(e)};
        break;
    case EIS_EVENT_SCROLL_DISCRETE:
        *out = (struct sample){6,0,eis_event_scroll_get_discrete_dx(e),eis_event_scroll_get_discrete_dy(e)};
        break;
    default: break;
    }
    return 1;
}

// Drain a bounded number of events per iteration. No callbacks into Rust.
int ls_eis_read(struct bridge *b, struct sample *out, int limit) {
    eis_dispatch(b->ctx);
    int n=0;
    for (int i=0; i<limit; ++i) {
        struct eis_event *e = eis_get_event(b->ctx);
        if (!e) break;
        int result = handle(b,e,&out[n]);
        eis_event_unref(e);
        if (result < 0) return -1;
        if (out[n].kind) n++;
    }
    return n;
}

// One datagram on the inherited, unnamed socket. Only send descriptors after
// local approval. A view-only connection receives just the video pipe.
#include <sys/socket.h>
#include <string.h>
int ls_send_grant(int socket_fd, int video, int input, int width, int height) {
    int fds[2] = {video, input};
    unsigned dims[2] = {width, height};
    size_t bytes = input < 0 ? sizeof(int) : sizeof(fds);
    union { struct cmsghdr align; char data[CMSG_SPACE(sizeof(fds))]; } buf = {0};
    struct iovec io = {dims, sizeof(dims)};
    struct msghdr msg = {.msg_iov=&io, .msg_iovlen=1, .msg_control=buf.data,
                         .msg_controllen=CMSG_SPACE(bytes)};
    struct cmsghdr *c = CMSG_FIRSTHDR(&msg);
    c->cmsg_level=SOL_SOCKET;
    c->cmsg_type=SCM_RIGHTS;
    c->cmsg_len=CMSG_LEN(bytes);
    memcpy(CMSG_DATA(c), fds, bytes);
    return sendmsg(socket_fd, &msg, MSG_DONTWAIT|MSG_NOSIGNAL)==sizeof(dims);
}
