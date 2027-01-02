// One authenticated peer per process. No filesystem or clipboard channels.
#include <freerdp/freerdp.h>
#include <freerdp/constants.h>
#include <freerdp/peer.h>
#include <freerdp/codec/color.h>
#include <freerdp/codec/planar.h>
#include <freerdp/codec/interleaved.h>
#include <freerdp/transport_io.h>
#include <freerdp/crypto/certificate.h>
#include <freerdp/crypto/privatekey.h>
#include <winpr/ssl.h>
#include <winpr/wlog.h>
#include <libei.h>
#include <linux/input-event-codes.h>
#include <signal.h>
#include <string.h>
#include <unistd.h>

static freerdp_peer *peer;
static BOOL active;
static volatile sig_atomic_t stopping;

// The compositor signals only the one-use session process. Never call
// FreeRDP or touch the frame buffer from the asynchronous signal handler.
static void stop_stream(int signum) {
    (void)signum;
    stopping=1;
}

int arm_stop(void) {
    struct sigaction action={.sa_handler=stop_stream};
    sigemptyset(&action.sa_mask);
    return sigaction(SIGTERM,&action,NULL)==0;
}
static struct ei *sender;
static struct ei_device *kbd, *pos, *buttons, *wheel;
static unsigned width, height, logical_w, logical_h;
static BYTE *previous;
static UINT64 frames, tiles, encoded;

void paint_counts(UINT64 *counts) {
    counts[0]=frames;
    counts[1]=tiles;
    counts[2]=encoded;
}
static UINT32 depth;
static BOOL merge_tiles;
static BOOL scroll_copy;
static BOOL output_paused, redraw_pending;
static BITMAP_PLANAR_CONTEXT *planar;
static BITMAP_INTERLEAVED_CONTEXT *interleaved;

// Only literal phase names cross the diagnostic boundary. FreeRDP owns TLS and NLA.
static void (*trace)(const char *);
static pTransportFkt accept_tls;
static pTransportRWFkt read_pdu, write_pdu;
static BOOL in_nla;
static unsigned received, sent;
static BOOL interrupted;

// Keep the library's raw diagnostics (which can contain account names) private.
static BOOL classify(const wLogMessage *msg) {
    const char *text=msg->TextString;
    if (!in_nla || !text) return TRUE;
    // Match fixed FreeRDP milestones only. Never forward library messages.
    if (strcmp(text,"Receiving Authentication Token")==0) trace("credssp-token");
    else if (strcmp(text,"Receiving pubkey Token")==0) trace("credssp-binding");
    else if (strcmp(text,"Sending Authentication Token")==0) trace("credssp-reply");
    else if (strstr(text,"<<----- public key auth")) trace("credssp-key");
    else if (strstr(text,"<<----- auth info")) trace("credssp-login");
    else if (strstr(text,"<<----- error code")) trace("credssp-client-error");
    else if (strstr(text,"Could not verify server")) trace("credssp-binding-error");
    else if (strstr(text,"Could not find user in SAM")) trace("nla-account");
    else if (strstr(text,"SEC_E_MESSAGE_ALTERED")) trace("nla-integrity");
    else if (strstr(text,"SEC_E_LOGON_DENIED")) trace("nla-denied");
    else if (strstr(text,"SEC_E_NO_CREDENTIALS")) trace("nla-no-credentials");
    else if (strstr(text,"SEC_E_INVALID_TOKEN")) trace("nla-invalid-token");
    else if (strstr(text,"SEC_E_")) trace("nla-sspi-error");
    else if (strstr(text,"client authentication failure")) trace("nla-rejected");
    else if (strstr(text,"unexpected eof")) trace("tls-eof");
    else if (strstr(text,"Connection reset by peer")) trace("tcp-reset");
    else if (strstr(text,"BIO_read")) trace("tls-read-error");
    else if (strstr(text,"Error reading TSRequest")) trace("credssp-framing");
    else if (strstr(text,"nla_recv() error")) trace("credssp-receive-error");
    else if (msg->Level==WLOG_ERROR) trace("nla-library-error");
    return TRUE;
}

