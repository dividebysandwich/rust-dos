# A film's window, found through its graph's filters

LEGO Knights' Kingdom plays its intro film with the Windows Media Player
control. The film was heard and never seen. The calls that the control
makes in rust-dos show why: it turns AutoShow off and calls none of
IVideoWindow's methods that show the window. Instead it asks
IFilterGraph::EnumFilters for the graph's filters, takes the one with
IVideoWindow, asks its pins for IOverlay, and shows the window that
`IOverlay::GetWindowHandle` gives with SetWindowPos.

`enumflt.c` does the same on `TEST.AVI` (20 pictures of 320x240, written
by `mkavi.py`) and logs:

- each filter of an empty graph, of one that rendered the film, of one
  that plays it, and of one whose renderer was removed: its name, which
  of IVideoWindow, IBasicVideo and IOverlay it has, its pins, and which
  of IOverlay, IMemInputPin and IVideoWindow they have;
- what the pin's IOverlay returns, and which window it gives;
- the window's state before and after SetWindowPos shows and hides it;
- what each call of IEnumFilters returns, at the end of the list and once
  a filter has left the graph under it;
- what the renderer's interfaces return once it has left the graph;
- every other method of IOverlay, on a display with 256 colours and on one
  with 16 bits per pixel, and what a sink given to Advise is told;
- the renderer after its pin alone disconnected, and after the filter
  before it left the graph;
- RemoveFilter while the film plays, and a graph emptied from its first
  filter on;
- the full-screen methods of the renderer's own IVideoWindow, and its other
  methods while the graph covers the screen;
- the renderer's methods stopped and running, with a window over a part of
  it, and once the pins of its connection are disconnected;
- filters that the program adds before and after RenderFile, their order and
  names, and the enumerators that were there before;
- the IOverlay once more on displays with 24 and 32 bits per pixel, where
  there are such modes.

A value of 9 is one that the method hadn't written yet.

## What Windows 98 SE does

`results-win98se-86box.txt`, from Windows 98 SE in 86Box:

- The filters of a film come from the renderer back to the file: "Video
  Renderer", "Color Space Converter", "AVI Splitter", then the file. Only
  the renderer has IVideoWindow and IBasicVideo, as interfaces of its own
  that work on the graph's film.
- The renderer's pin has IOverlay. GetWindowHandle gives the film's
  window while it is hidden and while it shows, and GetColorKey returns
  VFW_E_NO_COLOR_KEY_SET.
- Once SetWindowPos shows that window, get_Visible is OATRUE, both on the
  graph and on the filter. The film was running then, and runs on.
- `Next` gives S_FALSE when fewer filters are left than asked for, and
  E_INVALIDARG for more than one without a place for the count. `Skip`
  gives E_INVALIDARG at the end of the list, and S_FALSE past it, which
  goes to the end.
- Once a filter has left the graph, `Next` and `Skip` give
  VFW_E_ENUM_OUT_OF_SYNC until `Reset`. `Clone` works, and its copy is
  out of sync too.
- The renderer that left the graph gives VFW_E_NOT_CONNECTED from
  IVideoWindow and IBasicVideo. So it does once its own pin is
  disconnected, or the filter before it has left, or once it is added again
  without a connection. Its IOverlay goes on answering once its own pin is
  disconnected.
- The renderer has no overlay: SetPalette and SetColorKey give
  VFW_E_NOT_OVERLAY_CONNECTION. GetPalette has the 256 colours of a display
  with a palette, and VFW_E_NO_PALETTE_AVAILABLE with 16 and 24 bits per
  pixel. GetVideoPosition and GetClipList give the place on the screen, and
  the second what shows of it: no rectangle for a hidden window.
- Advise takes one sink, and tells it the position, the clip and the
  palette before it returns. A second Advise tells it again and fails with
  VFW_E_ADVISE_ALREADY_SET.
- RemoveFilter fails with VFW_E_NOT_STOPPED while the film plays or is
  paused, and the filter stays. A filter that nothing connects leaves the
  graph while the film plays too. In a stopped graph every filter can be
  removed, from the first one on.
- A filter that the program adds after RenderFile comes first. One added
  before it took the converter's place in the film, and comes there. One
  that is in the graph can be added again, with S_OK: the graph lists it
  twice, and both have the new name. A taken name gets a number of five
  digits and VFW_S_DUPLICATE_NAME.
- An enumerator from before is out of sync after each change, also once the
  added filter has left again.
- With the pin before the renderer's disconnected alone, the renderer's
  methods go on working. In that case the renderer's own pin then failed to
  disconnect with VFW_E_NOT_STOPPED, in a graph that never ran.
- The filter's own get_ and put_FullScreenMode give E_NOTIMPL, and its
  get_Visible and get_WindowStyle work while the graph's full-screen mode is
  on. The graph's give VFW_E_IN_FULLSCREEN_MODE then.

## What rust-dos does

`results-rust-dos-main.txt` is main before EnumFilters was written,
`results-rust-dos.txt` the build with it. What still differs:

- The graph has two filters of its own, the renderer and the decoder,
  "MPEG Video Decoder" for every film. The splitter, the file source and
  the audio renderer aren't filters here, and the decoder shows its
  output pin only. It leaves the graph with a renderer of the program's
  own that it is connected to, and the graph's renderer leaves as such a
  one is connected.
- The renderer's pin has no IMemInputPin, and its IOverlay has no Advise
  (E_NOTIMPL). GetPalette gives VFW_E_NO_PALETTE_AVAILABLE on every
  display, as IBasicVideo's palette methods do here.
- GetVideoPosition gives the same place while the film runs. In Windows
  the picture is then 3 pixels higher than while it was stopped, but not in
  the case where the program showed the window before Run.
- The renderer's pin disconnects also in the case in which Windows says
  that the graph isn't stopped. Run without a renderer fails here, since the
  graph has nothing else to run.
- A renderer that the program removed and added again keeps the name "Video
  Renderer", where Windows gives it the program's. The graph has no
  IVideoWindow and IBasicVideo then (E_NOINTERFACE), where Windows' methods
  give VFW_E_NOT_CONNECTED, and get_FullScreenMode S_OK. AddFilter of a
  filter of the program's that is already there gives E_INVALIDARG, where
  Windows lists it twice. The graph's own renderer can be added so once, and
  not again after RemoveFilter.
- Once the renderer's pin is disconnected, get_FullScreenMode gives
  VFW_E_NOT_CONNECTED on the graph too, where Windows gives S_OK and
  OAFALSE. SetPalette and SetColorKey then give
  VFW_E_NOT_OVERLAY_CONNECTION, where Windows gives VFW_E_NOT_CONNECTED,
  and GetVideoPosition and GetClipList give that, where Windows still
  answers.
- The default colour key is another one with 24 bits per pixel. There was no
  display with 32. With 256 colours Windows' differs from graph to graph of
  the same film, and rust-dos always gives the first of them.
- The film's window hasn't WS_CLIPCHILDREN.
- rust-dos has no filter that the probe could add, so the cases with one
  aren't in its log.
- A renderer that left the graph has no window any more, so
  GetWindowHandle gives VFW_E_NOT_CONNECTED where Windows gives the
  window it keeps.

## Building

`build.cmd`, from an x86 developer command prompt of Visual Studio. Put
`enumflt.exe` and `TEST.AVI` in `C:\PRB` of the guest; the log is
`C:\PRB\ENUMFLT.TXT`.
