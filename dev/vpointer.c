// Injects pointer input into a wlroots compositor through wlr-virtual-pointer, because the
// headless seat has no pointer device and wlrctl is not packaged for Arch.
// Usage: vpointer <WIDTHxHEIGHT> [move X Y | click | middleclick | rightclick | scroll CLICKS | wait MS]...
// WIDTHxHEIGHT is the output size in device pixels, so X Y are the pixels of a grim screenshot.
// The clicks and the wheel act where the pointer was last moved to. Positive CLICKS scroll down,
// as a wheel turned towards the user does.
#include <linux/input-event-codes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <wayland-client.h>
#include "wlr-virtual-pointer-unstable-v1-client-protocol.h"

#define WHEEL_CLICK_DISTANCE 15

static struct zwlr_virtual_pointer_manager_v1 *manager;

static void on_global(void *data, struct wl_registry *registry, uint32_t name, const char *interface, uint32_t version) {
    if (strcmp(interface, zwlr_virtual_pointer_manager_v1_interface.name) == 0)
        manager = wl_registry_bind(registry, name, &zwlr_virtual_pointer_manager_v1_interface, 1);
}

static void on_global_remove(void *data, struct wl_registry *registry, uint32_t name) {}

static const struct wl_registry_listener registry_listener = {on_global, on_global_remove};

// The button a click command presses, or 0 for an argument that is no click.
static uint32_t button_of(const char *command) {
    if (strcmp(command, "click") == 0) return BTN_LEFT;
    if (strcmp(command, "middleclick") == 0) return BTN_MIDDLE;
    if (strcmp(command, "rightclick") == 0) return BTN_RIGHT;
    return 0;
}

int main(int argc, char **argv) {
    uint32_t width, height, button, time = 0;
    if (argc < 2 || sscanf(argv[1], "%ux%u", &width, &height) != 2) {
        fprintf(stderr, "usage: vpointer <WIDTHxHEIGHT> [move X Y | click | middleclick | rightclick | scroll CLICKS | wait MS]...\n");
        return 2;
    }
    struct wl_display *display = wl_display_connect(NULL);
    if (!display) {
        fprintf(stderr, "vpointer: no Wayland display\n");
        return 1;
    }
    wl_registry_add_listener(wl_display_get_registry(display), &registry_listener, NULL);
    wl_display_roundtrip(display);
    if (!manager) {
        fprintf(stderr, "vpointer: compositor has no zwlr_virtual_pointer_manager_v1\n");
        return 1;
    }
    struct zwlr_virtual_pointer_v1 *pointer = zwlr_virtual_pointer_manager_v1_create_virtual_pointer(manager, NULL);

    for (int i = 2; i < argc; i++) {
        time += 10;
        if (strcmp(argv[i], "move") == 0 && i + 2 < argc) {
            zwlr_virtual_pointer_v1_motion_absolute(pointer, time, atoi(argv[i + 1]), atoi(argv[i + 2]), width, height);
            i += 2;
        } else if ((button = button_of(argv[i])) != 0) {
            zwlr_virtual_pointer_v1_button(pointer, time, button, WL_POINTER_BUTTON_STATE_PRESSED);
            zwlr_virtual_pointer_v1_frame(pointer);
            wl_display_roundtrip(display);
            usleep(50 * 1000);
            zwlr_virtual_pointer_v1_button(pointer, time + 50, button, WL_POINTER_BUTTON_STATE_RELEASED);
        } else if (strcmp(argv[i], "scroll") == 0 && i + 1 < argc) {
            int clicks = atoi(argv[++i]);
            zwlr_virtual_pointer_v1_axis_source(pointer, WL_POINTER_AXIS_SOURCE_WHEEL);
            zwlr_virtual_pointer_v1_axis_discrete(pointer, time, WL_POINTER_AXIS_VERTICAL_SCROLL,
                                                  wl_fixed_from_int(clicks * WHEEL_CLICK_DISTANCE), clicks);
        } else if (strcmp(argv[i], "wait") == 0 && i + 1 < argc) {
            wl_display_roundtrip(display);
            usleep(atoi(argv[++i]) * 1000);
            continue;
        } else {
            fprintf(stderr, "vpointer: bad argument %s\n", argv[i]);
            return 2;
        }
        zwlr_virtual_pointer_v1_frame(pointer);
        wl_display_roundtrip(display);
    }
    return 0;
}
