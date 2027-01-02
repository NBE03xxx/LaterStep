// In-memory codec test: no listener, login, display or saved pixels.
#include <assert.h>
#include "../../preview/rdp.c"

static BITMAP_PLANAR_CONTEXT *decoder;
static BYTE decoded[1280*800*4], source[sizeof(decoded)];
static BOOL interrupt_next;
static unsigned redrawn;
static unsigned copied_pixels;
static BOOL painting;

static BOOL begin(rdpContext *ctx) {
    (void)ctx;
    assert(!painting);
    painting=TRUE;
    return TRUE;
}

static BOOL end(rdpContext *ctx) {
    (void)ctx;
    assert(painting);
    painting=FALSE;
    return TRUE;
}

static BOOL copy_pixels(rdpContext *ctx, const SCRBLT_ORDER *o) {
    (void)ctx;
    assert(painting && o->bRop==0xCC && o->nLeftRect==o->nXSrc);
    assert(o->nXSrc>=0 && o->nXSrc+o->nWidth<=(int)width);
    assert(o->nYSrc>=0 && o->nYSrc+o->nHeight<=(int)height);
    assert(o->nTopRect>=0 && o->nTopRect+o->nHeight<=(int)height);
    for (int i=0;i<o->nHeight;i++) {
        int j=o->nYSrc>o->nTopRect ? i : o->nHeight-1-i;
        memcpy(decoded+((o->nTopRect+j)*width+o->nLeftRect)*4,
               decoded+((o->nYSrc+j)*width+o->nXSrc)*4,o->nWidth*4);
    }
    copied_pixels+=o->nWidth*o->nHeight;
    return TRUE;
}

static void event(const char *name) {
    if (strcmp(name,"output-redrawn")==0) redrawn++;
}

static BOOL receive_bitmap(rdpContext *ctx, const BITMAP_UPDATE *update) {
    (void)ctx;
    assert(update->number==1);
    const BITMAP_DATA *r=update->rectangles;
    if (!merge_tiles) assert(r->width<=48 && r->height<=48);
    assert(r->bitmapLength<=12*1024);
    assert(r->destRight<width && r->destBottom<height);
    assert(r->cbUncompressedSize==r->width*r->height*4);
    if (interrupt_next) {
        interrupt_next=FALSE;
        assert(raise(SIGTERM)==0);
    }
    return freerdp_bitmap_decompress_planar(decoder,r->bitmapDataStream,r->bitmapLength,
        r->width,r->height,decoded,PIXEL_FORMAT_BGRX32,width*4,r->destLeft,r->destTop,
        r->width,r->height,TRUE);
}

static void compare_frame(void) {
    assert(paint(source,sizeof(source)));
    assert(!painting);
    for (unsigned i=0;i<sizeof(source);i+=4)
        assert(!memcmp(decoded+i,source+i,3));
}

static void check_scroll(void) {
    merge_tiles=scroll_copy=TRUE;
    for (unsigned y=0;y<height;y++) for (unsigned x=0;x<width;x++) {
        BYTE *p=source+(y*width+x)*4;
        p[0]=x;
        p[1]=y;
        p[2]=y>>8;
    }
    compare_frame();
    assert(!copied_pixels);
    UINT64 full_tiles=tiles;
    tiles=0;
    const unsigned shift=21*width*4;
    memmove(source,source+shift,sizeof(source)-shift);
    // One different pixel in the middle of an otherwise matching tile.
    source[(175*width+307)*4]^=1;
    compare_frame();
    assert(copied_pixels>width*height*4/5 && tiles<full_tiles);
    tiles=0;
    copied_pixels=0;
    memmove(source+shift,source,sizeof(source)-shift);
    compare_frame();
    assert(copied_pixels>width*height*4/5 && tiles<full_tiles);
    copied_pixels=0;
    memmove(source,source+shift,sizeof(source)-shift);
    memset(decoded,0,sizeof(decoded));
    assert(refresh_rect(peer->context,1,NULL));
    compare_frame();
    assert(!copied_pixels);
    assert(suppress_output(peer->context,0,NULL));
    memmove(source+shift,source,sizeof(source)-shift);
    assert(paint(source,sizeof(source)) && !copied_pixels);
    assert(suppress_output(peer->context,1,NULL));
    memset(decoded,0,sizeof(decoded));
    compare_frame();
    assert(!copied_pixels);
    scroll_copy=FALSE;
    memmove(source+shift,source,sizeof(source)-shift);
    compare_frame();
    assert(!copied_pixels);
    free(previous);
    previous=NULL;
    puts("PASS exact scrolling in both directions, changed pixel, refresh and fallback");
}