static BOOL diagnostics(void) {
    static wLogCallbacks callbacks={.message=classify};
    wLog *root=WLog_GetRoot();
    if (!root || !WLog_SetLogAppenderType(root,WLOG_APPENDER_CALLBACK)) return FALSE;
    wLogAppender *appender=WLog_GetLogAppender(root);
    wLog *nla=WLog_Get("com.freerdp.core.nla");
    return nla && appender && WLog_ConfigureAppender(appender,"callbacks",&callbacks)
        && WLog_SetLogLevel(root,WLOG_ERROR) && WLog_SetLogLevel(nla,WLOG_DEBUG);
}

static int observe_read(rdpTransport *transport, wStream *stream) {
    int result=read_pdu(transport,stream);
    // Do not inspect the stream. TLS can succeed before the client trusts the cert.
    if (in_nla && result>0) {
        if (++received==1) trace("nla-first");
        else if (received==2) trace("nla-next");
    }
    if (in_nla && result<0) {
        trace("nla-read-ended");
        interrupted=(received==2 && sent==2);
    }
    return result;
}
static int observe_write(rdpTransport *transport, wStream *stream) {
    int result=write_pdu(transport,stream);
    if (in_nla && result>0 && ++sent==2) trace("nla-second-sent");
    if (in_nla && result<0) trace("nla-write-ended");
    return result;
}

// Only after a failed transport read before the final credential message.
// A replacement must perform its own TLS and NLA from scratch.
int discard_interrupted_peer(void) {
    if (!peer || !interrupted || active || peer->authenticated) return 0;
    freerdp_peer_context_free(peer);
    freerdp_peer_free(peer);
    peer=NULL;
    in_nla=interrupted=FALSE;
    received=sent=0;
    return 1;
}
static BOOL tls(rdpTransport *transport) {
    trace("tls-start");
    BOOL ok=accept_tls(transport);
    trace(ok ? "tls-ok" : "tls-failed");
    in_nla=ok;
    if (ok) trace("nla-start");
    return ok;
}
static BOOL reached(freerdp_peer *p, CONNECTION_STATE state) {
    (void)p;
    if (state==CONNECTION_STATE_NEGO) trace("negotiation");
    if (state==CONNECTION_STATE_MCS_CREATE_REQUEST) trace("mcs");
    return TRUE;
}
static BOOL logon(freerdp_peer *p, const SEC_WINNT_AUTH_IDENTITY *id, BOOL nla) {
    (void)p;
    if (!nla || !id) return FALSE;
    in_nla=FALSE;
    trace("nla-ok");
    return TRUE;
}
// Client core data replaces the initial dimensions before Demand Active.
static BOOL capabilities(freerdp_peer *p) {
    rdpSettings *s=p->context->settings;
    if (freerdp_settings_get_uint32(s,FreeRDP_DesktopWidth)!=width ||
        freerdp_settings_get_uint32(s,FreeRDP_DesktopHeight)!=height)
        trace("size-adjusted");
    return freerdp_settings_set_uint32(s,FreeRDP_DesktopWidth,width) &&
           freerdp_settings_set_uint32(s,FreeRDP_DesktopHeight,height);
}
static BOOL connected(freerdp_peer *p) {
    return p->authenticated;
}
// The 144x96 Planar optimization is tested with Unix clients. Keep the
// original 48x48 rectangles for mstsc and clients we cannot identify.
static BOOL can_merge_tiles(UINT32 bpp, UINT32 os) {
    return bpp==32 && os==OSMAJORTYPE_UNIX;
}

// FreeRDP 3.33.1 initializes SuppressOutput with a client-side sender.
// Consume the request here. Echoing it sends a client PDU back to mstsc.
static BOOL suppress_output(rdpContext *ctx, BYTE allow, const RECTANGLE_16 *area) {
    (void)ctx;
    (void)area;
    if (!active || stopping) return TRUE;
    output_paused=!allow;
    redraw_pending=allow!=0;
    trace(allow ? "output-resumed" : "output-paused");
    return TRUE;
}

// Coalesce refresh requests until the next frame. Never replay cached
// desktop pixels from a callback, especially during approval or shutdown.
static BOOL refresh_rect(rdpContext *ctx, BYTE count, const RECTANGLE_16 *areas) {
    (void)ctx;
    (void)areas;
    if (active && !stopping && !output_paused && count && !redraw_pending) {
        redraw_pending=TRUE;
        trace("refresh-requested");
    }
    return TRUE;
}

int needs_redraw(void) {
    return active && !stopping && !output_paused && redraw_pending;
}

