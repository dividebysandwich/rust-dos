# Which picture Indeo 4 shows for each packet

Age of Empires' films jumped back 0.7 s about once a second (#5749). They
hold bidirectional frames: each inter frame comes in the file ahead of the
two bidirectional frames that are shown before it, the first one inside
the key frame's packet. The question was which picture Intel's codec gives
after each packet, and which frames it makes each one from.

`iv41ord.c` lists a codec as `VIDC.IV41` in SYSTEM.INI, as a game's setup
does (Windows 98 SE has `ir41_32.ax`, but lists no IV41 driver), opens it
with ICOpen, and decodes packets to 24 bits with ICDecompress, with the
flags of the film's index. Before each call it fills the output with 55h.
It logs each packet's frame type and length, the call's answer and the
CRC-32 of the output. `unwritten` is the CRC of an output that the call
left alone. It does this with two codecs: Windows 98 SE's `ir41_32.ax`
(4.31.16.2), and the `IR41_32.DLL` (4.11.15.62) in `SAMPLER/EXTRAS` of the
game's CD. On rust-dos, whose MSVFW32.DLL has no ICOpenFunction, it opens
the built-in codec alone.

Each film plays in order from its start. Then come cases that skip, repeat
or damage packets of INTRO.AVI, whose packets 45 to 59 are one group: 45
is the key frame, 48, 51 and 54 are inter frames, 57 is a null frame (type
6), 58 and 59 are inter frames that no other frame is made from (type 4),
and the others are bidirectional (type 3).

## Running it

The films and pictures are the game's and stay out of the repository.
`films.py` takes them from the folder `GAME/AVI` of Age of Empires Gold
Edition's CD (the first 105 packets of INTRO.AVI, and 60 of LOGO1.AVI,
LOGO2.AVI and BAB1.AVI), and makes `MIX.PKT` from INTRO's group.

    python films.py AVI-FOLDER PACKETS
    sh build.sh
    rust-dos-lock shared --name indeo4-order -- \
        python tools/guest_probe.py --kind windows --image W98SE.img \
        --put IV41ORD.EXE='C:\X\IV41ORD.EXE' \
        --put IR41_32.DLL='C:\X\IR41_32.DLL' \
        --put PACKETS/INTRO.PKT='C:\X\INTRO.PKT' \
        --put PACKETS/LOGO1.PKT='C:\X\LOGO1.PKT' \
        --put PACKETS/LOGO2.PKT='C:\X\LOGO2.PKT' \
        --put PACKETS/BAB1.PKT='C:\X\BAB1.PKT' \
        --put PACKETS/MIX.PKT='C:\X\MIX.PKT' \
        --run 'C:\X\IV41ORD.EXE' --log 'C:\X\IV41ORD.TXT' --done done \
        --out results-win98se-86box.txt --work WORK --keep \
        --rust-dos RUST-DOS --rust-dos-out results-rust-dos.txt
    python pixels.py WORK

`python order.py LOG` names each picture by the packet of INTRO after
which the codec first gave it, and `python order.py LOG RUST-DOS`
compares the order of the pictures in two logs. `pixels.py` compares the
pictures themselves for INTRO's packets 75 to 104, two groups in which the
film moves, from the FRAMES.RAW that each machine's disk has after the run.

## What it shows

Both codecs do the same. They keep two references, the older and the newer
one:

- A key frame (type 0) becomes both, and is shown. The inter frame inside
  its packet becomes the newer one, and isn't shown: after 45 alone, the
  null frame 57 gives the picture that 48 gives in the film.
- An inter frame (type 2) of a film with bidirectional frames is made from
  the newer reference, which is shown and becomes the older one. The frame
  itself becomes the newer one. So 48 shows the frame from 45's packet, 51
  shows 48's frame and 54 shows 51's.
- The null frame 57 shows the newer reference, 54's frame, which becomes
  the older one too. A second null frame is refused, and so are the
  packets after it, up to a key frame.
- A bidirectional frame is made from both and shown. Once the null frame
  has shown the newer one, a bidirectional frame is refused.
- A type 4 frame is made from the older reference and shown, and the newer
  one is dropped: after 45 to 47 and 58, packet 48 shows 45's picture.
- A type 5 frame gives the picture before again and changes nothing.
- LOGO1.AVI has no bidirectional frames, and its inter frames lack the
  header's 3-bit field that is 2 in the other films' inter frames and 0 in
  their other frames. They show themselves.
- After a key frame without the inter frame in its packet (MIX's 17), an
  inter frame whose field is 2 gets the answer -100 and no picture. The
  frames after it are still made from it.
- After a damaged inter frame (MIX's 18), bidirectional frames are refused,
  and the next inter frame shows the reference that the damaged one was
  made from.

`results-pixels.txt` has the differences of rust-dos's pictures from those
of Windows 98 SE's `ir41_32.ax`. None is over 5, and the mean is the same
in bidirectional frames as in key frames, so the two differ only in how
they convert the colours. main at 5422d0396 (`results-pixels-main.txt`)
moved a bidirectional frame's chroma blocks by the first of the luma's two
vectors and left the second at 0, and its bidirectional frames differ by up
to 69. So Intel's codec moves those blocks by both of the luma's vectors.

A type 1 frame, here 45 with its type changed, was refused. None of the
films has one, so the probe doesn't show what a real one does.

Where Intel's codec refuses a packet, it writes nothing and answers 1
(ICERR_DONTDRAW) or -100. rust-dos answers 0 and gives the picture before
again, as for its other codecs. It does the same for a packet decoded with
ICDECOMPRESS_PREROLL, where Intel's codec answers 1 and writes nothing.
`order.py` leaves those differences out.

## Results

`results-win98se-86box.txt` is Windows 98 SE in 86Box 6.0, on
`guest_probe.py`'s standard machine. `results-rust-dos.txt` is rust-dos
with `src/win32/vfw/indeo4/mod.rs` as this folder's pull request left it.
`order.py` finds 4 of 610 packets that give another picture, the relabelled
type 1 frame and the three after it. With main at 5422d0396 it finds 75.
