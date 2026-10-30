// Prints whether the calling terminal is trusted for Accessibility (needed to post synthetic
// clicks and keys and to read UI elements); with --prompt, asks macOS to show the grant dialog.
#include <ApplicationServices/ApplicationServices.h>
#include <stdio.h>
#include <string.h>

int main(int argc, char **argv) {
    bool prompt = argc > 1 && strcmp(argv[1], "--prompt") == 0;
    const void *keys[] = {kAXTrustedCheckOptionPrompt};
    const void *vals[] = {prompt ? kCFBooleanTrue : kCFBooleanFalse};
    CFDictionaryRef opts = CFDictionaryCreate(NULL, keys, vals, 1, &kCFTypeDictionaryKeyCallBacks,
                                              &kCFTypeDictionaryValueCallBacks);
    bool trusted = AXIsProcessTrustedWithOptions(opts);
    printf("%s\n", trusted ? "trusted" : "not-trusted");
    return trusted ? 0 : 1;
}