static BOOL activate(freerdp_peer *p) {
    if (!p->authenticated || active) return FALSE;
    p->context->update->SuppressOutput=suppress_output;
    p->context->update->RefreshRect=refresh_rect;
    depth=freerdp_settings_get_uint32(p->context->settings,FreeRDP_ColorDepth);
    merge_tiles=can_merge_tiles(depth,freerdp_settings_get_uint32(p->context->settings,FreeRDP_OsMajorType));
    const BYTE *orders=freerdp_settings_get_pointer(p->context->settings,FreeRDP_OrderSupport);
    rdpUpdate *update=p->context->update;
    scroll_copy=merge_tiles && orders && orders[NEG_SCRBLT_INDEX] && update->primary &&
                update->primary->ScrBlt && update->BeginPaint && update->EndPaint;
    if (scroll_copy) trace("bitmap-scroll");
    if (depth==32) {
        planar=freerdp_bitmap_planar_context_new(PLANAR_FORMAT_HEADER_NA|PLANAR_FORMAT_HEADER_RLE,144,96);
        if (!planar) return FALSE;
        trace("bitmap-planar");
        trace(merge_tiles ? "bitmap-merged" : "bitmap-small");
    } else if (depth==24 || depth==16 || depth==15) {
        interleaved=bitmap_interleaved_context_new(TRUE);
        if (!interleaved) return FALSE;
        trace(depth==24 ? "bitmap-rgb" : depth==16 ? "bitmap-rgb-sixteen" : "bitmap-rgb-fifteen");
    } else {
        trace("unsupported-depth");
        return FALSE;
    }
    trace("activated");
    active = TRUE;
    return TRUE;
}

static BOOL key(rdpInput *in, UINT16 flags, UINT8 sc) {
    (void)in;
    if (stopping || !kbd || !active || (flags & KBD_FLAGS_EXTENDED1)) return TRUE;
    unsigned code = sc;
    if (flags & KBD_FLAGS_EXTENDED) {
        static const unsigned ext[256] = {
            [0x1c]=KEY_KPENTER,[0x1d]=KEY_RIGHTCTRL,[0x35]=KEY_KPSLASH,
            [0x38]=KEY_RIGHTALT,[0x47]=KEY_HOME,[0x48]=KEY_UP,[0x49]=KEY_PAGEUP,
            [0x4b]=KEY_LEFT,[0x4d]=KEY_RIGHT,[0x4f]=KEY_END,[0x50]=KEY_DOWN,
            [0x51]=KEY_PAGEDOWN,[0x52]=KEY_INSERT,[0x53]=KEY_DELETE,
            [0x5b]=KEY_LEFTMETA,[0x5c]=KEY_RIGHTMETA
        };
        code = ext[sc];
    } else if (sc > 88) {
        switch (sc) {
        case 0x70: code=KEY_KATAKANAHIRAGANA; break;
        case 0x73: code=KEY_RO; break;
        case 0x79: code=KEY_HENKAN; break;
        case 0x7b: code=KEY_MUHENKAN; break;
        case 0x7d: code=KEY_YEN; break;
        default: return TRUE;
        }
    }
    if (code) {
        ei_device_keyboard_key(kbd,code,!(flags & KBD_FLAGS_RELEASE));
        ei_device_frame(kbd,ei_now(sender));
    }
    return TRUE;
}
// Both end pixels must remain reachable, including on a scaled desktop.
static double pointer_axis(unsigned x, unsigned video, unsigned logical) {
    return video<=1 || logical<=1 ? 0.0 : (double)x*(logical-1)/(video-1);
}
static BOOL pointer(rdpInput *in, UINT16 f, UINT16 x, UINT16 y) {
    (void)in;
    if (stopping || !active || !pos || !buttons || !wheel) return TRUE;
    if (f & (PTR_FLAGS_WHEEL|PTR_FLAGS_HWHEEL)) {
        int delta=(f & PTR_FLAGS_WHEEL_NEGATIVE)?120:-120;
        ei_device_scroll_discrete(wheel,(f & PTR_FLAGS_HWHEEL)?-delta:0,(f & PTR_FLAGS_WHEEL)?delta:0);
        ei_device_frame(wheel,ei_now(sender));
        return TRUE;
    }
    if (x >= width || y >= height) return TRUE;
    ei_device_pointer_motion_absolute(pos,pointer_axis(x,width,logical_w),pointer_axis(y,height,logical_h));
    ei_device_frame(pos,ei_now(sender));
    unsigned b=(f & PTR_FLAGS_BUTTON1)?BTN_LEFT:(f & PTR_FLAGS_BUTTON2)?BTN_RIGHT:
               (f & PTR_FLAGS_BUTTON3)?BTN_MIDDLE:0;
    if (b) {
        ei_device_button_button(buttons,b,!!(f & PTR_FLAGS_DOWN));
        ei_device_frame(buttons,ei_now(sender));
    }
    return TRUE;
}

