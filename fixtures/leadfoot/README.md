# Leadfoot: Stadium Off Road Racing (2001)

## Release and setup

The CD, installed with its own setup (Full) on the built-in Windows 98
SE. Its version is unknown. That setup couldn't run REGSVR32 at the time
(#2204), so the Indeo 5 codec isn't registered in this install's
registry. `files.json` has the XXH3-128 of `Leadfoot.exe`, which opens
with a dialog that picks the graphics driver and then runs the game, of
`LF_CLO.exe`, which the scenes don't run, of the install's
`REGISTRY.REG` and of the disc.

- `--arg game=DIR` is the installed C: drive's folder, with `Program
  Files\Ratbag\Leadfoot` and `REGISTRY.REG`. It is C: in the machine,
  with an overlay.
- `--arg disc=FILE` is an `.iso` of the CD, which is D:.

Both race scenes use `voodoo3.conf`: the built-in Windows 98 SE, a Voodoo3
drawn in software (checked at every stop), `pentium_ii`, 128 MB, 150000
cycles, from 2001-06-01 12:00:00. They differ in the driver they pick in
that dialog, and have the same input after it.

## Scene: glide-race

    python fixtures/run.py fixtures/leadfoot/glide-race.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** `LEADFOOT.EXE` from power-on. Glide in its driver
  dialog at 15 s and OK at 16 s. The Indeo 5 intro films play to about
  75 s. From 75 s the plan moves the pointer by relative steps, from the
  top-left corner, and clicks through the language page, the difficulty
  page, the main menu, Quick Race, a track and a truck, the last at
  109.65 s. Up is held for 6 s from 149.65 s, at the race's start, and
  the last stop is at 168.65 s.
- **What it reaches:** the intro films, the menus at 640x480 and the
  race at 640x400 through Glide. `video.voodoo.triangles` counts
  1,109,100 triangles by 109.2 s and 6,565,762 by 168.65 s. The menu
  text and the race's textures were drawn wrong before #2187.
- **Limits:** the input is at fixed times, with no waits.

### Results

Build: main at dbd336288. One run, from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 15000 | 15000000010 | 8522928 | `cc7d9582fcabe62519305d93308f9838` | `0115adf36732a8bec82980fcfea70403` | 0 |
| 16000 | 16000000010 | 8525682 | none | `0115adf36732a8bec82980fcfea70403` | 0 |
| 30000 | 30000000003 | 2085282674 | `43cbdb096394db232cdf61266837f405` | `8145366be40b0b5de71f570f1a2353c1` | 32512 |
| 45000 | 45000000003 | 4334127290 | `d4b17192fb277f65fae4d2b8110523f8` | `ee109ee1d711f5fb0de6bc81f23ec537` | 32512 |
| 60000 | 60000000003 | 6582949818 | `2c138df15847015c9ecf43c64aef8a4b` | `9d82fd9fae2da44a8eb008a5e18010e6` | 31232 |
| 75000 | 75002959236 | 7951955561 | `0d9b7811838e06f846cdb9583c9d3475` | `3f212681aa74b68c3a350e6db0718358` | 25344 |
| 75500 | 75503431083 | 7953956575 | none | `f9842ed8a5055969e4f9e45a6207aedb` | 0 |
| 75800 | 75803714696 | 7955116049 | none | `12012363d6d99562d0a16239e9558926` | 8960 |
| 75950 | 75953856083 | 7959885194 | none | `ce2c9e26a10283e17ce80d7350257b49` | 0 |
| 80950 | 80958576230 | 8022589545 | `3455717138678e089eb7d0edc7b93d43` | `53f2b134e293976eda90da689150c226` | 8960 |
| 81450 | 81459048083 | 8028990790 | none | `8c2d4f7dd831ae100434ab47b7459eb2` | 0 |
| 81750 | 81759331690 | 8032726010 | none | `48259f4eb386699ebd48a3c50019d7f7` | 8960 |
| 81900 | 81909473076 | 8034755539 | none | `9c6ef6753e51d1f2033a91ef298bc07f` | 0 |
| 83900 | 83911361310 | 8059807701 | `24ddabee8c8778ad74a01197cd727f85` | `9298251aab175dc8db07e815b8d1b240` | 0 |
| 84400 | 84411833156 | 8066209574 | none | `53ae8ec9723b324a5573c03930a0c862` | 0 |
| 84700 | 84712115930 | 8069944164 | none | `8738ef0210009cd2e3965bbf7ff04632` | 8960 |
| 84850 | 84862258150 | 8071152331 | none | `7b7e991e240ed7133750636554f646c9` | 0 |
| 89850 | 89850295183 | 8102805147 | `c5357104fea714227caf930569fd14ce` | `0cc403784b754088e4c9873192468bee` | 8960 |
| 90350 | 90350767030 | 8106060946 | none | `20b4bae1fd70df8411942fe45f6ba888` | 0 |
| 90650 | 90651050643 | 8107954277 | none | `fc0dca9f443ca143a41fc8076d301579` | 8960 |
| 90800 | 90801192030 | 8108644526 | none | `29b0423d6e54195bfcda6a6e7626d287` | 0 |
| 94800 | 94804968483 | 8127662906 | `6afd027062c8af9d1a16d297fa83f1e2` | `2be814bd35b59838acb1160fcc675a1e` | 8960 |
| 95300 | 95305440330 | 8129960494 | none | `ebe1deb69388acd781dc799eea3c47a9` | 0 |
| 95600 | 95605723103 | 8131345412 | none | `c63ad18f3388f82d729e7b01c9dc0e0a` | 0 |
| 95750 | 95750000003 | 8148219186 | none | `8ba4e29aa8313b060b955d27475ee919` | 0 |
| 101750 | 101761529176 | 8197839571 | `97b39171efd4a11fa79d3c13ceddd266` | `19b79596959e750d7774ae8b3ce85246` | 0 |
| 102250 | 102262001023 | 8201998762 | none | `78a0aa287f734b8eba8669750db1fc31` | 0 |
| 102550 | 102562284636 | 8204389042 | none | `6d060b8f33e1deffe80180ce3999b61b` | 8960 |
| 102700 | 102700000003 | 8220194571 | none | `9b075289022de4c89ec868aaf5647a20` | 0 |
| 108700 | 108701407583 | 8352135229 | `1d3d179e4c60b8a731bd9d165e83f6a0` | `ac047a29434138baa5c45340e6b4e962` | 8960 |
| 109200 | 109201879436 | 8363015467 | none | `46d2d4541467c3ab580d4ff5418d532f` | 0 |
| 109500 | 109502162210 | 8369484663 | none | `de8c6884abb5afa397196d01a3ece8ef` | 8960 |
| 109650 | 109650000003 | 8387307036 | none | `6e92cad8d3f2f272be74be707808f12d` | 0 |
| 120000 | 120000000003 | 9847344267 | `b0bbe4248782cdede782aa1e2aec1590` | `c979bb93894f328f7556e4cb697ef5df` | 23552 |
| 130000 | 130000000003 | 11344149282 | `9d4af27e6a7e00c92d1848690aabe1a7` | `133baf0f16eaed16d70d65fc4b5d34a1` | 32512 |
| 140000 | 140000000003 | 12668895173 | `b8ee46f36197343521787e450337448c` | `a5fd5bdf06bfa5a5bf186c217812c096` | 29440 |
| 149650 | 149650000003 | 13925989403 | `07f739d04cfb0ea39e24058159b6fde7` | `ecc64329a2c4d99f577ad008e87bbd9e` | 21760 |
| 150000 | 150000000003 | 13978449088 | `414ca00e255213dc11d3ce7c155af58a` | `52227f0b32e95c5a09a3a8328327197f` | 28160 |
| 156650 | 156650000003 | 14959041054 | `20928e65380f93624e765683e89e8bfb` | `fda3657467faf768d878b6a1d880fcb2` | 32768 |
| 159650 | 159650000003 | 15330199686 | `f5e0fc5224775a8dd98e35ba08890796` | `21e068566dfb5a836ade7f17dc6a1ec3` | 32512 |
| 160000 | 160000000003 | 15369440971 | `886471949630bd8930e079ca07487f31` | `5caa51db40a01a76e993e4ccfe7ae058` | 18944 |
| 162650 | 162650000003 | 15672218356 | `230dd460a18e32afdfc5e02b07fc116b` | `0064a97158a305872ce2b3dfd00bf034` | 27648 |
| 165650 | 165650000003 | 16016828137 | `b155f3be2cfcf4d00cab9760f24cb791` | `24edad7ce409e83fb6ed4c6367ad4b3c` | 22016 |
| 168650 | 168650000003 | 16358384550 | `8bca1577fd5ccd0076656306d9b42351` | `a41eca005b1fdd8754b8d4b04aef1414` | 25856 |

## Scene: d3d-race

    python fixtures/run.py fixtures/leadfoot/d3d-race.plan.json \
        --setup voodoo3 --exe RUST-DOS --work WORK --name NAME \
        --arg game=DIR --arg disc=FILE

- **What it runs:** the same as glide-race to the race's start, with
  Direct3D in the driver dialog at 15 s, and Up held from 149.65 s. The
  last stop is at 156.65 s.
- **What it reaches:** the same films and menus, and the race at 640x480
  through Direct3D on the Voodoo3. `video.voodoo.triangles` counts
  1,127,322 triangles by 109.65 s and 5,703,191 by 156.65 s.
- **Limits:** the input is at fixed times, with no waits.

### Results

Build: main at dbd336288. One run, from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers | Audio peak |
|---|---|---|---|---|---|
| 15000 | 15000000010 | 8522928 | `cc7d9582fcabe62519305d93308f9838` | `0115adf36732a8bec82980fcfea70403` | 0 |
| 16000 | 16000000010 | 8525682 | none | `0115adf36732a8bec82980fcfea70403` | 0 |
| 30000 | 30000000003 | 1791545350 | `cbd41624e4c85067a203085c1279a0da` | `d1d4deca4bc59922392103afe7a4b2a9` | 32768 |
| 45000 | 45000000003 | 3543459048 | `f1a24c01d51c820ac8c29ffb5d723688` | `a22890670a6ab3a68c41d58b3f24eabd` | 32512 |
| 60000 | 60000000003 | 5313544355 | `8fa3e703c14a73f7c4f1c45a109f8499` | `e3a97944752f92379b9ba4a07e74dd2f` | 30976 |
| 75000 | 75000000010 | 6481897507 | `1645042cde167ecc376693f8f3938050` | `84d7384231f66a6dd78ee68d5f607a9d` | 25600 |
| 75500 | 75500000010 | 6483491492 | none | `05438eb8d8f53581297a522e7aeeb196` | 0 |
| 75800 | 75800000010 | 6484470951 | none | `00f10d50d0a48d793c72fa0679692e1f` | 8960 |
| 75950 | 75950000010 | 6489270897 | none | `ca822c8ab8ba206750e1ae2a2dbbc90b` | 0 |
| 80950 | 80950000010 | 6540401408 | `f259f95351b77f6f1da3b4c403811bd9` | `1ce432aba8981f59bdfc527fa45d0472` | 8960 |
| 81450 | 81450000010 | 6545449248 | none | `3e0d8d9da0b44c2604f29a065eea926f` | 0 |
| 81750 | 81750000010 | 6548500223 | none | `f12aa99247ae5983caa66abaeb370ef4` | 8960 |
| 81900 | 81900000010 | 6550182251 | none | `afd6fddf5237c7e4b5669bf4afeb223b` | 0 |
| 83900 | 83900000010 | 6570536180 | `60d38eeb4ff8c46b73057df832f1e1e1` | `65aa2367dea0a4ee2e4b8b8b9fefd117` | 0 |
| 84400 | 84400000010 | 6575746417 | none | `74886ee1f3f76e7e3304d20cdafd0382` | 0 |
| 84700 | 84700000010 | 6578797390 | none | `cbd525d3116868b17b07fa8aad55a8b2` | 8960 |
| 84850 | 84850000010 | 6579802032 | none | `f62ecb4c2620ed2e62ff7a63d6785736` | 8960 |
| 89850 | 89850000010 | 6606441816 | `03244c721561702a3f8fcf6bd3272963` | `3defae0f5f8daf573170595df04d07cf` | 8192 |
| 90350 | 90350000010 | 6609226167 | none | `345502513bf9b5c8d413f2223a68853d` | 0 |
| 90650 | 90650000010 | 6610820580 | none | `4d6c0efb4a75494cd5c3d6a4e26874c7` | 8960 |
| 90800 | 90800000010 | 6611564721 | none | `931a095868c9d3355e9ee67cb7ba735b` | 8960 |
| 94800 | 94800000010 | 6627320565 | `1b6dc5614d42ec8eef05e48a12db26bf` | `d6f68ec70a42b9ce842068dc7bb4d346` | 5888 |
| 95300 | 95300000010 | 6629229143 | none | `dbea9bb9cdb46f7ca2f2abae23b949d0` | 0 |
| 95600 | 95600000010 | 6630374418 | none | `3c6b8a3b3ffec734d204e31234d21efa` | 0 |
| 95750 | 95750000010 | 6648522420 | none | `4a50cd2c5dbb29500000175506e22641` | 0 |
| 101750 | 101750000010 | 6690690390 | `6e92f8b60230c5f08b76aa82b3c591d0` | `dfa37fd7bee7df91f024502647e45452` | 0 |
| 102250 | 102250000010 | 6694138804 | none | `ab7c2845dce6764a12caac4036afa375` | 0 |
| 102550 | 102550000010 | 6696230447 | none | `0a64a90c2407c22990d78427304c3ee1` | 8960 |
| 102700 | 102700000003 | 6716600062 | none | `4c494bd222940a8a6f02a23c9e366048` | 0 |
| 108700 | 108700000010 | 6829098899 | `954428d363e022acc25ca2576a2252c5` | `74c92019d457a0a033e89423dacda835` | 8960 |
| 109200 | 109200000010 | 6838093002 | none | `ff13d7ce84a932e68ab7ffd2d01708b5` | 0 |
| 109500 | 109500000010 | 6843414059 | none | `f78be3171659b3cf2bd7995bd722488d` | 8960 |
| 109650 | 109650000003 | 6863179106 | none | `9db51c062b138f4f06f0a70d78f73ae8` | 0 |
| 120000 | 120000000003 | 8382749412 | `004dabf163aab7a92761d46a385140ad` | `45c405d33df34b3f9b8554550e942142` | 21248 |
| 130000 | 130000000003 | 9878602746 | `055b533c174873d8063e155725eaab35` | `b225d79ad06b46b5633390816cf43cbe` | 27648 |
| 140000 | 140000000003 | 11248975749 | `49bf6e43f9b6ebacda056403332c74d5` | `0034650975926fa68faae5fd6bad3d91` | 20224 |
| 149650 | 149650000003 | 12413874977 | `c0947ef70ab4f9b31b0b8ed5de8a922e` | `6230a23371e02e3b8e8b0d814aae9356` | 19200 |
| 150000 | 150000000003 | 12459916995 | `6a6a46693f30a67917fa2ffab99a1a6b` | `f5da8b43c6d6abd542b76fce1a508c3b` | 25856 |
| 156650 | 156650000003 | 13287604661 | `76789fd4077e713d1accb6f44e8a5d72` | `da4791d0ac9d3bf849d8f1c568694a49` | 32768 |

## Scene: setup

    python fixtures/run.py fixtures/leadfoot/setup.plan.json \
        --setup setup --exe RUST-DOS --work WORK --name NAME \
        --arg empty=DIR --arg disc=FILE

- **What it runs:** the CD's own setup, InstallShield 6, by keyboard
  alone. `D:\SETUP.EXE` is typed at 4 s, and Enter at 20 s to 50 s goes
  through the language, the welcome page, the license, the destination,
  the setup type, the program folder and the question about DirectX. The
  files are copied until about 80 s. At 85 s `n` says no to GameSpy
  Arcade, and Enter at 95 s ends the setup, which opens its readme.
- `--arg empty=DIR` is an empty folder: C:, with an overlay.
- **Setup:** `setup.conf`: the built-in Windows 98 SE, a Voodoo3 drawn in
  software, `pentium_iii`, 128 MB, 150000 cycles, from 2000-12-01
  12:00:00. `setup.files.json` has the disc's XXH3-128.
- **What it reaches:** a wizard page is a window that a second thread
  shows, owned by the setup's main window, while another window of the
  main thread is in front. Before #5053 the license page opened with a
  grey title bar, and Enter did nothing from there on.
- **Limits:** the input is at fixed times, with no waits.

### Results

Build: #5053, on main 407b0836c. One run, from power-on.

| Stop (ms) | Emulated time (ns) | Instructions | Picture | Named answers |
|---|---|---|---|---|
| 4000 | 4000000010 | 4944 | none | `750d5e26bb9741127c10e2b6f9af4680` |
| 20000 | 20000000010 | 47528 | `c7ee3fc06394f46e9c51e6669e0405a5` | `0fb9cfaa7090059ec7a93ac63a6c15c5` |
| 25000 | 25000000010 | 186869668 | `586bee7a1899463bc751e0daae53d2b8` | `0fb9cfaa7090059ec7a93ac63a6c15c5` |
| 30000 | 30000000010 | 190866113 | `a75a0f785cdc2ef35d160c4fc030cbdb` | `0fb9cfaa7090059ec7a93ac63a6c15c5` |
| 35000 | 35000000010 | 192735575 | `b2a7f25e8845de25c1a23ef8428ea999` | `0fb9cfaa7090059ec7a93ac63a6c15c5` |
| 40000 | 40000000010 | 195224990 | `7c0a82b90dbc990ca3c8cd0b35dac114` | `0fb9cfaa7090059ec7a93ac63a6c15c5` |
| 45000 | 45000000010 | 197851919 | `d91ba2171f272d40a27532b78be66819` | `0fb9cfaa7090059ec7a93ac63a6c15c5` |
| 50000 | 50000000010 | 199308475 | `e16d5b1e49b43fe070ba97a54f3cad1a` | `0fb9cfaa7090059ec7a93ac63a6c15c5` |
| 60000 | 60000000003 | 1695644711 | `cfd55c6fdfc3a845feaf39f1fc1f0aa5` | `0fb9cfaa7090059ec7a93ac63a6c15c5` |
| 85000 | 85000000010 | 4266364846 | `2a43d435fa72b99cce1571e1e0fbc8c5` | `0fb9cfaa7090059ec7a93ac63a6c15c5` |
| 90000 | 90000000010 | 4268671451 | `eed1b56bdcae2e5c424badef02d1ec95` | `0fb9cfaa7090059ec7a93ac63a6c15c5` |
| 95000 | 95000000010 | 4268682998 | `eed1b56bdcae2e5c424badef02d1ec95` | `0fb9cfaa7090059ec7a93ac63a6c15c5` |
| 100000 | 100000000010 | 4269056984 | `c2f8e49dd21e60ad7e23d7c0f23ef30e` | `0fb9cfaa7090059ec7a93ac63a6c15c5` |