static void check_output_control(UINT32 os, UINT64 first) {
    merge_tiles=can_merge_tiles(depth,os);
    tiles=redrawn=0;
    RECTANGLE_16 area={0,0,width-1,height-1};
    memset(source,0x33,sizeof(source));
    compare_frame();
    assert(tiles==first);
    assert(suppress_output(peer->context,0,NULL));
    assert(refresh_rect(peer->context,1,&area));
    assert(!needs_redraw());
    source[0]=42;
    assert(paint(source,sizeof(source)) && paint_full(source,sizeof(source)));
    assert(tiles==first && previous[0]==0x33);
    // A restored client may have lost every pixel, even unchanged ones.
    memset(decoded,0,sizeof(decoded));
    assert(suppress_output(peer->context,1,&area) && needs_redraw());
    assert(refresh_rect(peer->context,1,&area));
    compare_frame();
    compare_frame();
    assert(!needs_redraw() && tiles==2*first && redrawn==1);
    assert(refresh_rect(peer->context,1,&area) && needs_redraw());
    compare_frame();
    assert(tiles==3*first && redrawn==2);
    assert(suppress_output(peer->context,0,NULL));
    assert(raise(SIGTERM)==0);
    assert(suppress_output(peer->context,1,&area));
    assert(!needs_redraw() && !paint(source,sizeof(source)));
    assert(!finish_stream() && tiles==3*first && !active);
    free(previous);
    previous=NULL;
    stopping=output_paused=FALSE;
    active=TRUE;
}

static void check_mode(UINT32 os, UINT64 first) {
    merge_tiles=can_merge_tiles(depth,os);
    tiles=0;
    memset(source,0x33,sizeof(source));
    compare_frame();
    assert(tiles==first);
    // The receiver missed the initial frame. A full resend must repair it
    // even though the encoder's cache already matches the source.
    memset(decoded,0,sizeof(decoded));
    assert(paint_full(source,sizeof(source)));
    assert(tiles==2*first);
    compare_frame();
    assert(tiles==2*first);
    source[sizeof(source)-4]=1;
    source[4*(width*49+95)]=2;
    compare_frame();
    assert(tiles==2*first+2);
    // A detailed pattern forces a split even when all subtiles changed.
    unsigned n=42;
    for (unsigned i=0;i<sizeof(source);i++) {
        n=1664525u*n+1013904223u;
        source[i]=n>>24;
    }
    compare_frame();
    if (merge_tiles) assert(tiles>3*first+2);
    else assert(tiles==3*first+2);
    memset(source,0x66,sizeof(source));
    compare_frame();
    assert(!finish_stream());
    // Stop in the middle of a real update. No remaining desktop tile
    // may follow it, even when the transport is still writable.
    UINT64 before=tiles;
    memset(source,0x88,sizeof(source));
    interrupt_next=TRUE;
    assert(!paint(source,sizeof(source)));
    assert(tiles==before+1);
    assert(!paint_full(source,sizeof(source)));
    assert(finish_stream());
    assert(tiles==before+1+first);
    for (unsigned i=0;i<sizeof(decoded);i+=4)
        assert(decoded[i]==32 && decoded[i+1]==32 && decoded[i+2]==32);
    assert(!paint(source,sizeof(source)) && !finish_stream());
    free(previous);
    previous=NULL;
    stopping=0;
    active=TRUE;
}

int main(void) {
    assert(pointer_axis(0,1024,2560)==0);
    assert(pointer_axis(1023,1024,2560)==2559);
    assert(pointer_axis(1199,1200,800)==799);
    assert(pointer_axis(512,1024,1024)==512);
    assert(pointer_axis(0,1,800)==0);
    rdpPrimaryUpdate primary={.ScrBlt=copy_pixels};
    rdpUpdate update={.BitmapUpdate=receive_bitmap,.primary=&primary,.BeginPaint=begin,.EndPaint=end};
    rdpContext ctx={.update=&update};
    freerdp_peer test={.context=&ctx};
    peer=&test;
    trace=event;
    active=TRUE;
    width=1280;
    height=800;
    depth=32;
    planar=freerdp_bitmap_planar_context_new(PLANAR_FORMAT_HEADER_NA|PLANAR_FORMAT_HEADER_RLE,144,96);
    decoder=freerdp_bitmap_planar_context_new(0,144,96);
    assert(planar && decoder);
    assert(arm_stop());
    assert(!can_merge_tiles(32,OSMAJORTYPE_UNSPECIFIED));
    assert(!can_merge_tiles(24,OSMAJORTYPE_UNIX));
    check_scroll();
    check_mode(OSMAJORTYPE_WINDOWS,459);
    check_mode(OSMAJORTYPE_UNIX,81);
    check_output_control(OSMAJORTYPE_WINDOWS,459);
    check_output_control(OSMAJORTYPE_UNIX,81);
    puts("PASS suppression, full redraw on resume and refresh, stop while paused");
    freerdp_bitmap_planar_context_free(decoder);
    freerdp_bitmap_planar_context_free(planar);
    puts("PASS small and merged Planar updates, interrupted frame and full solid stop screen");
    return 0;
}
