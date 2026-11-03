// Key press helper for the macOS end-to-end tests: posts one key with modifiers at the HID level,
// where a keyboard's presses arrive. System Events posts later in the path, and macOS treats such
// presses differently (an app may not take the focus in response). Usage: hidkey <keycode> [cosm]
//
// The modifiers are pressed and released as their own keys, as a keyboard does. Setting them
// only as flags on the key left the system believing Control and Option were still held, so
// everything typed afterwards arrived as Control-Option presses (a note typed after Control-
// Option-N never reached its box).
#include <ApplicationServices/ApplicationServices.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

static void post(CGEventSourceRef src, CGKeyCode code, bool down, CGEventFlags flags) {
    CGEventRef e = CGEventCreateKeyboardEvent(src, code, down);
    CGEventSetFlags(e, flags);
    CGEventPost(kCGHIDEventTap, e);
    CFRelease(e);
    usleep(15000);
}

int main(int argc, char **argv) {
    CGKeyCode code = (CGKeyCode)atoi(argv[1]);
    // Modifier keys and their flags: Control, Option, Shift, Command.
    struct { char c; CGKeyCode key; CGEventFlags flag; } mods[] = {
        {'c', 59, kCGEventFlagMaskControl},
        {'o', 58, kCGEventFlagMaskAlternate},
        {'s', 56, kCGEventFlagMaskShift},
        {'m', 55, kCGEventFlagMaskCommand},
    };
    const char *want = argc > 2 ? argv[2] : "";
    CGEventSourceRef src = CGEventSourceCreate(kCGEventSourceStateHIDSystemState);
    CGEventFlags held = 0;
    for (int i = 0; i < 4; i++) {
        if (strchr(want, mods[i].c)) {
            held |= mods[i].flag;
            post(src, mods[i].key, true, held);
        }
    }
    post(src, code, true, held);
    usleep(15000);
    post(src, code, false, held);
    for (int i = 3; i >= 0; i--) {
        if (strchr(want, mods[i].c)) {
            held &= ~mods[i].flag;
            post(src, mods[i].key, false, held);
        }
    }
    CFRelease(src);
    return 0;
}
