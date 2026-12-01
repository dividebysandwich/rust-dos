"""check75.py list: the 73 runs of race-faults-3.md, a NAME and a TEST each.
check75.py OUTPUT NAME TEST: whether that run failed for its reason.

Every pattern has to match a whole line, and comes from reading the tests
and the patch, before any fault was built. Any other result is a stop."""
import re
import sys

NO_WAIT = [r"assertion `left == right` failed: the second job didn't wait"]
WAITED = [r"assertion `left == right` failed: the second job waited"]
QUEUED = [r" *left: Queued", r" *right: Meet"]
AUX = "a_depth_buffer_counts_only_where_it_is_used"
STATE = "a_changed_state_is_looked_at"
PASSES = "a_unit_that_passes_on_a_colour_reads_no_texels"
SENDS = "a_unit_that_sends_its_configuration_reads_no_texels"
TEXELS = "texel_ranges_are_never_smaller"
WRITTEN = "written_ranges_are_never_smaller"
AGAIN = "a_meeting_starts_the_record_again"
FB_WRITES = "a_texel_read_waits_for_earlier_frame_buffer_writes"
OVER = "a_job_over_its_own_texture_is_drawn_whole"
AFTER = "a_texture_right_after_the_buffer_does_not_wait"
WORDS = "words_for_another_buffer_are_a_job_of_their_own"


def wholes(left, right):
    return [r"assertion `left == right` failed: jobs drawn whole",
            r" *left: %d" % left, r" *right: %d" % right]


def message(text):
    return [r"assertion `left == right` failed: " + re.escape(text)]


def value(side, text):
    return r" *%s: %s" % (side, re.escape(text))


