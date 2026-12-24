// A plain Xlib client. Wait for the lazy XIM server before creating the IC.
#include <X11/Xlib.h>
#include <X11/Xutil.h>
#include <locale.h>
#include <stdio.h>
#include <string.h>

static XIC ic;
static Window window;
static void ready(Display *d, XPointer data, XPointer unused) {
    (void)data;
    (void)unused;
    if (ic) return;
    XIM im = XOpenIM(d, NULL, NULL, NULL);
    if (!im) return;
    ic = XCreateIC(im, XNInputStyle, XIMPreeditNothing | XIMStatusNothing,
                   XNClientWindow, window, XNFocusWindow, window, NULL);
    if (ic) XSetICFocus(ic);
}
int main(void) {
    if (!setlocale(LC_ALL, "") || !XSetLocaleModifiers("")) return 2;
    Display *d = XOpenDisplay(NULL);
    if (!d) return 2;
    window = XCreateSimpleWindow(d, DefaultRootWindow(d), 100, 100, 500, 250, 0, 0, 0);
    XSelectInput(d, window, KeyPressMask | KeyReleaseMask | FocusChangeMask);
    XMapWindow(d, window);
    XRegisterIMInstantiateCallback(d, NULL, NULL, NULL, ready, NULL);
    for (;;) {
        XEvent event;
        XNextEvent(d, &event);
        if (XFilterEvent(&event, None) || !ic) continue;
        if (event.type == FocusIn) XSetICFocus(ic);
        if (event.type == KeyPress) {
            char text[128];
            Status status;
            KeySym sym;
            int n = Xutf8LookupString(ic, &event.xkey, text, sizeof text, &sym, &status);
            if (n == (int)strlen("日本語") && !memcmp(text,"日本語",n)) {
                puts("日本語");
                return 0;
            }
        }
    }
}
