"""Loads the libretro core as a frontend does, with dlopen, and runs a
DOS program in it: `load_core.py CORE PROGRAM` (smoke.sh).

The core's own tests (libretro/tests) link it as a library, which shows
nothing about whether musl's loader takes it."""

import ctypes
import sys
import tempfile

GET_SYSTEM_DIRECTORY = 9
SET_PIXEL_FORMAT = 10
GET_SAVE_DIRECTORY = 31
FRAMES = 120

ENVIRONMENT = ctypes.CFUNCTYPE(ctypes.c_bool, ctypes.c_uint, ctypes.c_void_p)
VIDEO = ctypes.CFUNCTYPE(
    None, ctypes.c_void_p, ctypes.c_uint, ctypes.c_uint, ctypes.c_size_t
)
AUDIO_BATCH = ctypes.CFUNCTYPE(ctypes.c_size_t, ctypes.c_void_p, ctypes.c_size_t)
INPUT_POLL = ctypes.CFUNCTYPE(None)
INPUT_STATE = ctypes.CFUNCTYPE(ctypes.c_int16, *[ctypes.c_uint] * 4)


class GameInfo(ctypes.Structure):
    _fields_ = [
        ("path", ctypes.c_char_p),
        ("data", ctypes.c_void_p),
        ("size", ctypes.c_size_t),
        ("meta", ctypes.c_char_p),
    ]


def main(core_path, program):
    folder = ctypes.c_char_p(tempfile.mkdtemp().encode())
    pictures = set()
    sound = [0]

    def environment(command, data):
        if command in (GET_SYSTEM_DIRECTORY, GET_SAVE_DIRECTORY):
            ctypes.cast(data, ctypes.POINTER(ctypes.c_char_p))[0] = folder
            return True
        return command == SET_PIXEL_FORMAT

    def video(data, _width, height, pitch):
        if data:
            pictures.add(ctypes.string_at(data, height * pitch))

    def audio_batch(_data, frames):
        sound[0] += frames
        return frames

    # Kept in a list, as the core calls them until the end.
    callbacks = [
        ("environment", ENVIRONMENT(environment)),
        ("video_refresh", VIDEO(video)),
        ("audio_sample_batch", AUDIO_BATCH(audio_batch)),
        ("input_poll", INPUT_POLL(lambda: None)),
        ("input_state", INPUT_STATE(lambda *_: 0)),
    ]
    core = ctypes.CDLL(core_path)
    for name, callback in callbacks:
        getattr(core, f"retro_set_{name}")(callback)
    core.retro_load_game.restype = ctypes.c_bool
    core.retro_init()
    game = GameInfo(path=program.encode())
    if not core.retro_load_game(ctypes.byref(game)):
        sys.exit("load_core: the core didn't load the program")
    for _ in range(FRAMES):
        core.retro_run()
    core.retro_unload_game()
    core.retro_deinit()
    print(f"load_core: {len(pictures)} pictures, {sound[0]} sound frames")
    # A black screen alone is one picture: the prompt makes more. Whether
    # the program ran shows in what it wrote, which smoke.sh checks.
    if len(pictures) < 2 or not sound[0]:
        sys.exit("load_core: the core drew nothing or played nothing")


main(*sys.argv[1:])
