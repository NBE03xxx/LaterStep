// Two parallel contacts on a virtual 100 x 60 mm pad in the diskless VM.
#include <linux/uinput.h>
#include <fcntl.h>
#include <unistd.h>
#include <stdio.h>
#include <stdlib.h>

static int fd;
static void send_event(int type, int code, int value) {
    struct input_event e = {.type=type, .code=code, .value=value};
    if (write(fd, &e, sizeof e) != sizeof e) exit(2);
}

static void axis(int code, int maximum, int resolution) {
    struct uinput_abs_setup a = {.code=code, .absinfo={.maximum=maximum, .resolution=resolution}};
    if (ioctl(fd, UI_SET_ABSBIT, code) || ioctl(fd, UI_ABS_SETUP, &a)) exit(3);
}

int main(void) {
    fd = open("/dev/uinput", O_WRONLY | O_NONBLOCK);
    struct uinput_setup dev={.id.bustype=BUS_I8042,.name="LaterStep virtual touchpad"};
    if (fd < 0 || ioctl(fd,UI_SET_EVBIT,EV_ABS) || ioctl(fd,UI_SET_EVBIT,EV_KEY)
        || ioctl(fd,UI_SET_PROPBIT,INPUT_PROP_POINTER) || ioctl(fd,UI_SET_KEYBIT,BTN_LEFT)
        || ioctl(fd,UI_SET_KEYBIT,BTN_TOOL_FINGER) || ioctl(fd,UI_SET_KEYBIT,BTN_TOUCH)
        || ioctl(fd,UI_SET_KEYBIT,BTN_TOOL_DOUBLETAP)) return 1;
    axis(ABS_X,1000,10);
    axis(ABS_Y,600,10);
    axis(ABS_MT_POSITION_X,1000,10);
    axis(ABS_MT_POSITION_Y,600,10);
    axis(ABS_MT_SLOT,1,0);
    axis(ABS_MT_TRACKING_ID,65535,0);
    if (ioctl(fd,UI_DEV_SETUP,&dev) || ioctl(fd,UI_DEV_CREATE)) return 1;
    sleep(1);
    for (int n=0; n<=24; n++) {
        send_event(EV_KEY,BTN_TOUCH,n<24);
        send_event(EV_KEY,BTN_TOOL_DOUBLETAP,n<24);
        for (int slot=0;slot<2;slot++) {
            send_event(EV_ABS,ABS_MT_SLOT,slot);
            if (!n || n==24) send_event(EV_ABS,ABS_MT_TRACKING_ID,n ? -1 : slot+1);
            if (n<24) {
                send_event(EV_ABS,ABS_MT_POSITION_X,400+slot*160);
                send_event(EV_ABS,ABS_MT_POSITION_Y,180+n*9);
            }
        }
        send_event(EV_ABS,ABS_X,400);
        send_event(EV_ABS,ABS_Y,180+n*9);
        send_event(EV_SYN,SYN_REPORT,0);
        usleep(12000);
    }
    usleep(150000);
    return ioctl(fd,UI_DEV_DESTROY)<0;
}