int start_peer(int fd, const char *crt, const char *pem, const char *sam, unsigned w, unsigned h,
               void (*report)(const char *)) {
    if (!report || peer || !w || !h || w>4096 || h>2160 || w%4 || !winpr_InitializeSSL(0)) return 0;
    width=w; height=h;
    peer=freerdp_peer_new(fd);
    if (!peer || !freerdp_peer_context_new(peer)) return 0;
    rdpSettings *s=peer->context->settings;
    rdpPrivateKey *k=freerdp_key_new_from_file(pem);
    rdpCertificate *c=freerdp_certificate_new_from_file(crt);
    if (!k || !c ||
        !freerdp_settings_set_pointer_len(s,FreeRDP_RdpServerRsaKey,k,1) ||
        !freerdp_settings_set_pointer_len(s,FreeRDP_RdpServerCertificate,c,1) ||
        !freerdp_settings_set_string(s,FreeRDP_NtlmSamFile,sam) ||
        !freerdp_settings_set_bool(s,FreeRDP_RdpSecurity,FALSE) ||
        !freerdp_settings_set_bool(s,FreeRDP_TlsSecurity,FALSE) ||
        !freerdp_settings_set_bool(s,FreeRDP_ExtSecurity,FALSE) ||
        !freerdp_settings_set_bool(s,FreeRDP_RdstlsSecurity,FALSE) ||
        !freerdp_settings_set_bool(s,FreeRDP_Authentication,TRUE) ||
        !freerdp_settings_set_bool(s,FreeRDP_NlaSecurity,TRUE) ||
        !freerdp_settings_set_bool(s,FreeRDP_SupportGraphicsPipeline,FALSE) ||
        !freerdp_settings_set_uint32(s,FreeRDP_ColorDepth,32) ||
        !freerdp_settings_set_uint32(s,FreeRDP_DesktopWidth,w) ||
        !freerdp_settings_set_uint32(s,FreeRDP_DesktopHeight,h)) return 0;
    const rdpTransportIo *defaults=freerdp_get_io_callbacks(peer->context);
    if (!defaults || !defaults->TLSAccept || !defaults->ReadPdu || !defaults->WritePdu) return 0;
    rdpTransportIo io=*defaults;
    trace=report;
    if (!diagnostics()) return 0;
    accept_tls=io.TLSAccept;
    io.TLSAccept=tls;
    read_pdu=io.ReadPdu;
    io.ReadPdu=observe_read;
    write_pdu=io.WritePdu;
    io.WritePdu=observe_write;
    if (!freerdp_set_io_callbacks(peer->context,&io)) return 0;
    peer->ReachedState=reached;
    peer->Logon=logon;
    peer->Capabilities=capabilities;
    peer->PostConnect=connected;
    peer->Activate=activate;
    peer->context->input->KeyboardEvent=key;
    peer->context->input->MouseEvent=pointer;
    return peer->Initialize(peer);
}

int bind_input(int fd, unsigned w, unsigned h) {
    logical_w=w; logical_h=h;
    sender=ei_new_sender(NULL);
    return sender && ei_setup_backend_fd(sender,fd)==0;
}
int service(void) {
    if (stopping) return -1;
    if (!peer->CheckFileDescriptor(peer)) {
        if (active && !stopping) trace("transport-ended");
        return -1;
    }
    if (stopping) return -1;
    if (sender) {
        ei_dispatch(sender);
        struct ei_event *e;
        while ((e=ei_get_event(sender))) {
            switch(ei_event_get_type(e)) {
            case EI_EVENT_SEAT_ADDED:
                ei_seat_bind_capabilities(ei_event_get_seat(e),EI_DEVICE_CAP_KEYBOARD,
                  EI_DEVICE_CAP_POINTER_ABSOLUTE,EI_DEVICE_CAP_BUTTON,EI_DEVICE_CAP_SCROLL,NULL);
                break;
            case EI_EVENT_DEVICE_RESUMED: {
                struct ei_device *d=ei_event_get_device(e);
                ei_device_start_emulating(d,1);
                if (ei_device_has_capability(d,EI_DEVICE_CAP_KEYBOARD)) kbd=ei_device_ref(d);
                if (ei_device_has_capability(d,EI_DEVICE_CAP_POINTER_ABSOLUTE)) pos=ei_device_ref(d);
                if (ei_device_has_capability(d,EI_DEVICE_CAP_BUTTON)) buttons=ei_device_ref(d);
                if (ei_device_has_capability(d,EI_DEVICE_CAP_SCROLL)) wheel=ei_device_ref(d);
                break;
            }
            case EI_EVENT_DEVICE_PAUSED:
            case EI_EVENT_DEVICE_REMOVED:
            case EI_EVENT_DISCONNECT: ei_event_unref(e); return -1;
            default: break;
            }
            ei_event_unref(e);
        }
    }
    return active?1:0;
}

