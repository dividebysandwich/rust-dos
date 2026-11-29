# The third program's rules, for its levels only

This is a summary, written after the run, of what the third program's
plan says about the depth bias levels. The plan itself was fixed before
the run. Most of it is about which W the driver sends, and that isn't
here (#2420).

## Cases

`cases_p.py` has all 33 cases in 9 scenes ("blocks"). Each case is drawn
with ZBIAS 0 and then 2, so there are 66 triangles. Each triangle has its
own place and marker colour. All of them are opaque, with LESSEQUAL and
depth write on, and by W except for three cases of block 7.

| Block | Cases | What differs |
| --- | ---: | --- |
| 0 | 3 | no projection has been set |
| 1 to 4 | 5, 4, 4, 4 | one projection each, with screen vertices. Some of their z and rhw fit it and some don't |
| 5 | 4 | the projection changes inside the scene |
| 6 | 2 | Direct3D transforms the vertices |
| 7 | 6 | fog off, vertex fog and table fog, by W and then by Z |
| 8 | 1 | block 1's projection again |

## Controls

If one of these fails, nothing from the run is used:

1. The image runs twice, first with the log and then without it. The
   instruction counts, emulated times, pictures and triangle counts have
   to be equal at each stop, and `V3Z.TXT` byte for byte.
2. Block 1's near and far triangles have exactly the second program's z
   and W bits in the same order, the levels 0 and -4, and fbzMode
   00010E79.
3. Each marker is in the log exactly once. No call fails, except that the
   depth buffer's lock may. Every matrix and ZBIAS reads back as it was
   set.
4. The driver, the HAL's GUID and the Windows version are the same as in
   the first run. The device reports WBUFFER and ZBIAS, and its only
   depth format has 16 bits. DirectX 7 isn't read by the program: it
   comes from the image and the interfaces that the program gets.

A further control compared block 8's triangle with block 1's. If it had
failed, that would have left only the question about W unsettled.

## The level

In every case, the level has to be -2 * ZBIAS, with the bias on and its
source bit off. The rest of the triangle's registers have to be the same
for the two ZBIAS values, if its W is finite or it's drawn by Z. Where W
isn't finite, other differences are only listed. So are startZ, startW
and their gradients for the triangles that Direct3D transforms, because
the two are in different places on the screen. Any other result is
UNCLEAR, and then the fix doesn't go on.

The levels count where W is NaN too, but they're reported apart.
