// Synthetic relative mouse for the diskless guest only.
#include <fcntl.h>
#include <linux/uinput.h>
#include <stdio.h>
#include <unistd.h>

static int emit(int fd, unsigned short type, unsigned short code, int value) {
    struct input_event e = {.type = type, .code = code, .value = value};
    return write(fd, &e, sizeof(e)) == sizeof(e);
}

static int screenshot(void) {
    int fd = open("/dev/uinput", O_WRONLY | O_NONBLOCK);
    struct uinput_setup dev = {.id.bustype = BUS_VIRTUAL, .name = "LaterStep VM keyboard"};
    if (fd < 0 || ioctl(fd, UI_SET_EVBIT, EV_KEY)) return 1;
    for (int k = KEY_ESC; k <= KEY_SYSRQ; k++)
        if (ioctl(fd, UI_SET_KEYBIT, k)) return 1;
    if (ioctl(fd, UI_DEV_SETUP, &dev) || ioctl(fd, UI_DEV_CREATE)) return 1;
    sleep(1);
    for (int pressed = 1; pressed >= 0; pressed--) {
        if (!emit(fd, EV_KEY, KEY_SYSRQ, pressed)
            || !emit(fd, EV_SYN, SYN_REPORT, 0)) return 2;
        usleep(100000);
    }
    return ioctl(fd, UI_DEV_DESTROY) < 0;
}

int main(int argc, char **argv) {
    if (argc == 2) return screenshot();
    int fd = open("/dev/uinput", O_WRONLY | O_NONBLOCK);
    struct uinput_setup dev = {.id.bustype = BUS_VIRTUAL, .name = "LaterStep VM mouse"};
    if (fd < 0 || ioctl(fd, UI_SET_EVBIT, EV_REL) || ioctl(fd, UI_SET_RELBIT, REL_X)
        || ioctl(fd, UI_SET_RELBIT, REL_WHEEL)
        || ioctl(fd, UI_SET_RELBIT, REL_Y) || ioctl(fd, UI_SET_EVBIT, EV_KEY)
        || ioctl(fd, UI_SET_KEYBIT, BTN_LEFT) || ioctl(fd, UI_SET_KEYBIT, BTN_RIGHT)
        || ioctl(fd, UI_DEV_SETUP, &dev) || ioctl(fd, UI_DEV_CREATE)) {
        perror("VM mouse setup");
        return 1;
    }
    sleep(1);
    if (!emit(fd, EV_REL, REL_WHEEL, 1) || !emit(fd, EV_SYN, SYN_REPORT, 0)) return 4;
    for (int i = 0; i < 100; i++) {
        if (!emit(fd, EV_REL, REL_X, i % 20 < 10 ? 4 : -4)
            || !emit(fd, EV_SYN, SYN_REPORT, 0)) return 2;
        usleep(10000);
    }
    usleep(200000);
    for (int pressed = 1; pressed >= 0; pressed--) {
        if (!emit(fd, EV_KEY, BTN_RIGHT, pressed)
            || !emit(fd, EV_SYN, SYN_REPORT, 0)) return 3;
        usleep(200000);
    }
    return ioctl(fd, UI_DEV_DESTROY) < 0;
}
