// Drag helper for the macOS end-to-end tests: presses the left button at one point, drags to
// another in small steps (left-mouse-dragged events, as a real mouse or trackpad sends; cliclick
// sends plain moves) and lets go, at the HID level.
// Usage: hiddrag <x0> <y0> <x1> <y1> <milliseconds>
#include <ApplicationServices/ApplicationServices.h>
#include <stdlib.h>
#include <unistd.h>
static void post(CGEventSourceRef src, CGEventType type, double x, double y) {
    CGEventRef e = CGEventCreateMouseEvent(src, type, CGPointMake(x, y), kCGMouseButtonLeft);
    CGEventPost(kCGHIDEventTap, e);
    CFRelease(e);
}
int main(int argc, char **argv) {
    if (argc < 6) return 2;
    double x0 = atof(argv[1]), y0 = atof(argv[2]), x1 = atof(argv[3]), y1 = atof(argv[4]);
    int ms = atoi(argv[5]), steps = ms / 20;
    if (steps < 2) steps = 2;
    CGEventSourceRef src = CGEventSourceCreate(kCGEventSourceStateHIDSystemState);
    post(src, kCGEventMouseMoved, x0, y0);
    usleep(50000);
    post(src, kCGEventLeftMouseDown, x0, y0);
    usleep(80000);
    for (int i = 1; i <= steps; i++) {
        double t = (double)i / steps;
        post(src, kCGEventLeftMouseDragged, x0 + (x1 - x0) * t, y0 + (y1 - y0) * t);
        usleep(20000);
    }
    usleep(80000);
    post(src, kCGEventLeftMouseUp, x1, y1);
    return 0;
}
