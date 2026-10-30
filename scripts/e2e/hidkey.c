// Key press helper for the macOS end-to-end tests: posts one key with modifiers at the HID level,
// where a keyboard's presses arrive. System Events posts later in the path, and macOS treats such
// presses differently (an app may not take the focus in response). Usage: hidkey <keycode> [cosm]
#include <ApplicationServices/ApplicationServices.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
int main(int argc, char **argv) {
    CGKeyCode code = (CGKeyCode)atoi(argv[1]);
    CGEventFlags f = 0;
    for (char *p = argc > 2 ? argv[2] : ""; *p; p++) {
        if (*p == 'c') f |= kCGEventFlagMaskControl;
        if (*p == 'o') f |= kCGEventFlagMaskAlternate;
        if (*p == 's') f |= kCGEventFlagMaskShift;
        if (*p == 'm') f |= kCGEventFlagMaskCommand;
    }
    CGEventSourceRef src = CGEventSourceCreate(kCGEventSourceStateHIDSystemState);
    CGEventRef down = CGEventCreateKeyboardEvent(src, code, true);
    CGEventRef up = CGEventCreateKeyboardEvent(src, code, false);
    CGEventSetFlags(down, f);
    CGEventSetFlags(up, f);
    CGEventPost(kCGHIDEventTap, down);
    usleep(30000);
    CGEventPost(kCGHIDEventTap, up);
    return 0;
}