// Keep a single rectangle per update for mstsc. Only join adjacent
// changed tiles when Planar can fit the combined result in one small PDU.
static int changed(const BYTE *pixels, unsigned x, unsigned y, unsigned w, unsigned h) {
    if (!previous) return 1;
    for (unsigned j=0;j<h;j++) {
        unsigned start=((y+j)*width+x)*4;
        if (memcmp(previous+start,pixels+start,w*4)) return 1;
    }
    return 0;
}

// Estimate a single vertical displacement from sparse, changed scanlines.
// Samples only guide the search. Every copied pixel is checked below.
static int scroll_offset(const BYTE *pixels) {
    enum { RANGE=96 };
    unsigned votes[2*RANGE+1]={0}, best=0;
    int offset=0;
    for (int y=48;y<(int)height;y+=96) for (unsigned x=48;x+48<=width;x+=144) {
        const BYTE *line=pixels+(y*width+x)*4;
        if (!memcmp(line,previous+(y*width+x)*4,48*4)) continue;
        // A flat scanline has many ambiguous matches.
        if (!memcmp(line,line+4,47*4)) continue;
        for (int d=-RANGE;d<=RANGE;d++) {
            if (y+d<0 || y+d>=(int)height) continue;
            if (memcmp(line,previous+((y+d)*width+x)*4,48*4)) continue;
            if (++votes[d+RANGE]>best) {
                best=votes[d+RANGE];
                offset=d;
            }
            break;
        }
    }
    return best>=3 ? offset : 0;
}

static BOOL matches_scroll(const BYTE *pixels, unsigned x, unsigned y, unsigned src) {
    for (unsigned j=0;j<48;j++)
        if (memcmp(pixels+((y+j)*width+x)*4,previous+((src+j)*width+x)*4,48*4))
            return FALSE;
    return changed(pixels,x,y,48,48);
}

// Send copies in memmove order, before any bitmap overwrites their source.
// Leave partial tiles and all mismatches to the ordinary bitmap pass.
static BOOL copy_scroll(const BYTE *pixels, int dy) {
    if (!dy) return TRUE;
    rdpContext *ctx=peer->context;
    rdpUpdate *u=ctx->update;
    BOOL started=FALSE;
    for (unsigned i=0;i<height/48;i++) {
        const int y=(int)(dy>0 ? i : height/48-1-i)*48;
        const int src=y+dy;
        if (src<0 || src+48>(int)height) continue;
        for (unsigned x=0;x+48<=width;) {
            if (stopping) return FALSE;
            const unsigned left=x;
            while (x+48<=width && matches_scroll(pixels,x,y,src)) x+=48;
            if (x==left) {
                x+=48;
                continue;
            }
            if (!started && !u->BeginPaint(ctx)) return FALSE;
            started=TRUE;
            SCRBLT_ORDER order={.nLeftRect=left,.nTopRect=y,.nWidth=x-left,.nHeight=48,
                                .nXSrc=left,.nYSrc=src,.bRop=0xCC}; // SRCCOPY
            if (!u->primary->ScrBlt(ctx,&order)) return FALSE;
            for (unsigned j=0;j<48;j++) {
                unsigned start=((y+j)*width+left)*4;
                memcpy(previous+start,pixels+start,(x-left)*4);
            }
        }
    }
    return !started || u->EndPaint(ctx);
}

