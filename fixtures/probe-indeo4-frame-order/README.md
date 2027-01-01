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
It logs each packet's frame type, the 3-bit field of its header that says
that it is sent ahead (9 for none), its length, the call's answer and the
CRC-32 of the output. `unwritten` is the CRC of an output that the call
left alone. It does this with three codecs: the 4.41.16.2 that the game
installs (`GAME/SYSTEM/INDEO/IR41_32.AX` on its CD), Windows 98 SE's
4.31.16.2, and the 4.11.15.62 of `SAMPLER/EXTRAS/IR41_32.DLL`. On rust-dos
it opens the built-in codec.

Five films play in order from their starts. Then come the cases that the
list in `iv41ord.c` names: packets skipped, repeated, damaged or changed,
ICDecompressEx, an output of 16 bits, preroll, null frame flags,
ICDecompressEnd between frames, and DrawDibDraw. INTRO's packets 45 to 59
are one group: 45 is the key frame, 48, 51 and 54 are inter frames, 57 is a
null frame (type 6), 58 and 59 are inter frames that no other frame is made
from (type 4), and the others are bidirectional (type 3).

## Running it

The films and pictures are the games' and stay out of the repository.
`films.py` takes the first 105 packets of INTRO.AVI and 60 of LOGO1.AVI,
LOGO2.AVI and BAB1.AVI from `GAME/AVI` of Age of Empires Gold Edition's CD,
and 60 of WONDER00.AVI from `CIV2/VIDEO` of Civilization II: Multiplayer
Gold Edition's, which has type 1 frames. It makes `MIX.PKT` from INTRO's.

    python films.py AOE-AVI-FOLDER CIV2-VIDEO-FOLDER PACKETS
    sh build.sh
    rust-dos-lock shared --name indeo4-order -- \
        python tools/guest_probe.py --kind windows --image W98SE.img \
        --put IV41ORD.EXE='C:\X\IV41ORD.EXE' \
        --put IR41_32.DLL='C:\X\IR41_32.DLL' \
        --put IR41_32.AX='C:\X\GAME41.AX' \
        --put PACKETS/INTRO.PKT='C:\X\INTRO.PKT' \
        --put PACKETS/LOGO1.PKT='C:\X\LOGO1.PKT' \
        --put PACKETS/LOGO2.PKT='C:\X\LOGO2.PKT' \
        --put PACKETS/BAB1.PKT='C:\X\BAB1.PKT' \
        --put PACKETS/WONDER00.PKT='C:\X\WONDER00.PKT' \
        --put PACKETS/MIX.PKT='C:\X\MIX.PKT' \
        --run 'C:\X\IV41ORD.EXE' --log 'C:\X\IV41ORD.TXT' --done done \
        --out results-win98se-86box.txt --work WORK --keep \
        --rust-dos RUST-DOS --rust-dos-out results-rust-dos.txt
    python pixels.py WORK

`python order.py LOG` names each picture by the packet of INTRO after
which the codec first gave it, and `python order.py LOG RUST-DOS` compares
the order of the pictures, and the answers, in two logs. `pixels.py`
compares the pictures themselves, from the PICTURES.RAW that each machine's
disk has after the run: every picture of every case that the 4.41.16.2
codec gave.

## What it shows

The three codecs agree, but for what "Where the codecs differ" below says.
They keep two references, the older and the newer one:

- A key frame (type 0) becomes both, and is shown. The inter frame inside
  its packet becomes the newer one, and isn't shown: after 45 alone, the
  null frame 57 gives the picture that 48 gives in the film.
- An inter frame (type 2) whose field isn't 0 is sent ahead. It is made
  from the newer reference, which is shown and becomes the older one. The
  frame itself becomes the newer one. So 48 shows the frame from 45's
  packet, and 51 shows 48's. The films have only 2 in the field, and
  MIX's 20 has 1.
- An inter frame whose field is 0 or that has none is made from the older
  reference, becomes both and is shown. MIX's 19 and 21 show it: after the
  key frame 45, they are made from its picture and not from the one of the
  frame in its packet, and the bidirectional frame 4 is refused after them.
  LOGO1's and WONDER00's inter frames have no field.
- The null frame 57 shows the newer reference, which becomes the older one
  too. When they are the same already, as after a second null frame, it is
  refused, and so are the packets after it, up to a key frame.
- A bidirectional frame is made from both and shown. It is refused when
  they are the same.
- A type 4 frame is made from the older reference and shown, and the newer
  one is dropped: after 45 to 47 and 58, packet 48 shows 45's picture.
