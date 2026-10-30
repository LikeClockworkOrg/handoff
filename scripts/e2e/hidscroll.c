// Scroll helper for the macOS end-to-end tests: posts scroll-wheel events at the HID level, where
// a mouse's or trackpad's scrolling arrives. Usage: hidscroll <points per event> <events>
// (negative points scroll down, towards the end of the page), 30 ms apart.
#include <ApplicationServices/ApplicationServices.h>
#include <stdlib.h>
#include <unistd.h>
int main(int argc, char **argv) {
    int32_t points = argc > 1 ? atoi(argv[1]) : -100;
    int n = argc > 2 ? atoi(argv[2]) : 10;
    CGEventSourceRef src = CGEventSourceCreate(kCGEventSourceStateHIDSystemState);
    for (int i = 0; i < n; i++) {
        CGEventRef e = CGEventCreateScrollWheelEvent(src, kCGScrollEventUnitPixel, 1, points);
        CGEventPost(kCGHIDEventTap, e);
        CFRelease(e);
        usleep(30000);
    }
    return 0;
}
