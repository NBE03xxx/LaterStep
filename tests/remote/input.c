// Isolated libei loopback. No Smithay seat, host input or network access.
#include <libei.h>
#include <libeis.h>
#include <linux/input-event-codes.h>
#include <assert.h>
#include <unistd.h>

static const uint32_t codes[] = {KEY_GRAVE, KEY_ZENKAKUHANKAKU, KEY_HENKAN,
                                 KEY_MUHENKAN, KEY_KATAKANAHIRAGANA};
enum { NKEYS = sizeof(codes) / sizeof(codes[0]) };
static struct eis *server;
static struct eis_client *peer;
static struct ei *sender;

int start_probe(void) {
    server = eis_new(NULL);
    assert(server && eis_setup_backend_fd(server) == 0);
    return eis_backend_fd_add_client(server);
}

void run_probe(int fd) {
    sender = ei_new_sender(NULL);
    assert(sender && ei_setup_backend_fd(sender, fd) == 0);
    int motion = 0, keys = 0, frames = 0;
    for (int i = 0; i < 2000 && frames < 2; i++) {
        eis_dispatch(server);
        struct eis_event *e;
        while ((e = eis_get_event(server))) {
            switch (eis_event_get_type(e)) {
            case EIS_EVENT_CLIENT_CONNECT: {
                struct eis_client *c = eis_event_get_client(e);
                assert(eis_client_is_sender(c));
                peer = eis_client_ref(c);
                eis_client_connect(c);
                struct eis_seat *s = eis_client_new_seat(c, "private");
                eis_seat_configure_capability(s, EIS_DEVICE_CAP_POINTER);
                eis_seat_configure_capability(s, EIS_DEVICE_CAP_KEYBOARD);
                eis_seat_add(s);
                eis_seat_unref(s);
                break;
            }
            case EIS_EVENT_SEAT_BIND: {
                const enum eis_device_capability caps[] = {EIS_DEVICE_CAP_POINTER, EIS_DEVICE_CAP_KEYBOARD};
                for (int j = 0; j < 2; j++) {
                    assert(eis_event_seat_has_capability(e, caps[j]));
                    struct eis_device *d = eis_seat_new_device(eis_event_get_seat(e));
                    eis_device_configure_type(d, EIS_DEVICE_TYPE_VIRTUAL);
                    eis_device_configure_name(d, j ? "keyboard" : "pointer");
                    eis_device_configure_capability(d, caps[j]);
                    eis_device_add(d);
                    eis_device_resume(d);
                    eis_device_unref(d);
                }
                break;
            }
            case EIS_EVENT_POINTER_MOTION:
                assert(eis_event_pointer_get_dx(e) == 3 && eis_event_pointer_get_dy(e) == -2);
                motion++;
                break;
            case EIS_EVENT_KEYBOARD_KEY:
                assert(keys < 2 * NKEYS && eis_event_keyboard_get_key(e) == codes[keys / 2]);
                assert(eis_event_keyboard_get_key_is_press(e) == (keys % 2 == 0));
                keys++;
                break;
            case EIS_EVENT_FRAME:
                frames++;
                break;
            default: break;
            }
            eis_event_unref(e);
        }
        ei_dispatch(sender);
        struct ei_event *event;
        while ((event = ei_get_event(sender))) {
            if (ei_event_get_type(event) == EI_EVENT_SEAT_ADDED)
                ei_seat_bind_capabilities(ei_event_get_seat(event), EI_DEVICE_CAP_POINTER,
                                          EI_DEVICE_CAP_KEYBOARD, NULL);
            if (ei_event_get_type(event) == EI_EVENT_DEVICE_RESUMED) {
                struct ei_device *d = ei_event_get_device(event);
                ei_device_start_emulating(d, 1);
                if (ei_device_has_capability(d, EI_DEVICE_CAP_POINTER))
                    ei_device_pointer_motion(d, 3, -2);
                else {
                    for (int j = 0; j < NKEYS; j++) {
                        ei_device_keyboard_key(d, codes[j], true);
                        ei_device_keyboard_key(d, codes[j], false);
                    }
                }
                ei_device_frame(d, ei_now(sender));
                ei_device_stop_emulating(d);
            }
            ei_event_unref(event);
        }
        usleep(1000);
    }
    assert(motion == 1 && keys == 2 * NKEYS && frames == 2);
    eis_dispatch(server);
    ei_dispatch(sender);
}

// Called only after the private portal forwards Session.Close.
void stop_probe(void) {
    assert(peer);
    eis_client_disconnect(peer);
    eis_client_unref(peer);
    eis_dispatch(server);
    eis_unref(server);
    server = NULL;
    peer = NULL;
    int disconnected = 0;
    for (int i = 0; i < 500 && !disconnected; i++) {
        ei_dispatch(sender);
        struct ei_event *event;
        while ((event = ei_get_event(sender))) {
            if (ei_event_get_type(event) == EI_EVENT_DISCONNECT)
                disconnected = 1;
            ei_event_unref(event);
        }
        usleep(1000);
    }
    assert(disconnected);
    ei_unref(sender);
    sender = NULL;
}