- A type 5 frame gives the picture before again and changes nothing. It is
  refused once a null frame has lost the references.
- WONDER00's type 1 frames go as inter frames without the field do. Its
  references are always the same, so they don't show which one a type 1
  frame is made from. But after a type 1 frame that fails (33 to 35), the
  references are what a failed inter frame with the same field leaves.
- After a key frame without the inter frame in its packet (MIX's 17), every
  inter frame sent ahead gets the answer -100 and no picture, up to the
  next key frame. The frames after it are still made from it.

Damaged packets, as far as the cases go:

- A key frame with a damaged body leaves nothing: the packets after it are
  refused, up to a key frame. One without a start code changes nothing.
- After a damaged inter frame that was sent ahead, the reference it was
  made from is both, so bidirectional frames are refused and the next one
  sent ahead shows it. That holds for one that wasn't sent ahead too (32),
  which is made from the older one.
- A damaged type 4 frame drops the newer reference. A bidirectional frame
  that fails changes nothing (30 and 37). At the damaged one, 25, all three
  codecs crash.
- A frame of another picture size that isn't a key frame gets -201 and
  changes nothing. After a key frame of another size than the program's
  format (36), every frame gets -201. rust-dos takes that to last up to the
  next key frame, which the probe doesn't show.
- A key frame shows although its version string doesn't end, or the inter
  frame in its packet is damaged. In the second case the next inter frame
  sent ahead shows the key frame again.

The answers: 0 with a picture, 1 (ICERR_DONTDRAW) for a refused packet,
-100 for one that fails and for an empty one, which has no start code, and
-201 for another picture size. With an answer other than 0 the codec writes
nothing. A packet decoded with ICDECOMPRESS_PREROLL gets 1 and isn't
written either, but the packets after it are made from it, and one that
fails keeps its -100. ICDecompressEnd and Begin between two packets change
nothing. With ICDECOMPRESS_NULLFRAME, and with a biSizeImage of 0, the codec
decodes the packet that is there.

DrawDibDraw gives TRUE and draws nothing for a refused packet, and gives
FALSE and draws nothing for one that fails or is empty. AVIStreamGetFrame
and the MCI player weren't probed.

`results-pixels.txt` has the differences of rust-dos's pictures from those
of the 4.41.16.2 codec. None is over 5 of 255, and the means are the same in
all frame types, 0.9 to 1.4, but for the cases below and DrawDibDraw's,
which Windows draws in the colours of the 86Box machine's display. These are
what the two conversions from YUV make of the same planes. In the
bidirectional frames compared, all kinds of macroblock occur, also those
that code nothing and take the luma's vectors: in LOGO2's chroma, 1218 from
the second reference and 13 from both. With only the luma's first vector for
the chroma, as main at 5422d0396 had it, INTRO's bidirectional frames differ
by up to 99 (`results-pixels-main.txt`, where the inter and null frames
differ since main showed others of the film's pictures for them).

## Where the codecs differ

- Before any key frame, 4.11.15.62 answers -201, and the others 1, or -100
  for an inter frame. rust-dos answers 0 there and leaves the output alone,
  since its decoder is as empty after a save state is restored.
- An empty tile of a key frame (27 and 31, made here) is the older
  reference's in the two newer codecs and another frame's in 4.11.15.62.
  rust-dos takes the older one. Without a frame before it, or after a key
  frame that failed, what the tile holds isn't known.
- After a key frame whose inter frame is damaged (24), a null frame shows
  the frame before it again in the two newer codecs. rust-dos gives the
  picture that 4.11.15.62 does.
- A type 5 frame is refused when every frame before it was a preroll one.
  rust-dos shows the last of them.
- 4.31.16.2 and 4.11.15.62 crash at the damaged inter frame 18 in one of
  its three cases, and 4.41.16.2 in none.

These frames made here are refused by all three codecs, and why isn't known:
30, a bidirectional frame with nothing but empty tiles, and 16 and 33 to 35,
key frames with their type changed to 1. rust-dos decodes them. No film here
has such a frame.

## Results

`results-win98se-86box.txt` is Windows 98 SE in 86Box 6.0, on
`guest_probe.py`'s standard machine. `results-rust-dos.txt` is rust-dos at
a71fb9648. `order.py` compares them: of 1096 packets, 13 give another
picture than 4.41.16.2 does, and 17 another answer. They are in the cases
that "Where the codecs differ" names. With main at 5422d0396, 228 packets
give another picture. `pixels.py` shows that the pictures of the five films
are the same.
