# ZBIAS in W mode, with a perspective projection (issue #2401)

Written before this probe's code, its build and its runs, and after the
first measurement (RULES.md). That one gave Z mode's answer: level = -2
* ZBIAS at the values tried. Its W cases had NaN as the vertices' w, at
bias 0 too, and their levels are NOT used for anything.

RULES.md still holds (set-up, markers, controls, outcomes), except for
what's below.

## The probe (v3w.c)

- v3z.c with a projection matrix, set before any other state: near 1,
  far 100, and the usual Direct3D form (_11 = _22 = 1, _33 = q = 100/99,
  _34 = 1, _43 = -q, the rest 0). World and view stay as they are. The
  SetTransform call's return code is recorded, and the matrix is read
  back. A failed call, or other values, means no result.
- The vertices are still transformed (XYZRHW), and their z and rhw agree
  with that projection: rhw = 1/w and z = q * (1 - 1/w). A triangle's
  three w are different: 2, 2.5 and 3 ("near"), or 20, 25 and 30
  ("far"). The triangles all have the same shape and whole-pixel
  positions, so a depth has the same gradients in each case.
- W mode: "opaque" and "blend", both depths. Z mode: one case, "opaque"
  and "near". Each has ZBIAS 0, 1, 2, 16 and 17 (order A), then 17, 0,
  16, 2 and 1 (order B). 17 is outside the documented range and judged
  apart. That's 50 triangles. Nothing else outside 0 to 16 is tried.

## Checks

- CHECK W FIRST, at every bias 0 of W mode, and both orders: each
  vertex's wb is finite and above 0, the three differ, and the near
  triangles' differ from the far ones'. startW, dW/dX and dW/dY aren't
  the value that a failed conversion gives (-2^63). If any of this fails,
  W's results DON'T COUNT: stop.
- Not required, only reported: wb divided by the rhw that the probe
  passed, for each vertex. One number for all fits "wb is rhw times a
  scale", and nothing follows from another pattern.
- CONTROL 1 (the log on or off) and CONTROL 2 (orders A and B), as before.
- Markers, failed calls: as before.

## Outcomes

- W: RULES.md's outcomes, with "the depth values" being the vertices' z
  and wb, startZ, startW and their gradients. LINEAR with k = 2 and no
  other register changed is "as clear as Z". Anything else isn't.
- Z with the projection: the levels have to be -2 * ZBIAS again, and
  fbzMode the same as in the first run's opaque cases (00010E71). If
  not, the projection (or the different z) changes Z's mapping: UNCLEAR,
  stop.
- Values 3 to 15 except 8, and anything above 17 except what the first
  run tried in Z mode, aren't measured. LINEAR describes the tried
  values. Using the formula between them is a choice, and it's said so.
- In W mode, 8 isn't tried. Neither is anything outside 0 to 17.