UNIT_1 = "(3145728, 3276800)"
RUNS = [
    ("texels-read", "a_texel_read_waits_for_an_earlier_draw", NO_WAIT),
    ("texels-drawn", "a_draw_waits_for_an_earlier_texel_read", NO_WAIT),
    ("no-depth", "a_texel_read_waits_for_an_earlier_depth_fill", NO_WAIT),
    ("no-depth", "a_depth_fill_waits_for_colour_under_it", NO_WAIT),
    ("pixels-unrecorded", FB_WRITES, NO_WAIT),
    ("pixels-from-record", FB_WRITES, wholes(1, 0)),
    ("own-texture", OVER, NO_WAIT),
    ("own-texture-meets", OVER, wholes(0, 1)),
    ("meet-textured", "draws_with_no_overlap_do_not_wait", WAITED),
    ("range-to-end", AFTER, WAITED),
    ("range-4k", AFTER, WAITED),
    ("unused-buffer", "an_unused_depth_buffer_does_not_wait", WAITED),
    ("unused-buffer", "rows_of_one_buffer_do_not_wait", WAITED),
    ("unused-buffer", AUX, message("0, 0")),
    ("any-memory", "separate_texture_memory_does_not_wait", WAITED),
    # Each read and draw is two triangles.
    ("keep-after-meeting", AGAIN, [value("left", "[0, 2, 10, 12, 12]")]),
    ("keep-after-bytes", AGAIN, [value("left", "[0, 1, 1, 2, 3]")]),
    ("join-gap", "a_full_record_meets_and_keeps_gaps", QUEUED),
    ("check-in-hand-over", "held_back_jobs_meet_when_they_are_released",
     [value("left", "0"), value("right", "1")]),
    ("panic-not-done", "a_meeting_goes_on_after_a_worker_panics",
     [value("left", "Err(Timeout)")]),
    ("unit-0", TEXELS, [value("left", "[]"), value("right", "[%s]" % UNIT_1)]),
    ("first-level", TEXELS, message("tLOD 200")),
    ("no-wrap", TEXELS, [value("left", "[(16711680, 16777216)]")]),
    ("span-only", TEXELS, [value("left", "[(0, 16777216)]")]),
    ("row-end", WRITTEN, [re.escape("(80000, 80400) for (80000, 80458) to (80000, 80500)")]),
    ("no-tile-rows", WRITTEN, [re.escape("(0, A000) for (0, 13080) to (0, 14000)")]),
    ("color-stride", WRITTEN, [re.escape("(80000, 80758) for (80000, 80458) to (80000, 80500)")]),
    ("pixels-one-range", WRITTEN,
     [r" *left: \[\(Buffer \{ base: 524288, .*\}, \(1048576, 3145730\)\)\]"]),
    ("same-base", "overlapping_buffers_wait", NO_WAIT),
    ("same-stride", "a_stride_change_waits", NO_WAIT),
    ("pixels-not-compared", "pixels_in_an_overlapping_buffer_wait", NO_WAIT),
    ("pixels-in-step", "pixels_out_of_step_are_drawn_whole", NO_WAIT),
    ("no-reach", "a_depth_buffer_narrower_than_the_reach_is_drawn_whole", NO_WAIT),
    ("no-own-depth", "colour_over_its_own_depth_is_drawn_whole", NO_WAIT),
    ("shared-only", "a_voodoo_graphics_waits_where_its_buffers_overlap", NO_WAIT),
    ("meet-on-change", "buffers_side_by_side_do_not_wait", WAITED),
    # Both words go out as one job, which is drawn whole (so it isn't in
    # the list), or is held back with both words.
    ("words-kept", WORDS, [value("left", "[]")]),
    ("words-kept-held", WORDS,
     [r" *left: \[\(\[Some\(Buffer \{ base: 1048576, .*\}\), None\], 2\)\]"]),
    ("ninth-left-out", "a_ninth_buffer_meets", QUEUED),
    ("no-tiled", "linear_and_tiled_rows_with_the_same_words_wait", NO_WAIT),
    ("state-own-rows", "a_later_triangle_in_the_same_state_waits", NO_WAIT),
    ("state-no-edge", "a_later_triangle_past_its_depth_rows_is_drawn_whole", NO_WAIT),
    ("one-worker-checks", "one_worker_does_not_meet",
     [value("left", "1"), value("right", "0")]),
    ("whole-rows-above", "a_job_drawn_whole_counts_the_same_pixels",
     [r" *left: Stats \{.*\}", r" *right: Stats \{.*\}"]),
    ("aux-no-planes", AUX, message("40000, 10")),
    ("aux-no-write", AUX, message("400, 0")),
    ("aux-read-only", AUX, message("400, 0")),
    ("aux-not-1", AUX, message("1")),
    ("aux-not-6", AUX, message("6")),
] + [
    ("state-" + name, STATE, [text])
    for name, text in [
        ("dest", "dest"), ("stride", "stride"), ("aux", "aux"),
        ("aux-stride", "aux_stride"), ("no-color", "colour writes"),
        ("no-depth", "depth writes"), ("clipping", "clipping"),
        ("left", "left"), ("right", "right"), ("low", "low"),
        ("high", "high"), ("mask", "mask"), ("mode", "mode"),
        ("lodmin", "lodmin"), ("lodmax", "lodmax"), ("lodmask", "lodmask"),
        ("lodoffset", "lodoffset"), ("wmask", "wmask"), ("hmask", "hmask"),
        ("registers", "dithering"),
    ]
] + [
    ("unit-0-mode", PASSES, [value("left", "(Queued, [])")]),
    ("unit-sends-both", SENDS, [value("left", "(Queued, [])")]),
    ("unit-1-only", PASSES, [value("left", "(Queued, [%s])" % UNIT_1), value("right", "(Alone, [])")]),
    ("unit-1-only", SENDS, [value("left", "(Queued, [%s])" % UNIT_1), value("right", "(Alone, [])")]),
]
assert (len(RUNS), len({run[0] for run in RUNS})) == (73, 69)
assert len({run[1] for run in RUNS}) == 36
assert len({run[:2] for run in RUNS}) == 73


def main():
    if sys.argv[1:] == ["list"]:
        # LF, so that bash reads the names as they are.
        sys.stdout.reconfigure(newline="\n")
        for name, test, _ in RUNS:
            print(name, test)
        return
    output, name, test = sys.argv[1:]
    [patterns] = [run[2] for run in RUNS if run[:2] == (name, test)]
    with open(output, encoding="utf-8", errors="replace") as file:
        lines = [line.rstrip("\r\n") for line in file]
    wanted = [
        r"running 1 test",
        re.escape('fault: "%s"' % name),
        # The name of a test can be on the same line, in front.
        r".*fault reached: " + re.escape(name),
        r"test result: FAILED\. 0 passed; 1 failed; .*",
    ] + patterns
    missing = [p for p in wanted if not any(re.fullmatch(p, line) for line in lines)]
    # The first line can have the test's name in front too.
    if wanted[1] in missing and any(line.endswith('fault: "%s"' % name) for line in lines):
        missing.remove(wanted[1])
    # One failure: a panic in the test, with no other assertion before it.
    asserts = [line for line in lines if line.startswith("assertion ")]
    if len(asserts) > 1:
        missing.append("only one assertion: %s" % asserts)
    print(name, test, "fails as expected" if not missing else "DIFFERS: %s" % missing)
    sys.exit(1 if missing else 0)


main()
