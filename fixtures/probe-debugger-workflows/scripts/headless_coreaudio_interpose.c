#include <string.h>

extern int SDL_setenv(const char *name, const char *value, int overwrite);

static int measured_audio_setenv(const char *name, const char *value, int overwrite) {
    if (name && value && strcmp(name, "SDL_AUDIODRIVER") == 0 &&
        strcmp(value, "dummy") == 0) {
        value = "coreaudio";
    }
    return SDL_setenv(name, value, overwrite);
}

__attribute__((used))
static struct {
    const void *replacement;
    const void *replacee;
} interpose_sdl_setenv __attribute__((section("__DATA,__interpose"))) = {
    (const void *)measured_audio_setenv,
    (const void *)SDL_setenv,
};
