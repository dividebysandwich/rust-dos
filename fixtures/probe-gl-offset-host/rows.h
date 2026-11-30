/* Made by rows.py: don't edit. */
static const ROW rows[] = {
    /* units above 0 */
    {GL_QUADS, GL_FILL, 1, 0, 40, 32767.25, 0, 0,
     8, 11, {32805, 32809, 32749, 32753}},
    /* units below 0 */
    {GL_QUADS, GL_FILL, 1, 0, -40, 32767.25, 0, 0,
     8, 11, {32725, 32729, 32765, 32769}},
    /* slope along x, both above 0 */
    {GL_QUADS, GL_FILL, 1, 4, 60, 32767.25, 10, 0,
     8, 11, {32950, 32954, 32834, 32838}},
    /* slope along y, both below 0 */
    {GL_QUADS, GL_FILL, 1, -4, -60, 32767.25, 0, 10,
     8, 11, {32780, 32784, 32880, 32884}},
    /* diagonal slope */
    {GL_QUADS, GL_FILL, 1, 10, 0, 32767.25, 6, 8,
     8, 11, {32988, 33012, 32898, 32902}},
    /* units past 16 bits, above 0 */
    {GL_QUADS, GL_FILL, 1, 0, 40000, 10000.25, 0, 0,
     8, 11, {49998, 50002, 9982, 9986}},
    /* units past 16 bits, below 0 */
    {GL_QUADS, GL_FILL, 1, 0, -40000, 50000.25, 0, 0,
     8, 11, {9998, 10002, 49998, 50002}},
    /* lines of a polygon, only FILL on */
    {GL_QUADS, GL_LINE, 1, 0, 40, 32767.25, 0, 0,
     8, 8, {32765, 32769, 32749, 32753}},
    /* lines of a polygon, only LINE on */
    {GL_QUADS, GL_LINE, 2, 0, 40, 32767.25, 0, 0,
     8, 8, {32805, 32809, 32765, 32769}},
    /* points of a polygon, only POINT on */
    {GL_QUADS, GL_POINT, 4, 0, 40, 32767.25, 0, 0,
     1, 8, {32805, 32809, 32765, 32769}},
    /* GL_LINES, all three on */
    {GL_LINES, GL_FILL, 7, 0, 40, 32767.25, 0, 0,
     8, 8, {32765, 32769, 32749, 32753}},
    /* control: every switch off */
    {GL_QUADS, GL_FILL, 0, 4, 40, 32767.25, 0, 0,
     8, 11, {32765, 32769, 32773, 32777}},
};
