# Super Taxi Driver 2000

The game loads its 373 models as X files into Direct3D Retained Mode's
mesh builders and turns each into a mesh. It draws through Retained Mode
with fog, see-through groups and groups with the light off, on a device of
IDirect3DRM3 with a depth buffer.

The Dutch CD of 2000 is used, installed on the built-in Windows with its
own setup in the folder it offers, without the DirectX that it offers. No
patch was found. `files.json` pins the program, its libraries, its
high scores and the registry. The disc is a data track, given as a CUE.

`drive.plan.json` lets the first pictures and the title pass, picks the
menu's fourth line, which starts a game at once, and drives off with the
taxi that is offered first: along the road, with the brakes, and to the
left until the taxi stands beside the road. It waits for three places in
the program, where it shows the menu, offers the taxis and starts the
drive, and counts its later stops from there, since loading takes longer
in some builds than in others.

Set `$drive` to the installed C: folder, `$disc` to the CUE, `$exe` to the
emulator and `$runs` to a work folder outside the checkout. Use a new
name for each run. From the repository root in PowerShell:

```powershell
rust-dos-lock shared --name taxi -- python fixtures/run.py fixtures/super-taxi-driver/drive.plan.json --setup game-voodoo3 --arg "installed=$drive" --arg "disc=$disc" --exe $exe --work $runs --name drive --no-state-cache
```

`game-toadforce` plays the same on the ToadForce, and `toadforce-gl` on
the ToadForce with OpenGL. In its menus the game looks up a colour on its
back buffer again and again, with `GetPixel`, `SetPixel` and a lock: by
76 s, 1,233 reads by `GetPixel` are of a surface that the host's GPU has
(`video.toadforce.host.read_back_rows` in `/api/status`). In every
picture of the drive it draws the speedometer's needle on its back buffer
with GDI's `LineTo`, which needs none of the buffer's pixels: `lock` in
`read_backs_for` there is 2 at the last stop, and grows with every picture
in a build that fetches the buffer for the line. Look at these:

- `title`: the three cars turn, and their paint has a shine.
- `taxi`: the wheels and the driver are inside the body, and the sky is
  blue. A group with the light off that is drawn black shows here.
- `drive` and later: far houses fade into the fog, the brakes' lights are
  red, and the smoke behind the wheels is see-through.
- Trees have thin dark edges, as on Windows 98 SE in 86Box.
