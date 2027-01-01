// In-memory codec test: no listener, login, display or saved pixels.
#include <assert.h>
#include "../../preview/rdp.c"

static BITMAP_PLANAR_CONTEXT *decoder;
static BYTE decoded[1280*800*4], source[sizeof(decoded)];

static BOOL receive_bitmap(rdpContext *ctx, const BITMAP_UPDATE *update) {
    (void)ctx;
    assert(update->number==1);
    const BITMAP_DATA *r=update->rectangles;
    assert(r->bitmapLength<=12*1024);
    assert(r->destRight<width && r->destBottom<height);
    assert(r->cbUncompressedSize==r->width*r->height*4);
    return freerdp_bitmap_decompress_planar(decoder,r->bitmapDataStream,r->bitmapLength,
        r->width,r->height,decoded,PIXEL_FORMAT_BGRX32,width*4,r->destLeft,r->destTop,
        r->width,r->height,TRUE);
}

static void compare_frame(void) {
    assert(paint(source,sizeof(source)));
    for (unsigned i=0;i<sizeof(source);i+=4)
        assert(!memcmp(decoded+i,source+i,3));
}

int main(void) {
    rdpUpdate update={.BitmapUpdate=receive_bitmap};
    rdpContext ctx={.update=&update};
    freerdp_peer test={.context=&ctx};
    peer=&test;
    active=TRUE;
    width=1280;
    height=800;
    depth=32;
    planar=freerdp_bitmap_planar_context_new(PLANAR_FORMAT_HEADER_NA|PLANAR_FORMAT_HEADER_RLE,144,96);
    decoder=freerdp_bitmap_planar_context_new(0,144,96);
    assert(planar && decoder);
    memset(source,0x33,sizeof(source));
    compare_frame();
    assert(tiles==81);
    compare_frame();
    assert(tiles==81);
    source[sizeof(source)-4]=1;
    source[4*(width*49+95)]=2;
    compare_frame();
    assert(tiles==83);
    // A detailed pattern forces a split even when all subtiles changed.
    unsigned n=42;
    for (unsigned i=0;i<sizeof(source);i++) {
        n=1664525u*n+1013904223u;
        source[i]=n>>24;
    }
    compare_frame();
    assert(tiles>83+81);
    memset(source,0x66,sizeof(source));
    compare_frame();
    free(previous);
    freerdp_bitmap_planar_context_free(decoder);
    freerdp_bitmap_planar_context_free(planar);
    puts("PASS planar round trip, idle, edge, sparse and dense updates");
    return 0;
}
