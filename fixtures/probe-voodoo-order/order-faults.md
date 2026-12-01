# The 73 fault runs

One row for each run of `order-faults.patch`, in the order they ran:
the fault's name, its test in `src/voodoo/workers/order_tests.rs` and
what that run's output has to have. The README says how to run them.

**The rows are from the table in `check75.py`, the checker of these
runs.** Each pattern is a Python regular expression that has to match a
whole line of the output. Many name only the assertion's message or one
of its two values, and `.*` matches any text. `check75.py` also needs
the lines that the README lists, in every run.

| Fault | Test | Lines that the output has to have |
|---|---|---|
| `texels-read` | `a_texel_read_waits_for_an_earlier_draw` | `` assertion `left == right` failed: the second job didn't wait `` |
| `texels-drawn` | `a_draw_waits_for_an_earlier_texel_read` | `` assertion `left == right` failed: the second job didn't wait `` |
| `no-depth` | `a_texel_read_waits_for_an_earlier_depth_fill` | `` assertion `left == right` failed: the second job didn't wait `` |
| `no-depth` | `a_depth_fill_waits_for_colour_under_it` | `` assertion `left == right` failed: the second job didn't wait `` |
| `pixels-unrecorded` | `a_texel_read_waits_for_earlier_frame_buffer_writes` | `` assertion `left == right` failed: the second job didn't wait `` |
| `pixels-from-record` | `a_texel_read_waits_for_earlier_frame_buffer_writes` | `` assertion `left == right` failed: jobs drawn whole ``, ` *left: 1`, ` *right: 0` |
| `own-texture` | `a_job_over_its_own_texture_is_drawn_whole` | `` assertion `left == right` failed: the second job didn't wait `` |
| `own-texture-meets` | `a_job_over_its_own_texture_is_drawn_whole` | `` assertion `left == right` failed: jobs drawn whole ``, ` *left: 0`, ` *right: 1` |
| `meet-textured` | `draws_with_no_overlap_do_not_wait` | `` assertion `left == right` failed: the second job waited `` |
| `range-to-end` | `a_texture_right_after_the_buffer_does_not_wait` | `` assertion `left == right` failed: the second job waited `` |
| `range-4k` | `a_texture_right_after_the_buffer_does_not_wait` | `` assertion `left == right` failed: the second job waited `` |
| `unused-buffer` | `an_unused_depth_buffer_does_not_wait` | `` assertion `left == right` failed: the second job waited `` |
| `unused-buffer` | `rows_of_one_buffer_do_not_wait` | `` assertion `left == right` failed: the second job waited `` |
| `unused-buffer` | `a_depth_buffer_counts_only_where_it_is_used` | `` assertion `left == right` failed: 0,\ 0 `` |
| `any-memory` | `separate_texture_memory_does_not_wait` | `` assertion `left == right` failed: the second job waited `` |
| `keep-after-meeting` | `a_meeting_starts_the_record_again` | ` *left: \[0,\ 2,\ 10,\ 12,\ 12\]` |
| `keep-after-bytes` | `a_meeting_starts_the_record_again` | ` *left: \[0,\ 1,\ 1,\ 2,\ 3\]` |
| `join-gap` | `a_full_record_meets_and_keeps_gaps` | ` *left: Queued`, ` *right: Meet` |
| `check-in-hand-over` | `held_back_jobs_meet_when_they_are_released` | ` *left: 0`, ` *right: 1` |
| `panic-not-done` | `a_meeting_goes_on_after_a_worker_panics` | ` *left: Err\(Timeout\)` |
| `unit-0` | `texel_ranges_are_never_smaller` | ` *left: \[\]`, ` *right: \[\(3145728,\ 3276800\)\]` |
| `first-level` | `texel_ranges_are_never_smaller` | `` assertion `left == right` failed: tLOD\ 200 `` |
| `no-wrap` | `texel_ranges_are_never_smaller` | ` *left: \[\(16711680,\ 16777216\)\]` |
| `span-only` | `texel_ranges_are_never_smaller` | ` *left: \[\(0,\ 16777216\)\]` |
| `row-end` | `written_ranges_are_never_smaller` | `\(80000,\ 80400\)\ for\ \(80000,\ 80458\)\ to\ \(80000,\ 80500\)` |
| `no-tile-rows` | `written_ranges_are_never_smaller` | `\(0,\ A000\)\ for\ \(0,\ 13080\)\ to\ \(0,\ 14000\)` |
| `color-stride` | `written_ranges_are_never_smaller` | `\(80000,\ 80758\)\ for\ \(80000,\ 80458\)\ to\ \(80000,\ 80500\)` |
| `pixels-one-range` | `written_ranges_are_never_smaller` | ` *left: \[\(Buffer \{ base: 524288, .*\}, \(1048576, 3145730\)\)\]` |
| `same-base` | `overlapping_buffers_wait` | `` assertion `left == right` failed: the second job didn't wait `` |
| `same-stride` | `a_stride_change_waits` | `` assertion `left == right` failed: the second job didn't wait `` |
| `pixels-not-compared` | `pixels_in_an_overlapping_buffer_wait` | `` assertion `left == right` failed: the second job didn't wait `` |
| `pixels-in-step` | `pixels_out_of_step_are_drawn_whole` | `` assertion `left == right` failed: the second job didn't wait `` |
| `no-reach` | `a_depth_buffer_narrower_than_the_reach_is_drawn_whole` | `` assertion `left == right` failed: the second job didn't wait `` |
| `no-own-depth` | `colour_over_its_own_depth_is_drawn_whole` | `` assertion `left == right` failed: the second job didn't wait `` |
| `shared-only` | `a_voodoo_graphics_waits_where_its_buffers_overlap` | `` assertion `left == right` failed: the second job didn't wait `` |
| `meet-on-change` | `buffers_side_by_side_do_not_wait` | `` assertion `left == right` failed: the second job waited `` |
| `words-kept` | `words_for_another_buffer_are_a_job_of_their_own` | ` *left: \[\]` |
| `words-kept-held` | `words_for_another_buffer_are_a_job_of_their_own` | ` *left: \[\(\[Some\(Buffer \{ base: 1048576, .*\}\), None\], 2\)\]` |
| `ninth-left-out` | `a_ninth_buffer_meets` | ` *left: Queued`, ` *right: Meet` |
| `no-tiled` | `linear_and_tiled_rows_with_the_same_words_wait` | `` assertion `left == right` failed: the second job didn't wait `` |
| `state-own-rows` | `a_later_triangle_in_the_same_state_waits` | `` assertion `left == right` failed: the second job didn't wait `` |
| `state-no-edge` | `a_later_triangle_past_its_depth_rows_is_drawn_whole` | `` assertion `left == right` failed: the second job didn't wait `` |
| `one-worker-checks` | `one_worker_does_not_meet` | ` *left: 1`, ` *right: 0` |
| `whole-rows-above` | `a_job_drawn_whole_counts_the_same_pixels` | ` *left: Stats \{.*\}`, ` *right: Stats \{.*\}` |
| `aux-no-planes` | `a_depth_buffer_counts_only_where_it_is_used` | `` assertion `left == right` failed: 40000,\ 10 `` |
| `aux-no-write` | `a_depth_buffer_counts_only_where_it_is_used` | `` assertion `left == right` failed: 400,\ 0 `` |
| `aux-read-only` | `a_depth_buffer_counts_only_where_it_is_used` | `` assertion `left == right` failed: 400,\ 0 `` |
| `aux-not-1` | `a_depth_buffer_counts_only_where_it_is_used` | `` assertion `left == right` failed: 1 `` |
| `aux-not-6` | `a_depth_buffer_counts_only_where_it_is_used` | `` assertion `left == right` failed: 6 `` |
| `state-dest` | `a_changed_state_is_looked_at` | `dest` |
| `state-stride` | `a_changed_state_is_looked_at` | `stride` |
| `state-aux` | `a_changed_state_is_looked_at` | `aux` |
| `state-aux-stride` | `a_changed_state_is_looked_at` | `aux_stride` |
| `state-no-color` | `a_changed_state_is_looked_at` | `colour writes` |
| `state-no-depth` | `a_changed_state_is_looked_at` | `depth writes` |
| `state-clipping` | `a_changed_state_is_looked_at` | `clipping` |
| `state-left` | `a_changed_state_is_looked_at` | `left` |
| `state-right` | `a_changed_state_is_looked_at` | `right` |
| `state-low` | `a_changed_state_is_looked_at` | `low` |
| `state-high` | `a_changed_state_is_looked_at` | `high` |
| `state-mask` | `a_changed_state_is_looked_at` | `mask` |
| `state-mode` | `a_changed_state_is_looked_at` | `mode` |
| `state-lodmin` | `a_changed_state_is_looked_at` | `lodmin` |
| `state-lodmax` | `a_changed_state_is_looked_at` | `lodmax` |
| `state-lodmask` | `a_changed_state_is_looked_at` | `lodmask` |
| `state-lodoffset` | `a_changed_state_is_looked_at` | `lodoffset` |
| `state-wmask` | `a_changed_state_is_looked_at` | `wmask` |
| `state-hmask` | `a_changed_state_is_looked_at` | `hmask` |
| `state-registers` | `a_changed_state_is_looked_at` | `dithering` |
| `unit-0-mode` | `a_unit_that_passes_on_a_colour_reads_no_texels` | ` *left: \(Queued,\ \[\]\)` |
| `unit-sends-both` | `a_unit_that_sends_its_configuration_reads_no_texels` | ` *left: \(Queued,\ \[\]\)` |
| `unit-1-only` | `a_unit_that_passes_on_a_colour_reads_no_texels` | ` *left: \(Queued,\ \[\(3145728,\ 3276800\)\]\)`, ` *right: \(Alone,\ \[\]\)` |
| `unit-1-only` | `a_unit_that_sends_its_configuration_reads_no_texels` | ` *left: \(Queued,\ \[\(3145728,\ 3276800\)\]\)`, ` *right: \(Alone,\ \[\]\)` |
