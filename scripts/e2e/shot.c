// Screenshot helper for the macOS end-to-end test: writes a PNG of one display (or all of
// them with -a) using CoreGraphics. Usage: shot <out.png> [display-index|-a]
#include <CoreGraphics/CoreGraphics.h>
#include <ImageIO/ImageIO.h>
#include <dlfcn.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef CGImageRef (*CreateImage)(CGRect, uint32_t, uint32_t, uint32_t);

int main(int argc, char **argv) {
    if (argc < 2) {
        fprintf(stderr, "usage: shot <out.png> [display-index|-a]\n");
        return 2;
    }
    // CGWindowListCreateImage is marked unavailable in the macOS 15+ SDK but still works.
    CreateImage create = (CreateImage)dlsym(RTLD_DEFAULT, "CGWindowListCreateImage");
    if (!create) {
        fprintf(stderr, "CGWindowListCreateImage missing\n");
        return 1;
    }
    CGRect rect = CGRectInfinite;
    if (argc < 3 || strcmp(argv[2], "-a") != 0) {
        CGDirectDisplayID ids[16];
        uint32_t n = 0;
        CGGetActiveDisplayList(16, ids, &n);
        int idx = argc >= 3 ? atoi(argv[2]) : 0;
        if (idx < 0 || (uint32_t)idx >= n) {
            fprintf(stderr, "no display %d (have %u)\n", idx, n);
            return 1;
        }
        rect = CGDisplayBounds(ids[idx]);
    }
    CGImageRef img = create(rect, 1 /* on screen only */, 0, 0);
    if (!img) {
        fprintf(stderr, "capture failed\n");
        return 1;
    }
    CFURLRef url = CFURLCreateFromFileSystemRepresentation(NULL, (const UInt8 *)argv[1], strlen(argv[1]), false);
    CGImageDestinationRef dst = CGImageDestinationCreateWithURL(url, CFSTR("public.png"), 1, NULL);
    CGImageDestinationAddImage(dst, img, NULL);
    bool ok = CGImageDestinationFinalize(dst);
    printf("%zux%zu\n", CGImageGetWidth(img), CGImageGetHeight(img));
    return ok ? 0 : 1;
}