// 144*96*4 fits the 16-bit uncompressed size field. A negative return
// requests splitting a dense rectangle back into its original tiles.
static int rectangle(const BYTE *pixels, unsigned x, unsigned y, unsigned w, unsigned h) {
    BYTE tile[144*96*4+64];
    UINT32 length=sizeof(tile);
    if (depth==32) {
        const BYTE *base=pixels+(y*width+x)*4;
        if (!freerdp_bitmap_compress_planar(planar,base,PIXEL_FORMAT_BGRX32,w,h,
                                             width*4,tile,&length)) return 0;
    } else if (!interleaved_compress(interleaved,tile,&length,w,h,pixels,
                                      PIXEL_FORMAT_BGRX32,width*4,x,y,NULL,depth)) return 0;
    if (!length || length>sizeof(tile)) return 0;
    if (length>12*1024) return -1;
    tiles++;
    encoded+=length;
    UINT32 stride=w*((depth+7)/8);
    BITMAP_DATA b={.destLeft=x,.destTop=y,.destRight=x+w-1,.destBottom=y+h-1,
        .width=w,.height=h,.bitsPerPixel=depth,.compressed=TRUE,.bitmapLength=length,
        .cbCompMainBodySize=length,.cbScanWidth=stride,.cbUncompressedSize=stride*h,
        .bitmapDataStream=tile};
    BITMAP_UPDATE batch={.number=1,.rectangles=&b};
    return peer->context->update->BitmapUpdate(peer->context,&batch) ? 1 : 0;
}

enum paint_mode { DELTA_FRAME, FULL_FRAME, STOP_FRAME };

static int paint_frame(const BYTE *pixels, unsigned size, enum paint_mode mode) {
    if (!active || size!=width*height*4 || (stopping && mode!=STOP_FRAME)) return 0;
    // Keep draining the video pipe and servicing control messages while hidden.
    if (output_paused) return 1;
    if (redraw_pending && mode==DELTA_FRAME) mode=FULL_FRAME;
    frames++;
    if (mode==DELTA_FRAME && previous && !memcmp(previous,pixels,size)) return 1;
    if (scroll_copy && previous && mode==DELTA_FRAME &&
        !copy_scroll(pixels,scroll_offset(pixels))) return 0;
    unsigned bw=merge_tiles?144:48, bh=merge_tiles?96:48;
    for (unsigned y=0;y<height;y+=bh) for (unsigned x=0;x<width;x+=bw) {
        if (stopping && mode!=STOP_FRAME) return 0;
        unsigned w=MIN(bw,width-x), h=MIN(bh,height-y);
        unsigned dirty=0, count=0;
        for (unsigned j=0;j<h;j+=48) for (unsigned i=0;i<w;i+=48) {
            if (mode!=DELTA_FRAME || changed(pixels,x+i,y+j,MIN(48,w-i),MIN(48,h-j))) dirty |= 1u<<count;
            count++;
        }
        if (!dirty) continue;
        if (count>1 && dirty==(1u<<count)-1) {
            int result=rectangle(pixels,x,y,w,h);
            if (result==0) return 0;
            if (result>0) continue;
        }
        for (unsigned j=0;j<h;j+=48) for (unsigned i=0;i<w;i+=48) {
            if (stopping && mode!=STOP_FRAME) return 0;
            if ((dirty&1) && rectangle(pixels,x+i,y+j,MIN(48,w-i),MIN(48,h-j))!=1) return 0;
            dirty>>=1;
        }
    }
    if (mode==STOP_FRAME) return 1;
    if (!previous) previous=malloc(size);
    if (!previous) return 0;
    memcpy(previous,pixels,size);
    if (redraw_pending) {
        redraw_pending=FALSE;
        trace("output-redrawn");
    }
    return 1;
}

int paint(const BYTE *pixels, unsigned size) {
    return paint_frame(pixels,size,DELTA_FRAME);
}

int paint_full(const BYTE *pixels, unsigned size) {
    return paint_frame(pixels,size,FULL_FRAME);
}

int finish_stream(void) {
    if (!stopping || !active || !previous) return 0;
    if (output_paused) {
        active=FALSE;
        trace("stop-while-paused");
        return 0;
    }
    // Replace every tile, including edges, independently of the delta cache.
    // The generated BGRX pixels never come from the desktop or lock screen.
    unsigned size=width*height*4;
    memset(previous,0x20,size);
    int ok=paint_frame(previous,size,STOP_FRAME);
    active=FALSE;
    return ok;
}
