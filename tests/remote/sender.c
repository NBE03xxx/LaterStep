// Fixed synthetic input only. The harness owns the isolated Wayland session.
#include <libei.h>
#include <linux/input-event-codes.h>
#include <assert.h>
#include <unistd.h>
static struct ei *ctx;
static struct ei_device *keyboard, *relative, *absolute, *button, *scroll;

static int dispatch(void) {
    ei_dispatch(ctx);
    struct ei_event *event;
    int alive=1;
    while ((event=ei_get_event(ctx))) {
        if (ei_event_get_type(event)==EI_EVENT_SEAT_ADDED)
            ei_seat_bind_capabilities(ei_event_get_seat(event),EI_DEVICE_CAP_KEYBOARD,
                EI_DEVICE_CAP_POINTER,EI_DEVICE_CAP_POINTER_ABSOLUTE,EI_DEVICE_CAP_BUTTON,EI_DEVICE_CAP_SCROLL,NULL);
        if (ei_event_get_type(event)==EI_EVENT_DEVICE_RESUMED) {
            struct ei_device *d=ei_event_get_device(event);
            ei_device_start_emulating(d,1);
            if (ei_device_has_capability(d,EI_DEVICE_CAP_KEYBOARD)) keyboard=ei_device_ref(d);
            if (ei_device_has_capability(d,EI_DEVICE_CAP_POINTER)) relative=ei_device_ref(d);
            if (ei_device_has_capability(d,EI_DEVICE_CAP_POINTER_ABSOLUTE)) absolute=ei_device_ref(d);
            if (ei_device_has_capability(d,EI_DEVICE_CAP_BUTTON)) button=ei_device_ref(d);
            if (ei_device_has_capability(d,EI_DEVICE_CAP_SCROLL)) scroll=ei_device_ref(d);
        }
        if (ei_event_get_type(event)==EI_EVENT_DISCONNECT) alive=0;
        ei_event_unref(event);
    }
    return alive;
}

void connect_input(int fd) {
    ctx=ei_new_sender(NULL);
    assert(ctx && ei_setup_backend_fd(ctx,fd)==0);
    for(int i=0;i<500 && !(keyboard && relative && absolute && button && scroll);++i) {
        assert(dispatch());
        usleep(10000);
    }
    assert(keyboard && relative && absolute && button && scroll);
}
void demo(int x,int y) {
    ei_device_pointer_motion_absolute(absolute,x,y);
    ei_device_frame(absolute,ei_now(ctx));
    ei_device_pointer_motion(relative,10,-8);
    ei_device_frame(relative,ei_now(ctx));
    ei_device_button_button(button,BTN_LEFT,true);
    ei_device_button_button(button,BTN_LEFT,false);
    ei_device_frame(button,ei_now(ctx));
    ei_device_scroll_discrete(scroll,0,120);
    ei_device_frame(scroll,ei_now(ctx));
    const int keys[]={KEY_A,KEY_GRAVE,KEY_HENKAN,KEY_MUHENKAN,KEY_KATAKANAHIRAGANA};
    for(unsigned i=0;i<sizeof(keys)/sizeof(*keys);i++){
        ei_device_keyboard_key(keyboard,keys[i],true);
        ei_device_keyboard_key(keyboard,keys[i],false);
        ei_device_frame(keyboard,ei_now(ctx));
    }
    ei_dispatch(ctx);
}
void hold(void) {
    ei_device_keyboard_key(keyboard,KEY_LEFTSHIFT,true);
    ei_device_frame(keyboard,ei_now(ctx));
    ei_device_button_button(button,BTN_LEFT,true);
    ei_device_frame(button,ei_now(ctx));
    ei_dispatch(ctx);
}
void finish_input(int drop) {
    if (drop) ei_disconnect(ctx);
    int alive=1;
    for(int i=0;i<500 && alive;i++){alive=dispatch();usleep(10000);}
    assert(!alive);
    keyboard=ei_device_unref(keyboard);
    relative=ei_device_unref(relative);
    absolute=ei_device_unref(absolute);
    button=ei_device_unref(button);
    scroll=ei_device_unref(scroll);
    ctx=ei_unref(ctx);
}
void kana_step(unsigned index) {
    const int keys[]={KEY_MUHENKAN,KEY_HENKAN,KEY_N,KEY_I,KEY_H,KEY_O,KEY_N,KEY_G,KEY_O,KEY_SPACE,KEY_ENTER};
    assert(index<sizeof(keys)/sizeof(*keys));
    ei_device_keyboard_key(keyboard,keys[index],true);
    ei_device_keyboard_key(keyboard,keys[index],false);
    ei_device_frame(keyboard,ei_now(ctx));
    ei_dispatch(ctx);
}
